# The terminal parser and the vendored PTY crate

- Code: `hide-vt/`, `vendor/portable-pty/`, `scripts/prepare-vt-inputs.py`, `.github/workflows/vt.yml`
- Index: [BUILD.md](../BUILD.md)

## The terminal parser and Zig

`hide-vt` is the terminal parser the pane holder (`hide-holder`) links: Herdr's binding to libghostty-vt, renamed ([hide-vt/PATCHES.md](../../hide-vt/PATCHES.md) lists its origin and every change).
libghostty-vt is Zig and C, 22 MB of source, and is never copied into this repository, so a build needs three inputs it downloads once: the Zig 0.16.0 compiler for the machine, the Herdr source archive whose `vendor/libghostty-vt` is the source dist with Herdr's patches applied, and the eight Zig packages that build reads.
`hide-vt/build-inputs.json` pins each one by digest; it is the only place the versions are written, and it pins the Herdr release the binding was taken from, because the parser moves only when someone moves it.

`scripts/prepare-vt-inputs.py` is the one preparation step, on every system and in every lane.
It downloads each input, refuses one whose sha256 differs from its pin, checks that every one of Herdr's patches applies in reverse to the extracted tree (so the tree is the dist plus exactly those patches), applies Hide's own patches from `hide-vt/patches/`, each pinned by sha256 ([hide-vt/PATCHES.md](../../hide-vt/PATCHES.md) gives each one's reason), has Zig fetch the packages, which Zig checks against its own content hash, and moves the finished folder into place in one rename.
The `translate_c` package is fetched over git (`git+https://codeberg.org/...#<commit>`), not as codeberg's generated archive: on 2026-11-09 codeberg's archive endpoint stopped answering while its git service kept working, which failed every CI build that prepared the inputs, and Zig's content hash of the git checkout is the same as the archive's.
A refusal names the input, the digest it found and the one pinned, and leaves nothing behind.
The folder is `<cache>/vt/<pin digest>-<system>`, where `<cache>` is `HIDE_BUILD_CACHE`, else `~/.cache/hide-build`, else `%LOCALAPPDATA%\hide-build` on Windows; on macOS it holds about 470 MB, 415 MB of it the Zig compiler.
It is a download cache like the Rust toolchain, shared by every checkout and never written by a build, and the three most recently prepared entries are kept.
`scripts/toolchain-env.sh` points `HIDE_BUILD_CACHE` at the machine's own home, for the same reason it does so for rustup: a verification runner under its own HOME would otherwise download and keep a private copy.

`hide-vt/build.rs` reads only that folder and downloads nothing.
It stops with the reason and the command to run when the folder is not prepared, when Zig is missing, and when `ZIG` names a Zig of another version.
It runs Zig with `--system <packages>`, which turns package fetching off, and `-fno-sys` for each of libghostty's system integrations, so every package comes from the prepared folder and a missing one is a failure naming it, never a download.
Zig compiles into the worktree: its caches are about 260 MB per target, kept in the build's `OUT_DIR` for that build only and removed after it, unless `HIDE_VT_ZIG_CACHE` names a folder to keep, which only CI does.
A cold build on an Apple M-series Mac took 46 s with a peak of 1.07 GB in the Zig compiler (2026-10-31); the vt lane measures each system in CI.

`scripts/verify-cargo.sh` prepares the inputs before every mode that can build hide-vt (`test`, `lint`, `release`, and a scoped mode naming `--workspace`, `-p hide-vt` or `-p hide-holder`), which does nothing when they are ready.
When the preparation fails, as it does without a network the first time, the command stops before cargo with the reason and the command to run where ziglang.org, github.com, codeberg.org and deps.files.ghostty.org are reachable.
`release` builds the pane holder, which every package carries and which links hide-vt, so packaging prepares the inputs, Zig included, as a test does; `cli` builds no hide-vt and needs no Zig; a Linux device kit carries the pane holder, so `device-helpers.mjs build` prepares them too.
The Mac mini's release jobs therefore prepare the inputs as its verify job `vt (macos)` does, in each job's own hide-vt input folder ([The Mac mini CI runner](ci-caches.md#the-mac-mini-ci-runner)), and a job that finds that folder empty downloads them first, about 415 MB with Zig, before it compiles.

In CI, `.github/actions/vt-cache` restores the prepared folder, keyed by the pin file, system and architecture, and Zig's caches, keyed by the pin file, `hide-vt/build.rs` (which fixes the target mapping and the `ReleaseFast` optimize mode), system and architecture.
Both live under the runner's temporary folder at fixed paths, because Zig's C-header cache keys include the compiler's installation path, and outside `target/`, which the workspace set's rust-cache entry holds.
The `vt` lane is each system's one saver, on main only; it has no Linux arm64 leg, so the remote mailbox lane's arm64 run on main saves that system.
Every other job that builds hide-vt restores, and a miss costs a download, never a failure.
A job that builds hide-vt without the action downloads the pinned packages on every run, so one package host being down fails every pull request: on 2026-11-18 codeberg.org stopped resolving and five jobs that did not restore failed at `translate-c` (#2631).
`scripts/tests/test_vt_cache.py` holds every job to that: it reads each job's `verify-cargo.sh` calls the way `selects_vt` there does, and the device helpers' build, and fails a job that builds hide-vt without the action, and it fixes each saver's `save` condition.

The `vt` lane (`.github/workflows/vt.yml`) builds hide-vt on Linux, macOS and Windows from empty Zig caches and again from kept ones, recording the caches' sizes, runs its tests and Clippy and the pane holder's ([TESTING.md](../TESTING.md#the-pane-holder)), builds it again with the network denied on Linux (`unshare --net`) and macOS (`sandbox-exec`) after showing the wrapper denies it, and runs `scripts/check-vt-build-refusals.sh`, which shows a missing Zig, another Zig version and a download of other bytes each stopping with its reason.
On 2026-11-01 (main's run 41283189059) a build from empty Zig caches took 157 s with a largest process of 813 MiB on Linux, 108 s and 1,072 MiB on Windows and 45 s and 778 MiB on the Mac mini, and a build from kept caches 1.6 to 2.3 s and at most 300 MiB; the caches were 259 to 500 MiB and the prepared inputs about 450 MiB.
The lane no longer times its builds: nothing judged those numbers, and the script that took them was removed.
`scripts/tests/test_prepare_vt_inputs.py` covers the preparation's refusals without a network.

The holder restart lane (`.github/workflows/holder-restart.yml`, [TESTING.md](../TESTING.md#the-holder-restart-lane)) builds `hide-holder` and hide-node's `holder_node` example and restores the vt caches without saving them.
The example is declared `test = false` in `hide-node/Cargo.toml`, so `cargo test` and the workspace tests never build it and only the lane and the measurements link it; Clippy, which `verify-cargo.sh lint` runs over every target, checks it without linking it: on the GitHub runners of 2026-10-31 the example took 17 to 44 s on top of the holder's own 6 to 109 s, which depend on how warm the rust-cache entry was.

## The vendored PTY crate

The pane holder opens its PTY with `portable-pty` 0.9.0 as Herdr v0.9.5 vendors it, with Herdr's four patches and Hide's own changes, in `vendor/portable-pty` ([PATCHES.md](../../vendor/portable-pty/PATCHES.md) lists its origin and every change).
The root manifest's `[patch.crates-io]` puts that copy in place of the published crate for the whole workspace; it is not a member, so the workspace's Clippy and tests do not cover it, and the holder's tests are what check it.
Its Windows side loads only the pinned ConPTY runtime beside the holder, which this repository does not carry: Microsoft's `Microsoft.Windows.Console.ConPTY` package from nuget.org, at the version, package sha256 and file sha256s `contracts/conpty.json` pins.
`scripts/fetch-conpty.py` downloads it, refuses a package or a file of any other digest, and makes the runtime folder (`conpty.dll`, `x64/OpenConsole.exe`, `arm64/OpenConsole.exe` and the file list `conpty-files.json`) in a cache keyed by the package digest, with `--out <folder>` copying it to a folder of its own; `CONPTY_FILES` in `vendor/portable-pty/src/win/psuedocon.rs` pins the same file digests, and `scripts/tests/test_fetch_conpty.py` fails when the two disagree.
A node finds the runtime in `holder-conpty` beside its own program (`hide_kit::holders::CONPTY_SOURCE`), apart from the `conpty/` folder Herdr's own Windows asset ships beside `herdr.exe`; the holder's tests on Windows read it from the folder `HIDE_HOLDER_CONPTY` names, and the vt lane fetches it with `scripts/fetch-conpty.py`.
A newer ConPTY moves `contracts/conpty.json` and `CONPTY_FILES` together.
A change there plans the same lanes as a change to `hide-holder` (`scripts/ci-plan.py`).
