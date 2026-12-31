# The desktop app and device helper bundles

- Code: `desktop/scripts/package.mjs`, `contracts/agent-desktop.json`, `desktop/scripts/agent-desktop.mjs`, `desktop/scripts/device-helpers.mjs`, `desktop/src/main/`, `contracts/device-kits.json`, `hide-node/src/ssh/kit/`
- Index: [BUILD.md](../BUILD.md)

## The desktop app

`desktop/` is a pnpm workspace member; `pnpm install` at the root installs it with the web shell.
Electron downloads its runtime into `desktop/node_modules/electron/dist/` on the first launch rather than at install, so a lane that only typechecks never fetches it.
`desktop/scripts/package.mjs` turns off four of Electron's fuses in the built app before it is signed (`desktop/scripts/fuses.mjs`) and reads them back from the result: `GrantFileProtocolExtraPrivileges`, and the three that let whoever starts the app's executable run their own Node code in it, with the grants Hide holds (`ELECTRON_RUN_AS_NODE`, `NODE_OPTIONS`, and `--inspect` with `SIGUSR1`).
Chromium's own `--remote-debugging-port` is no fuse and still opens: a debugger there reaches the app's pages, not its main process.
The desktop end-to-end suite runs on a copy of Electron flipped the same way, made once into `desktop/dist/electron-fused/` before its tests, with only the debugger left open, since Playwright drives an Electron app through it.
A test that drives a packaged app opens the debugger of its own throwaway copy first, with `node desktop/scripts/open-inspector.mjs <app>`, which refuses a package that did not have the shipped fuses and signs a macOS one again without the hardened runtime, under which an ad-hoc signature starts no app.
CI acquires that lock-resolved runtime once with `bash scripts/verify-web.sh desktop electron-install` before desktop or packaged-app fixtures, using the dependency's own checksum-verifying installer within a five-minute step.
An acquisition failure blocks the suite at that prerequisite and retains the upstream error instead of retrying the download in each test.

| Command | Does |
| --- | --- |
| `pnpm --dir desktop dev` | Bundles `desktop/dist/` with esbuild and launches the app unpackaged; it finds this worktree's `target/{debug,release}/hide` itself. On macOS the bundle step (`desktop/scripts/build.mjs`) also compiles `desktop/native/window-activation/window.m` into `desktop/dist/hide-window.node` with Xcode's `clang` against the headers of the Node that runs it, compiles `desktop/native/live-speech/` into `desktop/dist/hide-live-speech` with Xcode's `swiftc` (`desktop/scripts/macos-helpers.mjs`, embedding the app's identifier and `NSSpeechRecognitionUsageDescription`), and stops on a failed compile; on every system it inlines the site's owl mark (`site/public/assets/hide-icon.svg`) into the desk Hide's page (`desktop/static/desk-hide.html`), whose eyes move, and stops when the page has no place for it |
| `pnpm --dir desktop typecheck`, `lint`, `test`, `test:native` | The desktop CI lane (`test:native` compiles and runs `desktop/native/live-speech/LiveTranscriptTests.swift` on macOS via `desktop/scripts/macos-helpers.mjs --test`, run in `.github/workflows/desktop-e2e.yml`) |
| `pnpm --dir desktop e2e` | Playwright `_electron` against a private hided and its pane holders; needs `web/dist`, `target/debug/hide`, `hided` and `hide-holder`, as the web e2e does |
| `pnpm --dir desktop package` | `desktop/scripts/package.mjs`: builds the release binaries, bundles `hided`, `hide`, `hide-agent-hooks` and `hide-holder` (the pane holder every pane runs in) into `Contents/Resources` and the macOS helpers into `Contents/MacOS/hide-notification-status` and `Contents/MacOS/hide-live-speech`, both signed under the app's identifier, signs `desktop/out/hide-darwin-<arch>/hide.app` (bundle id `me.grab.hide.desktop`), writes the release version into the app's own `package.json` (the version the app and its updater report) and puts `desktop/resources/app-update.yml`, the updater's download folder name, in its resources; `desktop/scripts/installers.mjs` then wraps the finished app with electron-builder (`--prepackaged`, so the app and its signature are what was checked) into `desktop/out/release`: `hide-v<version>-macos-<arch>.dmg` and the `.zip` the updater installs, `latest-mac.yml` and the zip's `.blockmap`, each installer beside a `.sha256` checksum; nothing is installed. The signature is ad-hoc unless one of two variables asks otherwise. An ad-hoc signature changes with every build, and macOS keys a privacy grant such as Screen Recording to the signature, so each install of an ad-hoc build asks for those grants again; set `HIDE_SIGN_IDENTITY` to a code-signing identity in your keychain (its name or SHA-1, such as an `Apple Development` or `Developer ID Application` certificate) and a local package is signed with it under the hardened runtime, not notarized, and keeps the grants across installs. `HIDE_MACOS_SIGNING=developer-id` is what the official macOS publisher sets: every executable in the bundle is then signed with the Developer ID certificate under the hardened runtime with the exceptions in `desktop/resources/entitlements/`, Apple notarizes the app and the ticket is stapled, and the run fails unless Gatekeeper accepts the app expanded from the zip as notarized; the dmg is signed, notarized and stapled too, and must pass `spctl -t open`. That mode needs `HIDE_SIGN_IDENTITY`, `HIDE_NOTARY_KEY_PATH`, `HIDE_NOTARY_KEY_ID` and `HIDE_NOTARY_ISSUER`, which `desktop/scripts/macos-signing.mjs` defines and checks together before the build. On Windows x64 and Linux x64 the same command builds that system's package, unsigned: the folder `desktop/out/hide-win32-x64/` or `hide-linux-x64/` with the same binaries (`.exe` on Windows, with the pane holder's pinned ConPTY runtime in `holder-conpty/`, which `scripts/fetch-conpty.py` fetches and checks against `contracts/conpty.json`, failing the package on any other digest) in its `resources/`, wrapped into `desktop/out/release` as the per-user NSIS installer `hide-v<version>-windows-x64-setup.exe` with `latest.yml` and its `.blockmap` (`desktop/resources/windows/installer.nsh` stops the daemon on uninstall), or as `hide-v<version>-linux-x64.deb` and `.rpm` into `/opt/hide` with one `latest-linux.yml` (`desktop/resources/linux/` holds the package scripts that link `/usr/bin/hide` to the CLI and set up the sandbox), each installer beside a `.sha256`. `node desktop/scripts/installers.mjs <app folder> <version> <out>` wraps an already packaged Windows or Linux app again under another version, which the CI update test uses for its two builds; on Linux these test builds make only the deb, its checksum and update file, while release packaging still makes both the deb and rpm. Each system packages its own desktop host, and a machine of another architecture than the package's is refused; no package carries or publishes a device kit, which a release candidate makes ([Device helper release bundles](#device-helper-release-bundles)) |
| `node desktop/scripts/smoke-package.mjs <installed app folder>` | On Windows or Linux only: takes the folder the system's installer put the app in, prepares its runtime (on Windows the copy under the private home that `hide runtime prepare` makes), and with a private home (stand-in `claude` and `codex` programs in `~/.local/bin`, so both agents are installed) and state folder checks the package carries no Herdr and no macOS `hide-live-speech` helper and, on Linux, that every ELF file it installs finds each library it links (which the Electron host, never started by these checks, would otherwise fail on at its first launch), then runs the device helper, `hide-agent-hooks doctor`, and `hide connect`, `/health`, the embedded shell, first-launch CLI and hooks, a command from a fresh shell, the completed retirement row, replacement by a second package fixture, refreshed paths, same-build reuse, standalone refusal and `hide stop`, then waits for each daemon pid it started to end (ten seconds, a named failure beyond that); on Windows it also checks that the next prepare removed the first build's runtime copy; `.github/workflows/package.yml` runs it after installing each package, and `desktop/scripts/smoke-windows-installer.mjs` checks the Windows installer's install, reinstall while the daemon runs, and uninstall. It refuses macOS, where first-launch kit behavior is covered by the isolated desktop suite |

### The screen reader the app ships

Ask with a hotkey reads the screen with agent-desktop (vercel-labs/agent-desktop, Apache-2.0), which the app runs as a child of its own ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md), Ask with a hotkey); this repository does not carry it.
`contracts/agent-desktop.json` pins its version and, for macOS arm64 and x64 and Windows x64 and arm64 (D5), the release archive's URL, size and SHA-256 (the digests GitHub publishes for the release's assets) and each file's SHA-256: `agent-desktop` and `agent-desktop-macos-helper` on macOS, `agent-desktop.exe` on Windows; Linux has no entry this round.
`node desktop/scripts/agent-desktop.mjs [--target <platform>-<arch>] [--out <folder>]` downloads the archive into `~/.cache/hide/agent-desktop/`, refuses it unless its size and digest are the pinned ones, unpacks it and refuses a file whose digest differs, and writes the files, executable, to `desktop/vendor/agent-desktop/<platform>-<arch>/` (ignored), where the app run unpackaged finds them, replacing only those files and only once every one is checked; a folder holding anything else is refused, and one that already holds exactly the pinned files is left alone.
`package.mjs` runs the same fetch for the target it packages, so a package ships the pin of its own target: Hide packages macOS arm64 and Windows x64 today, and the macOS x64 and Windows arm64 pins wait for packages of those systems (operator decision, 2026-12-14). It puts the files flat in the resources folder beside `hide`, where the packaged app finds them; the package fails when a file did not land, and a Developer ID build signs them with the other programs' entitlements.
Its licence notice is `desktop/resources/THIRD_PARTY_NOTICES/agent-desktop-APACHE-2.0.txt`.
`HIDE_AGENT_DESKTOP_PATH` names another build for a live check (`desktop/src/main/env.ts`).
A newer agent-desktop moves the version, every digest and the notice together.

Every build of `hide` carries the version and commit `hide version` reports (`hided/build.rs`): `HIDE_VERSION` if it was set for the build, else the crate's version, and `HIDE_COMMIT`, else for a release build the checkout's `HEAD`.
A release passes `HIDE_VERSION` from its tag; a local package leaves it unset and `package.mjs` names the build after the newest `v<version>` tag behind it and its commit, `0.4.0-main.<commit>` (`.dirty` when tracked files differ), so a local build never claims a release, even on a tagged commit, and its version is no release number the app would update from.
`package.mjs` sets both to what it ships and refuses to package when it cannot read the commit; a debug build given no `HIDE_COMMIT` reports none, because following `HEAD` would rebuild `hided` after every commit.

The app attaches to whatever daemon the environment names: without `HIDE_STATE_DIR` it is the operator's own at `~/.hide/state`.
For QA, set `HIDE_STATE_DIR`, `HOME` and `HIDE_DESKTOP_USER_DATA_DIR` to private paths, as `desktop/e2e/fixture.ts` does and refuses to launch without.
Use `web/e2e/platform-fixture.ts` for the native executable and tool paths and for Windows `USERPROFILE`, `APPDATA` and `LOCALAPPDATA` inside that private home.
The fixture C shim needs the runner's native compiler, `cc` on Unix or `clang.exe` on Windows, which Playwright's `globalSetup` runs once before any test (`web/e2e/shims/build.ts`); this is a fixture prerequisite, not an installed product requirement.
A packaged app does not need `hide` on `PATH`: it ships its own CLI, and only falls back to a login-shell PATH search and the well-known install directories when its own bundled CLI is somehow missing (see `docs/ARCHITECTURE.md`, The desktop host).
macOS may refuse the unsigned app's first launch until it is opened once with Open from the context menu.

The desktop e2e runs beside the operator's own work on the same Mac (issue 232).
Every launch through `desktop/e2e/fixture.ts` passes `--hide-show-inactive`, so the host shows its window behind every other window without activating the app and a second launch never focuses it, and `--disable-backgrounding-occluded-windows`, so the window keeps painting behind the operator's and a capture by window id is current.
The fixture also preloads `desktop/e2e/focus-guard.cjs` into the app, which records into a per-test file each time this app becomes active or a window takes the keyboard, from launch to quit, and fails any test not tagged `@needs-focus` that recorded one; specs take `test` from the fixture, and `launch` refuses a test that did not.
It also says someone sits at the computer, since a test's presses are no input of the system's and what a window shows to an empty chair is not read (`desktop/src/main/computerUse.ts`).
The guard sees only this app, so a spec that could reach another program (a browser, Finder, the folder picker) stubs it, as the existing ones do.
A spec that needs the key window or native input (a page holding the keyboard, a pinch, a native drag) carries the `@needs-focus` tag (`NEEDS_FOCUS` in the fixture) and focuses the window itself, a browser page through `focusPage` once the host shows that page, which gives the page the keyboard only after the window's `focus` event says macOS made it the key window; `pnpm --dir desktop e2e --grep-invert @needs-focus` runs everything that leaves the operator's keyboard alone, and CI runs the whole suite.
The suite runs the focus tests after every other one (`desktop/playwright.config.ts` puts them in a project that depends on the rest): a focus test brings its app forward and quits it, and on a machine with no other app in front, a CI runner, macOS then activates the next app that opens, which failed every background test after the first focus test.

## Device helper release bundles

Every platform a device kit is made for is named once, in `contracts/device-kits.json`: the manifest's format and name, the archive name, the four programs, and for each platform its Rust target, the job that produces it, its program suffix, the executable header its programs must have and any runtime files beside them.
The core (`hide-node/src/ssh/kit/`) and the packaging scripts (`desktop/scripts/device-helpers.mjs`) read it, and `scripts/check-device-kits-single-source.py` fails when a platform name appears anywhere else in their code, so a new platform is one entry there and a runner.
It carries Linux x64, Linux ARM64, macOS ARM64 and Windows x64; an Intel Mac or a Windows ARM PC is refused at the probe, before anything is installed, with the reason the contract gives ([INSTALL.md](../INSTALL.md#what-each-system-supports)).
No app carries a device kit or its manifest: a core of any system fetches `device-bundles.json` and the kits it names from its own release (with-hide/hide-private#501 decision 1).
The packager verifies foreign bytes without executing them, by their executable headers.

`.github/workflows/device-helpers.yml` is the reusable producer of the Linux kits.
Its required string inputs are `source-sha` (full public source commit), `version` (the app version, optionally prefixed with `v`) and `build-order` (decimal order, including `0` for a fixture).
It explicitly checks out the public repository.
The Linux runners build natively on `ubuntu-24.04` and `ubuntu-24.04-arm` using the existing package recipe after the web build.
No new cross-compilation toolchain is needed.
Targeted output stays in this worktree's `target/<triple>/release`; host release binaries stay at `target/release`.
Never redirect a release target directory.

| Artifact | Download into this checkout | Contents |
| --- | --- | --- |
| `hide-device-helper-linux-x86_64` | `desktop/out/device-helpers/linux-x86_64/` | `hided`, `hide`, `hide-agent-hooks`, `hide-holder`, `manifest.json` |
| `hide-device-helper-linux-aarch64` | `desktop/out/device-helpers/linux-aarch64/` | same five files |

Each producer manifest records platform, source commit, version, build order and each helper's SHA-256.
`package.yml` resolves one identity with `desktop/scripts/build-identity.mjs` and calls the producer on every call, beside the Windows and Linux packages.

The kits are made once per run by its `device bundles` job, with `desktop/scripts/device-helpers.mjs bundle <version> <source-sha> <build-order>`: every kit of the contract whose producer is not the private publisher (`makeCandidateKits`), today both Linux kits and the Windows kit.
It needs both helpers and `compile (windows)`, and reads each producer's output where it downloaded it (`candidateKitSources`):

| Producer | Downloaded into this checkout | Checked against |
| --- | --- | --- |
| `device-helpers` | the two helper artifacts, as above | each helper's `manifest.json`, its executable header and digest |
| `windows-compile` | `hide-windows-release-binaries` into `desktop/out/windows-compile/` (`target/release/*.exe`, `desktop/out/release-binaries.json`), and `scripts/fetch-conpty.py --out desktop/out/windows-compile/holder-conpty` | the binaries' record (`checkReleaseBinaries`), each program's PE header, and the ConPTY pin in `contracts/conpty.json`, which the fetch refuses any other digest of |

The Windows kit is therefore the bytes the Windows app packages, from the one Windows compile of the run, with no second build; Windows bytes stay unsigned.
The job keeps the three archives, and no manifest, as the `hide-device-bundles` artifact; it writes each kit's name, digest and size to the job summary.
No package waits for it or carries its output: each package needs only its own compile, and a failed helper or Windows compile skips the candidate's receipt.
A local package (no `HIDE_VERSION`) needs neither helpers nor kits: a core of that build takes another platform's kit from the release it was made after ([Which programs a device gets](#which-programs-a-device-gets)).
`desktop/scripts/device-helpers.mjs build <platform> <version> <source-sha> <build-order>` is the Linux producer command on its matching runner after dependency installation and `rustup target add <triple>`.
Making a kit refuses missing members, a different source/version/order, digest mismatches, links, files above 512 MiB and incorrect executable headers.
Downloaded artifacts need not retain executable mode bits.

`makeDeviceKit(platform, folder, version, output)` makes one archive from a folder holding exactly the kit's files under their kit names and answers its manifest entry, read back from the archive by `readDeviceKit(platform, archive, version)`, the core's checks in JavaScript.
The bytes are taken as they are: no program is signed, stripped or rewritten on the way into an archive.
Each archive is one gzip-compressed USTAR archive holding exactly the kit's files as regular entries under their `/`-separated paths: the four programs, with the platform's suffix (`.exe` on Windows), and the runtime files the contract lists, such as the Windows holder's ConPTY runtime under `holder-conpty/`; a Linux or Mac kit is the four programs at its root.
A device is sent every file, the pane holder apart from the helper's version folder (PRD engine-bundle-3-core-owns D-22, `HelperPackages::payload_for`); no archive carries Herdr (PRD engine-bundle-4-herdr-removal D-2).
No links, folder entries, extended attributes or PAX records belong in an archive.
The archive's name is `hide-device-<platform>-<app-version>.tar.gz`, without a leading `v` in the version.
The uncompressed total and the compressed archive are each capped at 512 MiB; a 1.2.11 kit is about 300 MB unpacked, two programs of 132 to 145 MB each, so the earlier 256 MiB cap stopped its release.

`device-bundles.json` has `format: 4`, `version`, full `commit`, decimal string `order`, and `platforms` keyed by every platform of the contract.
Format 3 named only the two Linux kits, for the manifest each app carried; format 2 carried Herdr beside the holder and format 1 had no holder; a core reads only its own release's manifest, so no build reads two.
Each platform records `asset`, archive `sha256`, archive `size` in bytes, and `files` keyed by the kit's file names, each with its final `sha256` and `size`.
Hashes are lowercase SHA-256 hex.
`writeDeviceManifest(output, identity, entries)` writes it over one entry per contract platform, each an archive already in `output` with that size and digest, and refuses anything less.
`desktop/out/device-bundles/` keeps the intermediate output, never anything under `/tmp`.

The private publisher (with-hide/hide-private#501 N4) takes `hide-device-bundles` from the release candidate run it selected, as it takes the Linux and Windows packages and [the Mac binaries](signing-and-candidates.md#the-candidates-mac-build), and requires each archive's entry, read with `readDeviceKit`, to equal the receipt's `device_kits`.
It signs the Mac programs for the app, makes `hide-device-macos-aarch64-<app-version>.tar.gz` from those signed bytes with `makeDeviceKit`, and writes `device-bundles.json` over the three candidate archives, taken unchanged, and its own with `writeDeviceManifest`; it builds no helper and compiles no binary itself.
The Mac kit needs no notarization: files a core uploads over ssh carry no quarantine attribute, so Gatekeeper never assesses them.
It must publish the four archives and `device-bundles.json` on the **same public `v<app-version>` release** as the Mac app, which must be immutable.
Do not re-sign or repack an archive after the manifest is made, and do not substitute output from another source or run: a kit made again would not be the same bytes, and every kit download of that release would be refused.
The public release validator and draft writer require 23 assets in total: the 15 installers, checksums, updater files and blockmaps and the three updater files' signatures, plus a kit for every platform of the contract and their manifest.
They refuse a release short of a kit before anything else, verify that the manifest names this release and source and every platform of the contract with each kit's files, and verify each kit's size and SHA-256 against the manifest; draft preparation also requires its source commit to match the release event before any GitHub request.
The private workflow is maintained outside this repository; the public producer and package run do not establish that publishing is connected or a release has shipped.

### Which programs a device gets

Every core picks a device's programs by one rule (`HelperPackages`, `hide-node/src/ssh/kit/select.rs`), on the connection worker and never under the runtime mutex.
A developer's `<name>-<os>-<arch>` file in the build's folder comes first (`holder-conpty-<os>-<arch>` for the Windows runtime folder); for the core's own platform, its own programs under their system's names come next; for any other platform the contract carries, the kit of this build's release, or of the release a local build was made after.
From a folder a device gets exactly the runtime files its kit names, the files a release kit carries, and a folder short of one is refused with its name; the Windows kit's runtime is held to `contracts/conpty.json` by hide-node's contract test, which a change to the pin runs.
A local build, named `<release>-main.<commit>` after the newest release behind it, takes that release's kit (`KitRelease::Base` in `hide-node/src/ssh/kit/manifest.rs`), so a build the operator installs from a checkout connects a Windows or Linux device as a release does.
Its device then runs that release's programs, which the build reaches while the two speak one node protocol (`hide_node_link::protocol::PROTOCOL_VERSION`); a device whose node answers in another is refused as unsupported with the release it runs and the two things that connect it again, a release that speaks the build's protocol or the build's own programs in the developer folder.
A change to what a device's node does reaches such a device only with those programs, so a check of that change on another platform stages them.
A build with no release behind it (a `0.0.0-` version, one without a commit, or one no package numbered, such as a plain `cargo build --release`, whose build order is 0) downloads nothing, and its refusal names the developer folder: `node desktop/scripts/device-helpers.mjs stage <device-bundles.json> <archive> <folder>` checks a release or CI kit against its manifest and unpacks it there under those names.

The connection worker fetches `https://github.com/with-hide/hide/releases/download/v<release>/device-bundles.json` (the app's version, or the release a local build was made after), then the kit's archive, over HTTPS with at most five redirects;
a request fails once nothing arrives or leaves for 30 seconds, so a slow download that keeps arriving runs on, and half an hour bounds it in all (`hide-node/src/ssh/kit/cache.rs`, `RELEASE`); the manifest is capped at 64 KiB and a kit at 512 MiB.
Before any archive it refuses a manifest whose version, commit or build order differs from the ones compiled into the build (`hided::cli::RELEASE`), or for a local build whose version differs from the release it was made after, whose format is not the contract's, or which does not name exactly the contract's platforms and each kit's files.
It checks archive size and hash, then exact entry names, regular-file types, sizes, file hashes and the programs' executable headers before atomically publishing a cache slot.

The cache path belongs to `hide_kit::layout::device_bundle_cache`: `~/.hide/cache/device-bundles/`.
It holds the lock file, the release's manifest, `recent` (the slots from most to least recently used), one staging folder for the download in progress and one slot per platform a device of this account needed; any other entry is refused, never removed.
A five-second process lock serializes cache access, and a kit's bytes are read before the lock is released, so another build cannot evict a kit while it is read.
Everything in it, the staging kit and its archive included, stays within 1024 MiB: a download that would pass it first removes the least recently used slots.
A fixed slot per platform would have held four 512 MiB kits beside a 512 MiB staging kit and its archive, 3 GiB, so the four platforms share one limit instead; a kit of today's size (about 300 MB with a 120 MB archive) leaves room for one more slot beside its download.
A reconnect verifies and reuses its cached bytes offline; a slot of another build or with changed bytes is replaced, and a failed download leaves no usable partial kit.
Every exit explicitly cleans staging before releasing the cache lock; if cleanup fails, the device reason retains both failures and a structured diagnostic names the platform and release, while Drop makes a backup attempt.
Files in the cache are inert private data; upload gives the verified programs executable permission on the device.
Missing releases, network failures and verification errors reach the existing device failure and Retry path.
Physical device startup, the private publisher and official signing/notarization remain separate verification claims.
