# Runners by system and the shards of each lane

- Code: `scripts/ci-plan.py`, `.github/workflows/rust.yml`, `scripts/prepare-ignored-tests.sh`, `scripts/tests/test_e2e_shard.py`, `desktop/playwright.config.ts`, `web/e2e/unit-sequencer.ts`, `hided/tests/it/wsl_device.rs`, `hide-vt/build.rs`
- Index: [TESTING.md](../TESTING.md)

## Where the macOS runners went

The organization runs 60 jobs at once and five of them on macOS, shared by every pull request of every repository, so a pull request takes a macOS runner only when it changes a macOS path (operator decision 2026-11-01).
`MACOS_PATHS` and `MACOS_CODE` in `scripts/ci-plan.py` are that one list, each entry with the macOS job that alone proves it:

| macOS path | The macOS job that proves it |
| --- | --- |
| A `hide-platform` Rust file that holds `target_os = "macos"` code, or a deleted one (its `Cargo.toml` holds none and is proved on macOS by main's push run) | Each system's form of the process, host, local stream, file and launchd login-item code is written there: `os contract (macOS)` runs its contract tests and a login agent on a real launchd (what an agent's run started to outlive it is checked there and on the Linux leg's real systemd user manager), and `omp SDK (macos)` the SDK boundary on it. A file with no macOS code (the WSL listing, the Windows listeners, path spelling) is proved on Linux and Windows. |
| `desktop/src/main/windowChrome.ts`, `menu.ts`, `notificationPermission.ts`, `editor.ts` and `updater.ts` | The desktop host's macOS forms (the title bar under the traffic lights, the app menu's macOS items, the notification permission, VS Code found by its bundle, the update from the zip), which only the macOS `desktop e2e` runs. |
| `desktop/scripts/macos-*.mjs`, `package.mjs` and `installers.mjs`, `desktop/resources/entitlements/`, `desktop/resources/hide.icns`, `desktop/native/` | The packaged macOS app with its signing, entitlements, icon and Swift helper, which only `compile (macos)` and `package (macos)` build and start. |
| `hide-vt/build.rs`, `hide-vt/build-inputs.json` | The macOS target and the macOS Zig and inputs of hide-vt's build, which `vt (macos)` builds. |
| `pr.yml`, the workflows it calls for a macOS job (`desktop-e2e.yml`, `os-contract.yml`, `vt.yml`, `holder-restart.yml`, `omp-contract.yml`, `package.yml`), `.github/actions/` and `scripts/ci-plan.py` | The CI that defines and chooses those jobs, which a change to it must show still runs. |

Such a pull request runs the macOS jobs its paths plan, as before: the macOS-only lanes `desktop-e2e` and `os-contract-macos` (`MACOS_ONLY_LANES`), and the macOS legs of `vt`, `holder-restart`, `omp-contract` and `package` (`MACOS_LEG_LANES`), which `pr.yml` adds through the plan's `macos` output.
Every other pull request plans neither: the plan leaves the macOS-only lanes out, `verify` requires them skipped as it does any unplanned lane, and the others run their Linux and Windows legs.
One lane takes a macOS and a Windows runner without such a path: `agent-journey-fake`, which runs the real CLI of each agent the pull request touches on all three systems ([VERIFICATION.md: The CI lanes](../VERIFICATION.md#the-ci-lanes)).
A web shell change, a desktop change outside the files above, a crate change and a desktop e2e spec therefore start no macOS job.
A plan that cannot list the changed paths, or meets a change that is not an add, modify or delete, runs the macOS jobs, since it cannot show they are not needed.
Main's push run and the nightly's `verify` call plan every lane with every macOS leg; the nightly also runs the macOS web `@platform` tests, the remote mailbox lane on macOS and the performance lane, which no `pr.yml` run starts.
`MacosOnPullRequests` in `scripts/tests/test_ci_plan.py` checks the rule, the list against the tracked files and the legs `pr.yml` passes.

The reason is the queue, measured by the merge lead over the last 40 green `pr.yml` runs, 2026-10-31 to 11-01, from each job's start and end times:

- The 20 pull request runs that ran macOS jobs took a median 36 minutes (23 to 69); the same runs would have ended at a median 23 (17 to 27) without their macOS jobs.
- A macOS job was the last to end in 24 of the 40 runs, a Windows job in 6 and a Linux job in 10.
- The macOS jobs' own run time is short (desktop e2e 15 to 17 minutes, os contract 2, package 3 to 4, vt 5, omp 2); the rest was waiting for a runner, up to 48 minutes for a desktop e2e shard, 53 for the os contract and 36 to 42 for `package (macos)`.
- Main's push runs took a median 55 minutes, which would be 26 without macOS.
- When CI is quiet, the floor is Windows `package` and `windows e2e` at about 25 minutes; the Windows web lane's three shards (below) now finish near 11 rather than the 22.4 a single job took, so the floor it once set is shorter.
- Moving the screenless macOS jobs to the Mac mini ([BUILD.md](../BUILD.md#the-mac-mini-ci-runner)) helped little, because the jobs that waited need a screen or a login session and stayed hosted.

The accepted risk is a pull request that breaks only macOS merging green, with main's push run, or the next nightly for its macOS-only jobs, the first to show it.
It happened before, when a web shell or crate change left `desktop e2e` out until issue #1288: #1106 (the session record, `session-work-ledger.spec.ts`) and #1147 (the file tree a lane close keeps, `right-lane.spec.ts`) kept main red 92 and 103 minutes on 2026-10-15, and of 400 failed runs from 2026-10-05 to 2026-10-27, 33 failed only in the macOS desktop suite.
So a main push run that fails only in macOS jobs does not stop merges; it is fixed before the next release, whose tagged commit's main `verify` must pass, macOS included ([CONTRIBUTING.md](../../CONTRIBUTING.md#when-mains-push-run-fails)).
A pull request that wants its desktop specs run on macOS before it merges can run `gh workflow run nightly.yml --ref <branch> -f lane=macos`.
The desktop `@platform` tests run on Windows in a pull request only when it changes a Windows path `windows desktop` proves ([Where the Windows runners went](#where-the-windows-runners-went)), and on Linux only in the nightly.

The remote mailbox lane runs `hided/tests/it/device_own_engine.rs`, a device of the core's own engine (PRD engine-bundle-3-core-owns B35): it stages the built `hide-holder` (the lane restores the vt lane's Zig inputs for it) beside the shipped `hided`, starts a pane by the node link's pane requests, proves a caller in another pane by that pane's holder record, ends the link and its node, and checks the next link's node finds the pane with the same process and that no file of Herdr's reached the account.
It runs `hided/tests/it/shared_process.rs` too, the daemon of this machine asked by a program of an agent's shared background process ([ADR 0009](../adr/0009-hided-websocket-boundary.md)); a device's node is asked the same in `device_own_engine.rs`.
It also runs `hided/tests/it/bot_at_work.rs`, a Hide Bot at work under a daemon that idles, is killed, is stopped and starts again ([holder-lanes.md, A bot's room](holder-lanes.md#a-bots-room)).
Its asker program waits for the test before it asks the node's pane socket, and the test releases it once the node's proof of the pane says it runs: the holder writes a pane's record as running after its program started, and a program that asks in between is refused as a pane the node does not know yet, once, with no retry (with-hide/hide-private#503).
Each test's loopback `sshd` (`hided/tests/it/support/sshd.rs`) chooses its port by binding port 0 and letting it go, so another test's server can take the port before this one binds; the server is ready only when its own log says `Server listening on 127.0.0.1 port N.`, never when a connection to the port succeeds, because that reaches whichever server holds it, and a server that lost the bind (`Address already in use`) is started again on another port (with-hide/hide-private#210); a restart on the same port reads only the log lines its own server wrote, since the log is appended to, and names a port another server took while it was down.
Locally: `bash scripts/verify-cargo.sh cli`, then `HIDE_TEST_HOLDER_BIN=$PWD/target/debug/hide-holder bash scripts/verify-cargo.sh nextest -p hided --test it -E 'test(/^(remote_delivery|node_contract|system_ssh|device_own_engine|bot_at_work|shared_process|stress_gate_canary)::/) & !test(protocol24)' --run-ignored only`.

## Where the Windows runners went

A pull request runs a Windows job only when it changes a path that job proves, and main's push run and the nightly run every Windows job (operator decision 2026-11-21, the macOS rule above applied to Windows).
Measured over 28 hours (191 pull request `verify` runs), a run that ran lanes took a median 27.1 minutes, and `windows check` (about 24 minutes) and the Windows e2e shards were its longest jobs and held the most runner slots; over two weeks, 39 of 285 failed pull request runs failed in Windows jobs only.
`scripts/ci-plan.py` decides it per lane, as `MACOS_LANE_INPUTS` does for macOS: `windows_lanes` names, for each changed path, the Windows jobs that prove it, and the plan keeps those and drops the rest.
The Windows-only lanes (`WINDOWS_ONLY_LANES`: `windows-check`, `windows-e2e`, `windows-desktop`, `windows-wsl`, and `agy-contract`, whose pull request call runs Windows alone) are planned or left out; the Windows legs of `relay-protocol`, `os-contract`, `vt`, `holder-restart`, `omp-contract`, `agent-journey` and `agent-clis` (`WINDOWS_LEG_LANES`) follow `plan`'s `windows-legs` output.

| Windows path | The Windows jobs that prove it |
| --- | --- |
| A CI definition that defines a Windows job (`pr.yml` and the workflows it calls with a Windows runner, `.github/actions/`, `scripts/ci-plan.py`), a path no rule narrows, a change that is not an add, modify or delete | Every Windows job its plan has |
| Rust code that holds Windows code (a `cfg` or target naming Windows, over several lines or nested in `any`, `all` or `not`, `std::os::windows`, `win32`), a Rust file whose module is declared under a Windows `cfg` or inside a module that is, a crate's `Cargo.toml` or `build.rs`, `Cargo.lock`, a deleted Rust file in the Windows layer | `windows check` and the Windows legs of the crate's own lanes (the OS contract, vt and the holder, agy, WSL, the relay); not the Windows e2e suites, which drive the app, nor the journey's Windows forms, which run its Python scripts |
| A path outside a crate named for Windows (`windows`, `win`, `win32`, `powershell`, `conpty`, `wsl` in its name) or a PowerShell, batch or NSIS script | The Windows jobs of the lanes the path reaches; inside a crate, the Rust row's |
| The web files whose Windows form differs (the host bridge, `revealExternal.ts`, the chords and their labels, the keyboard and keys, terminal links) | `windows e2e` and `windows desktop` |
| Desktop, web or script code with a `win32` branch, a Python `os.name` or `platform.system()` branch, a C `_WIN32` branch or a shell's `MINGW*\|MSYS*\|CYGWIN*` case | The Windows jobs of the lanes the path reaches: `windows desktop` and, for `desktop/src/main`, `windows check`, whose Vitest step runs the host's unit suite; `windows e2e` for a web e2e helper; the journey's Windows forms for its scripts |
| The pins a Windows leg installs or runs from: `contracts/agent-clis.json`, `contracts/agent-journey.json`, `contracts/device-kits.json`, `hide-vt/build-inputs.json` | The Windows jobs of the lanes that read them (agy's contract and the Windows legs of the agent CLIs, the journey and the holder restart for the agent pins) |
| A package input with no Windows code | `package`, which builds and installs the Windows installer and makes the Windows device kit on every run of its lane |

A Rust file outside the Windows layer (`WINDOWS_LAYER`: `hide-platform`, `hide-shell`, `hide-holder`, `vendor/portable-pty` and the WSL lane's files) is read change by change, not whole: it plans `windows check` only when a changed line holds a Windows marker or a changed hunk lies inside an item that carries one.
`windows_items` finds each item from its marker, or the attribute the marker sits in, to the end of the item, statement or block it is on, by matching brackets with strings, characters and comments skipped; an `if cfg!(windows)` keeps its `else` with it.
A file it cannot read with certainty (brackets that do not balance, a string or comment left open, a marker inside a macro's body, an inner `#![cfg(windows)]`, a side git cannot read) counts as touched, never as untouched.
Before any of that, `windows_module` finds where the file's module is declared in its crate (`git grep` at the pull request's head, or its base for a delete: a `mod` of its name above its folder, or a `path` attribute naming it) and follows the declarations up to the crate root; a declaration inside a Windows item makes the whole file Windows, and a file no module declares counts as Windows.
So a change outside the Windows block of a shared file meets Windows on main, not on the pull request.
A file in the Windows layer, where each system's form is written, runs Windows whatever line changed, as does any file the plan cannot read as a diff.
A test tagged `@platform` is no Windows path by its tag: the Linux suite runs it, and its Windows leg runs on main and in the nightly, as its macOS leg does.

On the 70 pull requests merged before 2026-11-21 (#2503 to #2794), read with each one's own diff, 39 plan neither `windows check` nor `windows e2e`.
The others change CI, the Windows layer, a line of Windows code or a hunk inside a Windows item, a web file with a Windows form, or a path no rule narrows yet (`Cargo.lock`, a lockfile, `.config/nextest.toml`).

The accepted risk is the macOS one: a pull request that breaks only Windows merges green, and main's push run, or the next nightly, is the first to show it.
A main push run that fails only in Windows jobs does not stop merges; it is fixed before the next release, whose tagged commit's main `verify` must pass, Windows included ([CONTRIBUTING.md](../../CONTRIBUTING.md#when-mains-push-run-fails)).
The plan has no way for a pull request to ask for lanes by name, since every lane follows from its paths; a pull request that its author knows is risky on Windows runs the Windows web and desktop `@platform` suites and agy before it merges with `gh workflow run nightly.yml --ref <branch> -f lane=windows`, and one Windows test file with `gh workflow run repeat.yml --ref <branch> -f runner=windows`.
`windows check` itself is `windows-check.yml`, whose Rust side is laid out as the Rust lane's shards are ([below](#the-rust-lanes-shards)): the tests are built once, packed, and run by shards that compile nothing.

- `build core tests` and `build other tests` pack hide-core's tests and every other member's, side by side.
  hide-core's test crate alone takes most of the compile, so on one runner everything else waited for it: 14.0 minutes for one archive of the whole workspace against 9.7 and 7.0 for the two (run 51193920648).
  Between them they build every target of the workspace, which is the proof that it compiles for Windows.
- `core tests` (two shards) and `other tests` (three) each wait for their own archive alone, so a slow build holds back its own tests and not the other's.
- `prepared tests` runs the ignored tests that start panes in the built pane holder with its pinned ConPTY runtime, and the one that asks the runner's own OpenSSH, one at a time, with the holder and `hide` the archive holds; beside them it runs every `gh` and `glab` command line through the oldest releases Hide supports ([lanes.md](lanes.md#the-oldest-gh-hide-supports)).
- `web unit` runs the web and desktop unit suites in three shards, the desktop one in the first.
  One runner can be two to three times slower than another: over seven runs on 2026-12-26 the first of two shards took 265 to 477 s of its step's 600, and run 51976029692 was stopped there with no test failing.
  No one file is the cause: about half the time is tests and the rest is each file reading its modules and its page, so fewer files a shard is what shortens it.
  `web/e2e/unit-sequencer.ts` deals them by size, the largest left to the shard with the least so far, because vitest's own dealing, equal numbers by the hash of the path, put the three slowest in one shard: it took 319 to 341 s and the others 167 to 242 (run 51985578657), against 146 to 271 for all nine dealt by size (run 51989201372).
  A fourth worker on the four processors is no way out: on one runner it saved at most 5 % and ran 16 tests of one file into failure (run 51981468575).
  The relay WebAssembly is built in a step of its own, since its 41 to 77 s are no part of the suite.

Until 2026-12-23 one job built the tests and then ran 49 `nextest` calls in a row, each naming the tests that may run, so a new test ran on Linux alone unless its author also named it there: 1,671 of about 12,600 tests ran on Windows, in 25 minutes.
All 1,671 run in the new layout, among 7,876, and none failed (run 51207341036).
With shards that waited for both archives, that run took 18.0 minutes on four and run 51218021670 18.2 on five, because the slower build, 7 to 12.8 minutes by the runner it gets, held every shard; so each archive has its own.
The lane now names only what it leaves out:

| Left out on Windows | Why |
| --- | --- |
| `hide-platform`, `hide-vt`, `hide-holder`, `hide-holder-protocol`, `hide-relay`, `hide-relay-protocol` | A Windows lane of their own runs each whole, with what it needs prepared (`os contract`, `vt`, `relay-protocol`) |
| hide-core's `runtime::tests` and `runtime::desk`, but for the eleven modules the core shards' `TESTS` keeps | Time: they would take as long here as everything else together. They drive the core's state with a stand-in engine, node and clock, and the Rust lane runs them. They do not all pass here: 344 of 3,544 failed in the one Windows run of them (51193920648), 163 because their fixture spells a path with `\`, reads `HOME` or starts `/bin/sleep`, and 181 that nobody has read yet (#4385). The kept modules hold a case only Windows has: a folder in its spelling, a program it starts or ends, its time zones |
| A test marked `#[cfg_attr(windows, ignore = "...")]` | Its own reason, beside it ([rust-tests.md](rust-tests.md#writing-a-rust-test)) |

A test for a Windows case in the core's state goes in a kept module, or its module is added to that `TESTS` once its tests pass on Windows, which `gh workflow run repeat.yml --ref <branch> -f runner=windows -f rust='hide-core:lib:runtime::tests::<module>'` shows.
The lane is still one `windows-check` lane to the plan and to `verify`, which waits on the call: a called workflow fails when one of its jobs fails or is cancelled, and no job of this one has a condition that could skip it.
`WindowsOnPullRequests` and `RustChange` in `scripts/tests/test_ci_plan.py` check the rule with the paths of real merged pull requests, the item reader with items cut from the files whose Windows code most often met a pull request, and the legs `pr.yml` passes.

## WSL device lane

`hided/tests/it/wsl_device.rs` connects a real WSL 2 distribution of GitHub's Windows runner as a device, through the product's own `wsl.exe` connector, with this build's Linux helper, command, hooks and holder.
The runner runs WSL 2 itself, not WSL 1 (WSL 3.0.3, a 6.18 WSL 2 kernel, systemd as process 1, measured on `windows-latest` on 2026-10-28), so the lane proves the WSL 2 path and no WSL 1 path exists to prove.
`wsl-device.yml` builds the Linux programs on a Linux runner, because the Windows runner cannot, and hands them to the Windows job as an artifact; `setup-wsl` makes a fresh `Ubuntu-24.04` with its first-run setup undone.
Before WSL starts, `scripts/ci-apt-dns.sh` checks the Ubuntu package hosts and leaves a working default resolver alone; Azure's default resolver returned `SERVFAIL` in Windows as well as WSL, and failed the Linux package lane too (with-hide/hide-private#871).
Only a GitHub-hosted runner with failed lookups tries the public candidates `1.1.1.1` and `8.8.8.8` until resolution succeeds; Windows also checks each candidate before selecting it on its default-route interfaces, leaving WSL's normal DNS tunnel intact.
A separate root step runs `scripts/ci-apt-install.sh` in the checkout mounted in WSL to install `git`, `python3` and `openssh-server`.
The shared installer checks DNS before downloading, with both DNS and downloads inside its existing 300-second network budget.
Linux lookups each take at most five seconds; a failed default is repaired through `systemd-resolved` on the runner or through the resolver file of a bare Ubuntu container, and failed resolution after repair fails installation before any package is fetched.
The relay service-check lane uses that same installer and DNS rule.
The Linux package lane's local deb installs, bare Ubuntu smoke and downgrade fixture check DNS with the same helper, then keep their direct apt commands and options: the shared installer's download/offline phases accept only repository package names and refuse local deb files and options.
The step prints the WSL version, and on failure also prints the distribution's resolver file, configuration, kernel and bounded hostname lookups; its ten-minute backstop bounds WSL startup and offline package installation too.
It does not complete first-run setup or change the default user before the tests.
The test owns that distribution, which nothing else on the runner uses: it reads the listing without starting anything, is refused while the first-run setup is undone, adds a user and makes it the default as the setup would, then installs, reads a Git project by its Linux path, types into a pane once, ends the link and checks the helper ended inside WSL while the pane's holder stayed (the same holder process ids before and after), reconnects with nothing sent again, kills a second process of its own that holds a link (`a_link_owner_that_is_killed`, which runs only when the main test starts it, so the lane does not name it) and checks that helper ended too while the same holder processes stayed, as a hided that crashed would leave them, is refused for another default user, and stops the distribution to check that an attempt without leave leaves it stopped and one with leave starts it.
A second walk, run after or before the first but never beside it (`--test-threads 1`, since both own the distribution), follows the operator's journey over the same link (`a_wsl_device_keeps_a_windows_drive_project_its_page_and_hide_ai_across_a_reconnect`): a folder under `/mnt/c` is refused as a project until the operator's confirmation of it comes with the request, and its file reads through the link; a page server started in a pane inside WSL answers through a page forward on the link; a Claude Code session file written inside WSL answers its title and its own Linux path to the Windows core, which no test on one system sees; a Pi request runs a stand-in CLI in the distribution user's `~/.local/bin`, which answers with `uname` and the user's name; then the link ends and a reconnection without leave to wake finds the same server, the same project and a new answer.
It drives the link the core drives, not the core: the first run that sends these calls on a real PC is the operator's check.
Stopping a distribution and changing its default user are the test's on a runner only; on a person's PC Hide never does either.
The step prints the WSL version and the install's counts it saw.
The same job is a Windows core dialing devices over Windows' own OpenSSH (`hided/tests/it/windows_ssh_device.rs`, with-hide/hide-private#501): it installs the OpenSSH Server optional feature and starts its service on a port of its own, since WSL forwards a port the distribution listens on (Ubuntu's own ssh on 22) to the runner's loopback, authorizes a key of its own for the runner's account in `administrators_authorized_keys` and signs in once with it, which also runs `ssh.exe` once before the walks start it beside a starting distribution, builds this build's Windows programs (`scripts/verify-cargo.sh cli`) and fetches the pinned ConPTY runtime, and adds `openssh-server` to the distribution.
Both walks lay the build folder out as the Windows package does (`hided.exe`, `hide.exe`, `hide-agent-hooks.exe`, `hide-holder.exe`, `holder-conpty`) and dial with `System32\OpenSSH\ssh.exe`, since the `ssh` first on the step's Git Bash `PATH` is Git's.
The Windows walk reaches the runner's own server into a device home below the account's (`HIDE_DEV_DEVICE_HOME`'s rule), and the Linux walk an sshd the test runs in the distribution's foreground on a loopback port WSL forwards, signing in with a key whose passphrase the row is asked once for the whole connection; each opens a project's file and Git changes, types into a pane on the device's holder through the link's terminal, and ends with no program of the node, its holders or a pane's shell running, by the processes that run a file of the device's folder (`hide_platform::process::running`) and what they started.
A walk that fails partway ends the same before the test reports it, and ends by force and names what is still running after 30 s, because a holder outlives a lost link by design.
They run after the WSL walks, which own the distribution while they run, and print how long each connection took and how its build reached the device.
The lane turns on, for the server's `sshd.exe`, the redirection guard Windows' OpenSSH installer sets (`install-sshd.ps1`, the image's `MitigationOptions`), which the optional feature's install leaves off, so every process of a session refuses a junction no administrator made, as on a PC.
A third walk (`a_windows_device_reaches_its_programs_through_no_link_under_the_redirection_guard`) plants an earlier desktop app's `hide.cmd` and `.hide-kit` junction in the device home's command folder, the junction made with `runas /trustlevel:0x20000` so its maker is no administrator, applies the device's kit through the link, and types `hide --version` into a device pane whose `PATH` starts with that command folder: the pane runs the device helper's own `current\hide.exe`, and neither the helper root nor the command folder holds a reparse point of the device's.
Once the device's kit holds the command folder, its `hide.exe` answers in a plain ssh shell, and so does the desktop app's command in the form its kit writes now, a hard link to `hide.exe` with a `hide.shim` naming the app's runtime copy (with-hide/hide-private#596).
A distribution that runs a Hide of its own is paired and connected to through `wsl.exe` too (PRD device-connect-iroh D-27), and that has no run inside a real distribution yet ([INSTALL.md](../INSTALL.md#what-each-system-supports) says so in its cell).
What runs is each layer under a stand-in: `hide-peer`'s `pipe` and `mux::streams` tests hold the transport, its admission and its streams on every system, the `windows check` job included; `hided/src/pairing_wsl.rs` runs the PC's calls (look, pair, switch, the carrier and what may start a stopped distribution) against a stand-in `wsl.exe` and `hide` on every Unix runner; and `pairing::a_pc_reaches_its_distributions_hide_through_hide_device_carry` (`hided/tests/it/pairing.rs`, Unix) runs the built `hide device accept-ssh --wsl` and `hide device carry` against a second daemon of the same machine, whose core proves its key over the command's input and output and is started by the command when it had stopped.
`hide-node/src/ssh/wsl_tests.rs` holds the same connector's rules on every Unix runner with a fake `wsl.exe` that logs each call: what a stopped distribution's attempt may run, the probe, the identity check, the resumed install and a child link's end, including one whose write is stuck on a child that stopped reading; `hide-platform/src/wsl.rs` checks that a `wsl.exe` that exits nonzero is never read as nothing running.

## The Rust lane's shards

The `rust` lane is `.github/workflows/rust.yml`, which `pr.yml` calls, so `verify` and the plan still see one `rust` lane.
It has four kinds of job, and the tests are built once.

- `build tests` compiles the planned crates' tests (the whole workspace in a full plan) and packs them with `scripts/verify-cargo.sh nextest-archive <file>`, `cargo nextest archive`, kept as the run's `rust-tests` artifact for a day.
  It is Linux's saver of the `workspace` set ([BUILD.md](../BUILD.md#cis-rust-caches)).
- `tests 1/5` to `tests 5/5` each download the archive and run their slice with `scripts/verify-cargo.sh nextest --profile ci --archive-file <file> --partition slice:N/5`.
  No shard builds: the script runs `cargo-nextest` itself for an archive, so `cargo`, rustup's proxy, installs no toolchain for it.
  A shard, and the repeat lane on an archived plan, run `rustc --version` once before the tests (`Install the pinned toolchain once`), because a test whose fixture compiles a program would otherwise make rustup's first install itself, several at once, and fail with "could not rename 'downloaded' file".
  `slice` deals the tests round-robin across every binary, so each shard holds a fifth of each binary, and the shards' counts add up to the tests one runner would run.
- `prepared tests` runs the ignored tests of the lane: the real-shell tests and the oldest gh and glab ([lanes.md](lanes.md#the-oldest-gh-hide-supports)).
  hide-core's come from the same archive, and hide-node's and hide-host's are compiled there, because a plan packs only its own crates and their dependents.
  They need the built pane holder, which `scripts/prepare-ignored-tests.sh` builds with cargo, and the login shells; the `hide` they start is the archive's.
  They ran in `build tests` until 2026-12-23, where the holder's build and their run held every shard back by a minute and a half.
- `lint` checks the shared feature set, the licenses and advisories when the plan's `deny` says so, formatting and Clippy beside the build, not before the tests; it saves the `lint` set, Clippy's check of the dependencies, which no test build makes.

The archive is extracted into the checkout, where `target/` was when it was built, and the script refuses `--extract-to` and the remap options.
A test reads paths the compiler wrote into it (`CARGO_BIN_EXE_*` for a binary it starts, `CARGO_MANIFEST_DIR`, a build script's `OUT_DIR`), and every Linux runner checks the repository out at the same path, so those paths hold on a shard; the archive carries the binaries and the build script output the tests link.
A trial before the split ran every test of `hide-agent-hooks` and `hide-shell` (489, among them the ones that start the `hide-agent-hooks` binary by `CARGO_BIN_EXE_`) from an archive extracted into a checkout whose own `target/` had been removed, with no `cargo` on `PATH`, and the three slices together ran each test once.

Each job that runs tests files the flaky ones it saw from its own JUnit report (`scripts/ci-flaky-report.py --suite rust`).

Five shards end the lane beside the web lane.
On 19 green pull request runs (2026-12-20 to 2026-12-23) three shards ran 329 seconds of tests each after about 50 of setup, started 9.2 minutes into a run and ended the lane at 16.1; the archive itself was ready at 7.
Five run about 200 seconds each and start when the archive is ready, so the lane ends near 11.5 minutes.
Locally, `bash scripts/verify-cargo.sh nextest-archive target/rust-tests.tar.zst -p <crate>` and then `bash scripts/verify-cargo.sh nextest --archive-file target/rust-tests.tar.zst --partition slice:1/5` run one shard as CI does.

## Balancing the e2e shards

The multi-shard web lane builds the daemon and web shell once in independent parallel build jobs, then each shard waits for both and downloads what they made over its checkout: `hided`, `hide`, the hooks, the pane holder and the phone relay's stand-in peer (`hided-debug-<lane>`), and `web/dist`, the phone app `web/phone-dist` and the relay WebAssembly `hide-relay-protocol/pkg` (`web-dist-<lane>`).
A pull request makes those builds once for both its web lanes: `pr.yml`'s `web-build` calls `web-e2e.yml` with `shards: 0`, which only builds, and `web-e2e` and the repeat of changed specs name it in `built-by`.
A shard on built output compiles nothing and runs `verify-web.sh web e2e-run`; until 2026-12-23 every shard built the WebAssembly, the stand-in peer and the phone app again, about 80 seconds of each.
The daemon builds on the lane's runner and the shell on Linux, whatever the lane's runner is, for the reasons the desktop lane's shell goes there (below); a macOS runner also took up to 4.8 minutes of the shell build's five-minute step in the nightly's macOS lane (2026-12-07 to 2026-12-16), where a Linux runner takes about two.
The shell build uses the same checkout, Node, pnpm, frozen lockfile, command and environment as the single-shard build; [BUILD.md](../BUILD.md#two-entrypoints) owns the artifact and failure contract.
A single shard with no `built-by`, a hand run's, builds in place, with no additional job or artifact transfer.
The multi-shard macOS desktop lane (`desktop-e2e.yml`) builds once too: the daemon, kit binaries and pane holder in one `build` job on the lane's runner, and the web shell in a `build-web` job on Linux beside it.
The shell goes to a Linux runner, not a second macOS one: the organization runs five macOS jobs at once, and a second macOS build job would hold another for the whole build.
A Linux-built `web/dist` is the same shell on every system: the bundle reads no system's environment (`vite.config.ts` has no system branch, and the one variable, the relay URL, is the same everywhere), and the relay WebAssembly it embeds compiles from the same locked source for the browser on any host.
Each shard downloads `desktop-binaries-<lane>` into `target/debug` and `desktop-web-dist-<lane>` into `web/dist`, and keeps installing its dependencies, the Electron runtime and Playwright's Chromium; on Windows it also fetches the holder's ConPTY runtime and sets the fixture programs up.
The `build` job is macOS's one saver of the `workspace` Rust set on main ([BUILD.md](../BUILD.md#cis-rust-caches)), and `build-web` only restores the binding tool, whose Linux saver is `web-e2e.yml`'s `build-web`; a single-shard call still builds in place and only restores both.
In `web-e2e.yml` a macOS or Windows lane's first shard still builds the WebAssembly on main, where it saves its own system's binding tool, so those tools keep a saver now that no shell build runs there.

Playwright's `--shard` cuts the tests in file order into runs of equal count, and a test takes from 1 second to a minute, so with four shards one web shard job took 11 minutes and another 6 (run `37402687007`, 2026-10-06).
It also runs a project's dependencies whole in every shard that holds a dependent test, which in the desktop suite is every background test (below).
A shard of a lane with more than one shard therefore runs the tests `scripts/e2e-shard.py split` deals it: each listed test (`playwright test --list`) weighs its seconds in the suite's own table (`--table`), a test the table lacks weighs the table's median, and the longest test goes first into the shard with the least work so far.
The same list and table always give the same shards, and every listed test lands in exactly one shard.
The shard runs them with `--test-list`, so Playwright's retry, the flaky report and `--grep` work as before; the script reads and writes UTF-8, because a title holds `›` and a Windows runner's default encoding cannot write it.
A title never holds ` › ` itself: `--test-list` splits a line on that separator, so such a test matches nothing in its shard file and `check` fails the lane (a desktop shard failed on one in 2026-11).

Playwright counts a `--test-list` that matches nothing as a pass, so the step does not trust the file: `e2e-shard.py check` fails it unless `playwright test --list --test-list <shard file>` lists exactly the tests `split` planned, and a list, a table or a plan it cannot read is one line and a failed step.
A `grep` that leaves fewer tests than shards leaves the extra shards no test; those steps end at once, which is what the old `--shard` did.
A plan that finds tests the table lacks, or a heaviest shard more than 15 % over the mean, prints a `::warning::` on the first shard's step and still runs: the table is a recording, and refreshing it fixes the warning.
`scripts/tests/test_e2e_shard.py` checks the split, the check, the encoding, the budget and both tables' shape.

A shard's step keeps its 20-minute timeout as a cap on a stalled run, never as the size of its work.
A lane sizes its shards to plan at most 60 % of that cap, and `split --budget <seconds>` turns a plan whose heaviest shard holds more into a `::warning::` on the first shard's step: the suite has outgrown its shards, and the answer is another shard in the caller's `shards:`, not a longer timeout.
Both lanes pass 720 seconds.
A macOS desktop shard costs one of the five macOS runners the organization runs at once and the setup of its own (checkout, the caches, its dependencies, Electron and Chromium), and the lane's one `build` job costs a third for the cargo build of the binaries (the web build runs on Linux), so the macOS lanes add the fewest shards that keep that margin.

The current web table is the median per listed test from the Linux web e2e jobs of eight green pull request runs (72 shard jobs, 2026-12-21 and 2026-12-22).
It lists 644 tests; the three that waited on the core's real minute, 438 seconds of the total between them, weigh what they take on a short one ([Wait for state, not time](strategy.md#wait-for-state-not-time)).
The existing `durations` command takes the median of passing lines, including a passing retry, and rounds to 0.1 second.
These weights include fixture setup and teardown charged to a test, but exclude report overhead, runner setup and queues; medians are neither a wall-time forecast nor p95 or causal speedup evidence.
The Linux lane is sized by when it ends, as the Windows lane is, because it is the longest line of a common run: a pull request's checks are to end inside 13 minutes of its start, and the lane plans to end inside 12, which leaves the rest for a slow runner.
The shards start 340 seconds into a run, when the daemon's build ends, a shard takes 55 before its tests and 12 after them, and fifteen shards are the fewest whose heaviest then ends inside 720; `scripts/tests/test_e2e_shard.py` holds the count to those measurements.
The Linux web lane deals by this table, and the Windows pull request lane by its own, `web/e2e/shard-durations-windows.json`: the median per listed test from the logs of 22 successful `web e2e windows` jobs, all on 2026-11-14.
All 88 listed tests have a passing observation, seven at least.
That table totals 763.8 seconds, and the Windows lane is sized by when it finishes rather than by its test work: the daemon build precedes the shards and each shard adds its own setup, about 288 and 114 seconds at the median of 115 jobs, so two shards plan 383 seconds each and finish near 785, over the 720 the lane targets, while three plan 255 and finish near 657.
The nightly's Windows web lane runs the same tests on the same runner, so it takes the same three shards from the same table, and `scripts/tests/test_e2e_shard.py` holds both calls to that count.
On one shard it ran the whole suite against one step's 20-minute cap: 15 to 18 minutes of it from 2026-12-02 to 2026-12-07, while the suite grew from 112 to 121 tests, until run [47996345840](https://github.com/with-hide/hide/actions/runs/47996345840) (2026-12-08) reached the cap at its 119th test with none failed.
The nightly's macOS web lane runs two shards from its own table, `web/e2e/shard-durations-macos.json`: the median per listed test from the logs of its 25 single-shard nightly jobs from 2026-12-02 to 2026-12-16, the 19 that passed and the 6 its step cap ended with every test they reached passing, which are the only nightly runs of that suite's newer tests, and of the two shards of the change's branch run [50184437300](https://github.com/with-hide/hide/actions/runs/50184437300), the only run of its four newest.
On one shard the suite grew from about 12 minutes of its 20-minute step (2026-11-04) to 16 (2026-12-01) and 19 to 20 (2026-12-10 on), and it reached the cap six times with none failed from run [47821414574](https://github.com/with-hide/hide/actions/runs/47821414574) (2026-12-07) on; run [49931405253](https://github.com/with-hide/hide/actions/runs/49931405253) stopped at its 123rd of 137 tests.
The table lists all 141 tests the lane lists, 1264.6 seconds; two shards plan 634 and 631 seconds, under the 720 a shard is sized to, and one plans 1265, so two is the fewest, and `scripts/tests/test_e2e_shard.py` holds the count to the table.
In that branch run the two shards' steps took 12m56s and 12m18s, and every test passed.
A macOS shard costs one of the five macOS runners and the lane's `build` job a second, so the lane takes no more shards than its step cap needs.
A change to the lane itself is measured on its branch by `gh workflow run web-e2e.yml --ref <branch> -f lane=windows -f runner=windows-latest -f shards=3 -f grep=@platform -f table=web/e2e/shard-durations-windows.json`, which is why the reusable workflow carries a `workflow_dispatch` entry beside its `workflow_call` one.

The desktop table, `desktop/e2e/shard-durations.json`, is the median over 20 runs of each test on the macOS runner (2026-10-17), and 0 for a test those runs only skipped (the packaged-app, device and SSH tests, which that lane skips); it deals the whole macOS suite in two shards, in a pull request (`pr.yml`) and in the nightly, while the Linux and Windows `@platform` legs run one shard each.
One job ran the suite in 1048 to 1166 seconds of its 1200-second step on main's last seven runs before it was split, and pull request #1306's run was ended at the cap with every test it reached passing; the table puts the suite at 1008 seconds and plans the two shards at 503 and 504.
A desktop shard runs with `--no-deps`.
The config runs the `needs-focus` project after `background`, because a test that brings its app to the front leaves macOS activating the next app that opens (`desktop/playwright.config.ts`), and Playwright runs a dependency project whole, never filtered by `--test-list`, `--grep` or `--shard`: without `--no-deps` the shard file for 57 tests, two of them `@needs-focus`, listed 100.
`check` refuses that shard, since Playwright lists the background tests its file left out.
With `--no-deps` the order is still the config's: the one worker runs the projects in the order the config lists them, and a failed test's retry right after it, so each shard runs its background tests, retries included, before its focus tests.
What `--no-deps` gives up is the skip: a background test that fails its retry too no longer skips the shard's focus tests, which still run and report, while the lane fails as before.

A table is its system's and suite's: per-test costs differ by system (symlinks, process and terminal tests), so a lane on another system that runs several shards records its own.
Refresh a table when a shard drifts or the plan warns, including a single long test whose title changed.
The web repeat plan warns about missing measurements before it chooses shards and lists up to three unselected entries in those files for comparison.
Match the full listed name to passing runs on the same system and check the repeat count before and after the refresh.
Refresh the table this way:

1. Download the logs of the lane's jobs (the Linux `web e2e` shards, the macOS `desktop e2e` shards) of about twenty recent successful runs (`gh api repos/<owner>/<repo>/actions/jobs/<job id>/logs`) into a directory outside the repository.
2. `bash scripts/verify-web.sh <web|desktop> e2e-list --reporter=list > list.txt`, then `python3 scripts/e2e-shard.py durations --list list.txt <logs>... > <web|desktop>/e2e/shard-durations.json`; it keeps only the listed tests, takes a passing retry as its test, records 0 for a test the logs only skipped, and names the listed tests no log has a passing or skipped line for (they keep the median).
   `durations` reads the `ok` mark of a Windows runner and the `✓` of the others, and the project a desktop run prints before each test.
3. Commit the table.
