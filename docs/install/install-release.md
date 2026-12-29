# Install, build from source and verify

- Code: `desktop/scripts/package.mjs`, `desktop/scripts/smoke-package.mjs`, `desktop/resources/`, `.github/workflows/package.yml`, `.github/workflows/release-candidate.yml`, `site/public/cli`, `site/public/cli.ps1`, `site/public/vercel.json`, `site/tests/cli-install.test.mjs`
- Index: [INSTALL.md](../INSTALL.md)

## Requirements

- An Apple Silicon Mac with macOS 14 or later, or a Windows x64 or Linux x64 machine for the unsigned packages.
- No Xcode is required to install or run hide.
- For source builds only: a current stable Rust toolchain with Rust 2024 edition support, Node.js 22, and pnpm 10.
- For source builds on Windows only: the Rust MSVC toolchain with the Visual Studio C++ build tools, Git for Windows, and Python 3 (it fetches the pane holder's pinned ConPTY runtime); run the build from Git Bash, so `bash` is Git's and not the WSL launcher in `System32`.
- For source builds only: network access for the pinned Rust crates, the npm packages, the Electron runtime download, and the terminal parser's pinned inputs (the Zig compiler and its sources, [BUILD.md](../BUILD.md#the-terminal-parser-and-zig)).
- An agent CLI Hide supports (Claude Code, Codex, Grok, Pi, omp, Antigravity, Hermes, OpenCode or Gajae-Code), installed and signed in, only if you want hide to launch that agent.
- GitHub's CLI `gh` 2.72.0 or later, signed in, only if you want pull requests and GitHub issues; an older `gh` lacks fields Hide asks for, so Hide reads nothing with it and its GitHub row says to update it (`hide_node_link::gh::MINIMUM_VERSION`).
- gitlab.com's CLI `glab` 1.78.0 or later, signed in to gitlab.com (`glab auth login --hostname gitlab.com`), only if you want a gitlab.com project's merge requests; 1.78.0 is the oldest release whose flags every line Hide runs parses on (`glab api --hostname`, `glab auth status --hostname`, and `glab mr merge`'s `--sha` and `--auto-merge`), on macOS, Linux and Windows alike, and an older `glab` reads nothing and its row says to update it (`hide_node_link::glab::MINIMUM_VERSION`).

Check the build tools before a source install:

```sh
rustc --version
cargo --version
node --version
pnpm --version
```

## Install a release

Open the [hide Releases page](https://github.com/with-hide/hide/releases) or [withhide.dev](https://withhide.dev), which links the latest stable release's files for your system.
If there are no releases yet, continue with [Build and install from source](#build-and-install-from-source).
Every installer has a `.sha256` file beside it naming only that file; check it before installing.
After this one install, hide updates itself ([Update](update-uninstall.md#update)).

| System | Download | Installs to |
| --- | --- | --- |
| macOS, Apple Silicon | `hide-v<version>-macos-arm64.dmg` | `/Applications/hide.app` |
| Windows x64 | `hide-v<version>-windows-x64-setup.exe` | `%LOCALAPPDATA%\Programs\hide`, for this user only |
| Debian, Ubuntu (x64) | `hide-v<version>-linux-x64.deb` | `/opt/hide` |
| Fedora and other rpm systems (x64) | `hide-v<version>-linux-x64.rpm` | `/opt/hide` |

The release also carries `hide-v<version>-macos-arm64.zip`, the update files `latest-mac.yml`, `latest.yml` and `latest-linux.yml` with a `.sig` signature each, and `.blockmap` files; those are what the app's updater reads, and you do not need them to install.

### Install on macOS

Check the disk image from the folder that holds both downloads:

```sh
shasum -a 256 -c hide-v<version>-macos-arm64.dmg.sha256
```

Continue only when the command prints `OK`.
Open the disk image and drag `hide` onto the Applications folder beside it, then open hide from Applications.
Run it from Applications, not from the disk image: an app on the disk image or in a folder you cannot write cannot update itself, and Settings > About says to move it.

Releases after v0.3.0 are signed with hide's Developer ID and notarized by Apple, so macOS opens them like any other downloaded app.
v0.3.0 and earlier are ad-hoc signed and not notarized: on the first launch, Control-click `hide.app`, choose **Open**, and confirm the Gatekeeper dialog.

If macOS still keeps one of those in quarantine, remove the quarantine attribute only after confirming the downloaded checksum:

```sh
xattr -dr com.apple.quarantine /Applications/hide.app
open /Applications/hide.app
```

### Install on Windows

Check the installer in PowerShell from the folder that holds both downloads:

```powershell
(Get-FileHash -Algorithm SHA256 .\hide-v<version>-windows-x64-setup.exe).Hash.ToLower()
Get-Content .\hide-v<version>-windows-x64-setup.exe.sha256
```

Continue only when the first line printed is the hash at the start of the second.
Open the installer.
It installs hide for your account without asking for administrator access, adds hide to the Start menu and to Settings > Apps, and opens it.

The installer is not signed, so Windows SmartScreen warns about it the first time, and the launch stops at "Windows protected your PC".
Choose **More info**, check that the dialog names `hide-v<version>-windows-x64-setup.exe` with an unknown publisher, then choose **Run anyway**.
Windows 11's Smart App Control blocks unsigned programs wherever they are, and hide is unsigned, so it runs on such a PC only once Smart App Control is turned off in Windows Security > App & browser control > Smart App Control settings ([What each system supports](systems.md#what-each-system-supports)).
From Windows 11 25H2 it can be turned on again on the same page; on earlier versions turning it on again needs a reset of Windows.
On a PC connected as a device, Windows shows the block only on that PC's own screen.

The install folder holds the Electron app at its top and, in its `resources` folder, the same `hided`, `hide`, `hide-agent-hooks` and `hide-holder` the macOS app carries, as `.exe` files, with the pane holder's pinned ConPTY runtime in `holder-conpty`.
The app does not run the daemon from there: at each launch it copies those programs into `%USERPROFILE%\.hide\runtime\<build>` and starts the daemon from the copy, and each pane's holder runs from its own folder under `%USERPROFILE%\.hide\holders`, so installing a new version, by hand or by an update, never stops a pane or the agent in it.
A copy no program runs from any more is removed at a later launch, and at most four are kept; one that cannot be removed is recorded in the app's log (`runtime.copy_remove_failed`, `runtime.copies_over_cap`).

### Install on Linux

Check the package from the folder that holds both downloads, then install it with the system's package manager:

```sh
sha256sum -c hide-v<version>-linux-x64.deb.sha256
sudo apt install ./hide-v<version>-linux-x64.deb
```

```sh
sha256sum -c hide-v<version>-linux-x64.rpm.sha256
sudo dnf install ./hide-v<version>-linux-x64.rpm
```

Continue only when `sha256sum` prints `OK`.
The package installs hide into `/opt/hide`, adds hide to the applications menu, and makes `/usr/bin/hide` the `hide` command, so a new terminal's `hide` is the CLI.
It also sets up Electron's sandbox helper (`/opt/hide/chrome-sandbox`) and, where AppArmor restricts user namespaces (Ubuntu 24.04 and later), the profile the app needs, so there is no manual sandbox step.
The packages are not signed: apt and dnf install a local file you checked yourself.
The app needs the libraries every Electron app does (GTK 3, NSS, ALSA), which the package declares and a desktop distribution already has.

### Moving from a zip or tar.gz build

A Windows zip folder or a Linux tar.gz folder from before this change cannot update itself.
Install the new package once as above; its first launch moves the `hide` command and every agent hook to the installed app, as an update does.
Then remove the old folder: run its `hide stop` (`resources\hide.exe stop` on Windows, `resources/hide stop` on Linux), stop its Herdr server with `herdr server stop` from the same folder's `resources` when no agent you need is running in it, and delete the folder.
The new app starts its own daemon at its next launch and brings that Herdr's saved work into Hide as [First launch](first-launch.md#first-launch) says, and `~/.hide` with all of hide's state stays where it is.

### What differs from the macOS app

- Closing the last window keeps the app running on macOS, and on Windows and Linux only while Ask with a hotkey is on, so its chord still answers; reopen it from the Dock on macOS or the tray icon on Windows and Linux, and quit it from the app menu or the tray. With the hotkey off, Windows and Linux show no tray icon and closing the last window quits the app.
  Either way `hided` keeps running after the app is gone, as [First launch](first-launch.md#first-launch) describes.
- The app's profile is `%APPDATA%\hide-desktop` on Windows and `~/.config/hide-desktop` on Linux, instead of `~/Library/Application Support/hide-desktop`.
- First launch installs the `hide` command and, once the first-run wizard's agent choice is answered, each chosen agent's hook or extension and skill, as on macOS ([What the first launch installs](first-launch.md#what-the-first-launch-installs)).
  Settings > Devices shows their installation results on this computer's row.
- Linux also installs `~/.local/bin/hide` as a link to the package's `resources/hide`, beside the package's own `/usr/bin/hide`.
  Windows installs `%USERPROFILE%\.local\bin\hide.exe`, a hard link to the runtime copy's `hide.exe` (a copy only where Windows makes no hard link, such as another drive) that hands every call, its arguments as given, to the program `hide.shim` beside it names, and makes no link, because an ssh session refuses a junction no administrator made; neither Administrator access nor Developer Mode is needed.
  It replaces the `hide.cmd` an earlier build wrote there, whose `cmd.exe` cut a multi-line argument at its first line and expanded `%NAME%` in it (with-hide/hide#4149).
  A Windows device's helper makes no link either: its `hide.exe` and `hide.shim` name the `hide.exe` in the helper's `current` folder, which holds copies of that build's `hide.exe` and `hide-agent-hooks.exe` ([ARCHITECTURE.md](../ARCHITECTURE.md#the-install-kit)).
- Opening a newer package replaces a running daemon of another build and refreshes the command and hook paths, as on macOS.
  A development or standalone `hide` still refuses to replace a packaged daemon.
- A package's `hided` is also the node it installs on a device of its own system, and the Mac and Windows apps also download release kits for Linux x64 and ARM64 devices: a Linux package installs its own on a Linux x64 device, and a Windows package its own `hided.exe` on a Windows PC, which then gives that PC's files, Git and terminals to the Windows app ([What each system supports](systems.md#what-each-system-supports)).
- On Windows the installer adds the Start menu entry (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\hide.lnk`) that notifications are attributed through, and the first launch adds a per-user COM class key under `HKCU\Software\Classes\CLSID`, so a notification clicked after Hide quit can start it.
- An update installs when you quit the app on Windows, as on macOS; on Linux it installs only when you choose Restart, because the package manager asks for your password ([Update](update-uninstall.md#update)).

### Make the command available in a new shell

Hide never changes PATH; on Windows the only registry key is the notification registration the first launch makes ([What differs from the macOS app](#what-differs-from-the-macos-app)).
On Linux, if your shell does not already include `~/.local/bin`, add `export PATH="$HOME/.local/bin:$PATH"` to your shell's startup file and open a new shell.
On Windows, add `%USERPROFILE%\.local\bin` to your user Path using **Edit environment variables for your account**, then open a new terminal.
On Windows a pane's PATH is the one Hide's core was started with, then the usual install folders, then each folder of the system Path and your user Path it lacks, so an agent CLI's folder on your user Path is found without restarting Hide.
Run `hide status --json` to check that the installed command resolves.
You can also call the command by its full path without changing PATH.
Then `hide .` in any folder opens it as a project in Hide, adding it first when it is not one yet ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md#opening-a-folder-from-a-terminal)).

## Install only the hide command

A computer that only needs to reach a bot in Hide on another Mac, Windows or Linux computer can install just the `hide` CLI without the app, daemon or `sudo`:

- macOS (Apple Silicon) and Linux (`x86_64`, `aarch64`, glibc):

```sh
curl -fsSL https://withhide.dev/cli | sh
```

- Windows (`x64`, PowerShell 5.1 and 7):

```powershell
irm https://withhide.dev/cli.ps1 | iex
```

The script fetches `device-bundles.json` over HTTPS from the newest stable release of `with-hide/hide`, downloads this system's `hide-device-<platform>-<version>.tar.gz` pinned to that version (Intel Macs, Windows ARM and non-glibc/musl Linux distributions are refused with a clear message), checks the archive's SHA-256 before extracting, extracts only `hide` (`hide.exe` on Windows), and moves it into place.
It installs into `~/.local/bin/hide` on macOS and Linux and `%LOCALAPPDATA%\hide\bin\hide.exe` on Windows, starts no app, daemon or service, and never modifies `PATH` (printing how to add the folder to `PATH` and the full path to run directly when it is missing).
Any failed download, interrupted signal or checksum mismatch stops with an error and leaves nothing half-installed.

If Hide is already installed on that computer, the script leaves Hide's own command untouched: on macOS and Linux an existing live symlink at `~/.local/bin/hide` stays in place with its path printed (a dangling symlink left after uninstalling Hide stops with a message to remove it first), and on Windows an existing `%USERPROFILE%\.local\bin\hide.exe` with its `hide.shim`, or the `hide.cmd` an earlier Hide wrote, stays in place with its path printed.
Conversely, if you later install the full Hide app or connect that computer as a device on macOS or Linux, remove the standalone `~/.local/bin/hide` file first so Hide's install kit can place its managed symlink there.

To update a CLI-only install, run the same install command again; it replaces the standalone `hide` file in place.
To remove it, delete `~/.local/bin/hide` on macOS or Linux, or `%LOCALAPPDATA%\hide\bin\hide.exe` (and its folder) on Windows; delete `~/.hide/bot` as well if you want to clear saved bot credentials ([Uninstall](update-uninstall.md#uninstall)).

Verification and trust boundary: the SHA-256 digest comes from the same GitHub release as the archive, so it catches download corruption and mismatched files, not a compromised release (anyone who can replace release assets can replace both).
Piping from `withhide.dev` also makes the site a trust root that the desktop app's own updater does not use, and on macOS the script checks no Developer ID signature (unlike the signed, notarized `.dmg` and app updates).
The script enforces HTTPS (TLS 1.2+, refusing HTTPS-to-HTTP redirects), pins the archive URL to the version read from the manifest, runs no `eval` on downloaded data, and requires no `sudo`.

To use `hide` from that computer, make a bot connection in the bot's overview inside Hide on your Mac, Windows or Linux computer, then run `hide bot join <code>` and follow `hide guide bots`.

Environment overrides (for tests and release candidates before a release is published):

| Variable | Effect |
| --- | --- |
| `HIDE_GET_DIR` | Destination folder instead of `~/.local/bin` or `%LOCALAPPDATA%\hide\bin` |
| `HIDE_GET_VERSION` | Specific release version (e.g. `1.4.3` or `v1.4.3`) instead of the newest stable release |
| `HIDE_GET_BUNDLE_DIR` | Local folder containing `device-bundles.json` and the platform's `.tar.gz` bundle (no network requests) |

## Build and install from source

Clone the repository and build the release bundle:

```sh
git clone https://github.com/with-hide/hide.git
cd hide
pnpm install --frozen-lockfile
pnpm --dir desktop package
```

A source build is named after the newest `v<version>` tag behind it and its commit, such as `1.1.1-main.6afb9543`, so it never claims a release and never updates itself; a clone without those tags fails with a named error.
It is no published release, so it downloads no device kit: a remote device or a WSL distribution of another system or processor connected to it says so and names the build's folder, where `node desktop/scripts/device-helpers.mjs stage` unpacks a release or CI kit ([BUILD.md](../BUILD.md#which-programs-a-device-gets)); otherwise set the device up from a released app.
Leave `HIDE_VERSION` unset: it is the release workflow's switch, which names the package as a published release, and a core of that build would fetch device kits from a release that does not exist ([BUILD.md](../BUILD.md)).

Packaging builds the web shell, builds the release `hided`, `hide`, `hide-agent-hooks` and `hide-holder` binaries, and stops with a named error and no app if any of those is missing or not executable.
It then packages everything into `desktop/out/hide-darwin-arm64/hide.app`, ad-hoc signs it (or signs it with `HIDE_SIGN_IDENTITY`, which keeps macOS permissions such as Screen Recording across installs; see [BUILD.md](../BUILD.md)), verifies the signature, and writes the release files into `desktop/out/release`: `hide-v<version>-macos-arm64.dmg` and the `.zip` the updater installs, each with its `.sha256`, `latest-mac.yml` and the zip's `.blockmap`.
A release signs with the Developer ID certificate and notarizes instead; [BUILD.md](../BUILD.md) gives the switch and what it needs.
The same command on Windows x64 writes the app folder `desktop/out/hide-win32-x64/` and, in `desktop/out/release`, `hide-v<version>-windows-x64-setup.exe` with `latest.yml` and its `.blockmap`; on Linux x64 it writes `desktop/out/hide-linux-x64/` and `hide-v<version>-linux-x64.deb` and `.rpm` with one `latest-linux.yml`; each installer has its `.sha256`, the Windows and Linux ones are unsigned, and each system builds only its own package ([BUILD.md](../BUILD.md)).

Install the app into the system Applications directory and launch the installed bundle:

```sh
sudo /usr/bin/ditto --rsrc --extattr --qtn desktop/out/hide-darwin-arm64/hide.app /Applications/hide.app
open /Applications/hide.app
```

### Try hide in a browser

To see hide without installing the app, run it from the checkout and open it in a browser:

```sh
pnpm install --frozen-lockfile
bash scripts/web-dev.sh
```

The script builds the web shell, the release daemon and the pane holder, starts the daemon and opens the address it answers (`--no-browser` prints it instead; `--no-build` reuses the last build).
It needs the same tools as a source build, and `jq`.

By default nothing of yours is touched: the kit's files live under `.hide-web-dev/home` in the checkout, which Git ignores, and the daemon's state in `/tmp/hide-web-dev-<uid>-<hash>`, outside the checkout because each pane's holder listens on a Unix socket there and a socket path holds about a hundred bytes; the script drops your `XDG_*` folders for that run, so this is a look at the screen: the agents step lists the agents on your PATH as `Not signed in`, because each pane and hook uses that home, not yours.
`--into-home` installs into your own home instead, the way adding a device does ([Connect another Mac](connect.md#connect-another-mac-over-ssh)): the build goes under `~/.hide/host-helper`, the `hide` command is linked at `~/.local/bin/hide`, and each agent you choose on the first-run step gets its hook, so agents you start there are hide's.
It is refused where the app is installed, since the app and this build would each rewrite the same hooks; open the app instead.

A browser tab is the shell without the desktop host, so what the host does is missing: a project is added by typing its path, since the folder picker is the app's (#1551), and there are no notifications and no Finder.
The address carries the daemon's token and answers only on this machine.
The daemon stays up while a tab is open and exits ten minutes after the last tab closes; run the script again to come back, and after a rebuild the script stops the daemon of the earlier build before it starts the new one.

## Verify the installed app

Verify the bundle signature:

```sh
/usr/bin/codesign --verify --deep --strict --verbose=2 /Applications/hide.app
```

For a release after v0.3.0, also confirm Gatekeeper accepts it as notarized; the answer ends with `accepted` and `source=Notarized Developer ID`:

```sh
/usr/sbin/spctl --assess --type execute --verbose=4 /Applications/hide.app
```

After opening hide, confirm the installed executable is the one running:

```sh
pgrep -fl '/Applications/hide.app/Contents/MacOS/hide'
```

Exactly one matching process should be active before checking the UI; a second match, at another path, is a dev or worktree build still running.
The app's bundle id is `me.grab.hide.desktop`.
