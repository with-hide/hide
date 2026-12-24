# Build output, debug size and toolchain

- Code: `scripts/toolchain-env.sh`, `scripts/verify-cargo.sh`, `scripts/verify-web.sh`, `scripts/install-hakari.sh`, `.config/hakari.toml`, `workspace-hack/`
- Index: [BUILD.md](../BUILD.md)

## One rule: build output lives in the worktree

Cargo writes to `target/`, the web shell to `web/node_modules/` and `web/dist/`, and the desktop app to `desktop/node_modules/`, `desktop/dist/` and `desktop/out/`, all at their default locations inside the checkout and all ignored by Git.
Nothing a checkout builds is written anywhere else, so `git worktree remove` is the whole cleanup, and no cache can outlive the work that produced it.

Two facts make the default location the only correct one.

Cargo names a workspace member's artifacts by its path relative to the workspace root, so two checkouts sharing one target directory read each other's build as fresh and run the other checkout's test binary.
Cargo also holds an exclusive lock on the directory, so sharing serializes the parallel builds the worktree layout exists to allow.

The release binaries are `target/release/{hided,hide,hide-agent-hooks,hide-holder}` (`RELEASE_PROGRAMS` in `desktop/scripts/release-binaries.mjs`), and `desktop/scripts/package.mjs` reads every one of them from that fixed relative path.
Redirecting a release build with `CARGO_TARGET_DIR`, `--target-dir` or `--build-path` leaves the packager reading a path nothing wrote.
`scripts/verify-cargo.sh` therefore sets `CARGO_TARGET_DIR` to the worktree's own `target/` on every invocation, whatever the caller carried.

The cost of this layout is one full build cache per worktree, which is why a worktree is removed when its branch lands rather than kept around.
Remove a checkout Hide shows with `hide checkout remove <path>`, which closes its workspace and panes first; a raw `git worktree remove` leaves them open on a folder that is gone ([Removing a worktree](../delivery/pane-commands.md#removing-a-worktree-hide-checkout-remove)).

The root checkout stays on `main`; every branch is worked on in its own sibling worktree directory.
`scripts/hooks/root-worktree-main-only.sh` is a `PreToolUse` hook ([CI gates, Agent hooks](../contributing/ci-gates.md#agent-hooks)) that refuses a `git checkout`/`git switch` off `main` in the root worktree and answers with the `git worktree add` form to use instead.

A release `hided` carries `web/dist` inside the binary: `hided/build.rs` embeds every file under it when the profile is `release` and fails the build when `web/dist/index.html` is missing, so a release build is always `pnpm --dir web build` first, then `cargo build --release --locked -p hided --bins -p hide-agent-hooks --bin hide-agent-hooks -p hide-holder --bin hide-holder` (`scripts/verify-cargo.sh release`), which prepares hide-vt's Zig inputs first because the pane holder links it ([The terminal parser and Zig](terminal-parser.md#the-terminal-parser-and-zig)); every job that builds release binaries restores the vt lane's entries (`.github/actions/vt-cache`).
`desktop/scripts/package.mjs` performs that build before staging the release binaries into the app bundle, so a packaged app's SessionStart probe has a matching `hide-agent-hooks` executable even without a separate CLI on `PATH`.
A debug `hided` embeds nothing and reads `web/dist` from disk at run time (`HIDED_UI_DIR` overrides the lookup), so a rebuilt web shell shows up without a cargo rebuild.
The web measurement (`MEASURE_SCENARIO=keys HIDE_MEASURE_RUN_DIR=agents/runs/<slug>/measure/<attempt> bash scripts/web-shell-measure/run.sh`, `docs/PERFORMANCE_TESTING.md`) needs that release `hided`, with `hide-holder` beside it, at `target/release/` inside the worktree it measures; it is never redirected, for the same reason as the release binaries.
On 2026-09-09 one abandoned worktree held 5.3 GB, over half of the 10 GB across all eight.
An earlier design sent test builds to `/tmp/hide-verify-<uid>/<hash>/`, keyed by checkout path so a run judging the tree would not dirty it; the reason had lapsed once the harness scored only tracked files, and the caches it left behind reached 7.5 GB with no worktree owning them.
Hide's own merged-worktree cleanup had grown a step that forked `bash` to compute and delete that path, which this layout makes unnecessary.

`[profile.dev] incremental = false` in the workspace manifest is deliberate, not a leftover.
An agent worktree is built a few times and discarded, which never repays an incremental cache; what it does instead is grow one per worktree, and those had reached 1.5 GB.
Debug output is what makes a stale worktree expensive, because nothing strips it: a debug `hided` measures about 165 MB, with no debug info, against 24 MB for the release binary.
`sha2` is built at `opt-level = 3` in dev builds too: a development daemon installs its own debug `hided` and `hide` (about 140 MB each) on a device over SSH and takes each file's SHA-256 here first, and unoptimized that digest took longer than the remote mailbox lane waits for a ready device; the SSH itself is the system `ssh`, which no build compiles.
`miniz_oxide` and `crc32fast` are too, for the same install's gzip packing (with-hide/hide-private#582): unoptimized, packing one 276 MiB debug `hided` took 10.6 s, optimized 0.8 s.

## A debug build is kept small

A worktree's `target/` is paid once per worktree, so its size multiplies by the number of parallel worktrees; on 2026-10-08 five of them held 2 to 10 GB each, and the disk ran out under the builds of the others.
Three causes made most of a debug build, and each has a rule below.
`scripts/verify-cargo.sh hakari` in the rust lane and `scripts/tests/test_debug_build_size.py` in the policy lane fail a change that brings one back.

The measurement started each time from an empty `target/` in a clone of `main` at `6472cb38`, on an Apple silicon Mac with the toolchain `rust-toolchain.toml` pins.
It ran the commands one worktree's work runs, in order: `cargo test --locked --workspace --no-run`, `cargo build --locked -p hided --bins -p hide-agent-hooks --bin hide-agent-hooks` (`verify-cargo.sh cli`), `cargo test --locked -p hide-core --no-run`, `cargo test --locked -p hide-platform -p hide-herdr-client --no-run` and `cargo clippy --locked --workspace --all-targets`, and read `du -sm target` after each.
Each row adds its change to the row above it.

| Build | After the workspace tests | After all five | Compile time, all five |
| --- | --- | --- | --- |
| Before | 4,968 MB | 8,086 MB | 173 s |
| One feature set per dependency | 4,946 MB | 7,023 MB | 148 s |
| No debug info | 3,095 MB | 4,192 MB | 136 s |
| No member feature only tests turn on | 3,095 MB | 3,419 MB | 93 s |
| One test binary per crate | 2,400 MB | 2,710 MB | 83 s |

Before, the four commands after the first added 3.1 GB, nearly all of it crates built again for a different selection of members; now they add 310 MB, which is Clippy's own metadata for every crate and the small subtree of the two crates the OS contract lanes build alone.
The workspace lists the same 3,326 tests (17 ignored) before and after.

### Debug builds carry no debug info

`[profile.dev] debug = false` covers the workspace's crates and every dependency.
Debug info was most of what a debug build wrote: 214 of the 331 MB of object code in the 20 largest dependency libraries was DWARF, hide-core's library was half DWARF even at `line-tables-only`, and on macOS any debug info keeps every object file a binary linked beside it in `target/debug/deps`, because the debugger reads the DWARF from there (2.2 GB of the build above).
A panic still prints its file, line and column, which are compiled into the binary as data rather than read from debug info; a backtrace names its functions without lines.
For a debugger or a backtrace with lines, turn debug info on for one build, `CARGO_PROFILE_DEV_DEBUG=line-tables-only cargo test -p <crate>` (`true` for variables too); every crate builds again under another hash beside the default build, so that worktree pays for both until it is removed.
The change invalidates CI's cached dependency builds once; the first run on `main` after it rebuilds and saves them.

### One feature set per dependency

Cargo resolves a dependency's features from the members a command selects, so `-p hide-core`, `--workspace` and `--bins` each built tokio, hyper and serde_json with a different set, under a different hash, and every crate above them again beside the first copy.
`workspace-hack` is a member with no code whose manifest turns on, for each third-party crate, the union of the features any member asks of it; every other member depends on it, so every command resolves one set.
[cargo-hakari](https://docs.rs/cargo-hakari) writes it from `.config/hakari.toml` for the systems the workspace is built and packaged for.
Cargo's own `resolver.feature-unification = "workspace"` does the same without a crate, but it is unstable in the pinned toolchain ([rust-lang/cargo#14774](https://github.com/rust-lang/cargo/issues/14774)); once it is stable it replaces `workspace-hack`.

After adding or changing a dependency or its features, run `cargo hakari generate` and `cargo hakari manage-deps --yes` and commit what they write; `bash scripts/install-hakari.sh` installs the pinned release.
It writes each version as a semver range rather than the members' exact pins, since `Cargo.lock` decides the version either way, so a patch or minor bump such as Dependabot's weekly group leaves it unchanged; a major bump or a changed feature set needs the two commands.
The rust lane runs `scripts/verify-cargo.sh hakari`, which fails when either command would change a file.
`hide-platform` stays off the shared set (`final-excludes`): the OS contract lanes build and test exactly that crate, which would otherwise compile tokio, hyper and schemars for nothing.
`hide-vt`, `hide-holder` and `hide-holder-protocol` stay off it too: a pane's holder runs for as long as its pane, so the program carries only the few dependencies it names.
`hide-peer-protocol` stays off it as well: `contracts/peer-link.json` is written from that crate alone, with its four dependencies.
Their own dependencies still count toward the set, and a command that selects them alone builds their small subtree once more.

The iroh transport, `hide-peer-iroh`, is on the shared set although only it links iroh.
What iroh turns on in crates the rest of the workspace already builds (tokio, syn, tower, hyper-util, once_cell) would otherwise make a `--workspace` command and a `-p` one resolve different features, and each would build nearly every crate again: `cargo tree` showed syn, tokio, tower, tracing, once_cell and hyper-util differing between the two before the crate joined the set.
A crate only the transport reaches is another matter: listed in `workspace-hack` it would become every member's build, so `scripts/check-iroh-stays-behind-the-seam.py` fails when one is, and it then goes under `[final-excludes] third-party` in `.config/hakari.toml`.

hakari cannot unify a member's own features, so no member has a feature only a test build turns on.
`hide-host`'s `call-log` and `hide-node`'s `test-support` were enabled by other members' dev-dependencies, which built those crates and every crate above them twice, once for a test build and once for a `--bins` build.
The git call log is now a recorder the core's tests turn on at run time (`hide_host::worktrees::record_git_calls`), which records nothing in a running daemon, and `RemoteHost::detached` is always compiled.
`test_debug_build_size.py` refuses a dev-dependency that sets a member's features.

### Licenses and advisories

`deny.toml` is what [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) holds the lockfile to: every crate's license is one of the permissive ones listed there, and none has an advisory in the RustSec database.
`bash scripts/verify-cargo.sh deny` runs both checks (`deny licenses` or `deny advisories` for one), over every platform and feature, so a crate only the Windows or Linux package links is read too; `bash scripts/install-cargo-deny.sh` installs the pinned release.
The Rust lane runs it for a pull request that changes `Cargo.lock`, `deny.toml` or the installer, and nightly.
Main's push run does not: the advisory database changes with no commit of ours, and a new advisory against a crate main already has is the nightly's to report, not a reason to stop merges.
A new license is added to `deny.toml` in the pull request that brings its crate.
The npm packages that ship are held to the same rule by `python3 scripts/audit-shipped-packages.py`, a step of the web and desktop checks planned with it (`pnpm-lock.yaml`, `pnpm-workspace.yaml` or the script changed, and nightly): no high or critical advisory in what a workspace member's `dependencies` reach, or in Electron.
A build tool belongs in `devDependencies`, which it does not judge.
An advisory is fixed by moving the crate or the package; when the fix is behind a pin and the fault reaches no code Hide calls, it is listed under `ignore`, or for an npm package under `auditConfig.ignoreGhsas` in `pnpm-workspace.yaml`, with that reason and what removes the entry.

### One integration test binary per crate

Cargo builds every `tests/*.rs` file as a binary of its own, and each one links the crate and all its dependencies: there were 56, and each of hided's thirteen took up to 177 MB.
A crate's integration tests are modules of one binary, `tests/it/main.rs`, which declares each module and the fixtures they share (`hided/tests/it/support/`), so a new test file is a new `mod` line there.
A module's tests are selected by name: `bash scripts/verify-cargo.sh test-scoped -p hided --test it handshake::` locally, and `-E 'binary_id(hided::it) & test(/^handshake::/)'` under nextest.
A test that runs its own binary again to play a role names that test with its module, as in `--exact process::child_role`.
`cargo test` runs a binary's tests as threads of one process, so the modules now share process-wide state they did not share before: every hide-ai test that sets a `FAKE_*` variable, or starts a fake that reads one, holds `FAKE_ENV` from `hide-ai/tests/it/main.rs`.
nextest still runs each test in a process of its own.
`test_debug_build_size.py` refuses a `tests/*.rs` file.

## The release profile

`[profile.release]` links with thin LTO in sixteen codegen units, where it used one.
The release jobs build from a clean target, so the build is most of their time, and sixteen units let rustc optimize one crate on several cores.
Turning LTO off with one unit was also measured and was slower on macOS (19.2 min), so thin LTO stays.

`hide` and `hided` are two programs of one package, and each runs its own thin LTO over everything it links, so `hide` must not reach the daemon.
It did until 2026-12-21, through `hide serve` running the daemon in its own process: `hide` was as large as `hided` and its link was the last 15 minutes of a Windows release build.
`hide serve` and `hide dev` now run the `hided` beside them.
One cold release build each on a Windows x64 laptop with four jobs went from 65.8 to 46.9 minutes, and the `hide` program's own compile from 40.6 to 4.1.

Three clean builds of `hided`, `hide` and `hide-agent-hooks` per profile on hosted runners, from the same source, gave these medians:

| System | One unit | Sixteen units | Three binaries |
| --- | --- | --- | --- |
| macOS arm64 | 22.7 min | 16.0 min (-29%) | +20.9 MB (+17%) |
| Windows x64 | 22.1 min | 17.0 min (-23%) | +10.7 MB (+6%) |
| Linux x64 | 15.1 min | 12.8 min (-15%) | +20.3 MB (+14%) |

The two builds of `hided` were also compared at run time on one macOS arm64 hosted runner, four alternating trials each of the `keys` scenario in `docs/PERFORMANCE_TESTING.md`.
Key echo and CPU did not move beyond the spread between trials, idle or with five panes printing.
Startup to a healthy `/health` took 168 ms against 134 ms, the median of four trials each, about 35 ms more.
`hided` holds about 4.7 MiB more resident memory (62 MiB against 57 MiB) in every trial, probably the larger binary's code.

## A pull request's release build

A pull request's package lane builds its release binaries at opt-level 1 without LTO, in 256 codegen units (`.github/actions/quick-release-build`).
That lane checks that the app packages, installs, starts and updates; none of that depends on how well the binaries are optimized, and the optimization was most of the lane's time.
Each of the three binaries runs thin LTO over the whole program at its link, so after the last hide crate started compiling, a Windows release build still took about 12 more minutes (2026-10-30, pull request #1913).
Measured on 2026-10-30 (pull request #1916) against the same lane's recent pull-request runs: `compile (windows)` went from 17-24 minutes to 7.6, `compile (macos)` from 15-21 to 8.8, and `package (linux)` from 16-22 to 12.1.
The Windows cargo build alone went from 14.7 minutes in #1913 to 6.2, both compiling every dependency from source.

That measurement did not last, because the dependencies were compiled from source every time.
The nightly, a candidate and a release build with the release profile itself, and runs on main are the only savers of the `release` dependency set, so that set holds the release profile's dependencies, and cargo rebuilds a dependency whose profile differs.
A pull request that restored it rebuilt every dependency at its own settings: by 2026-11-27 `compile (windows)` took 20.1 minutes (the median of successful pull-request runs), with 487 crates compiled after a full-match restore and the dependencies alone taking the first 4.1 minutes, and the package lane ended last in 17% of pull-request runs.
So a pull request restores the `quick` set instead, which `package-cache.yml` builds on main with the compile jobs' own steps at these settings ([CI's Rust caches](ci-caches.md#cis-rust-caches)), and compiles only the hide crates.
Measured on 2026-11-28 in two runs of pull request #3112, each from a full-match restore of that set: `compile (windows)` compiled only this repository's own crates, where it had compiled 487, and took 12.6 and 16.0 minutes (its build step 10.7 and 13.9), against the 20.1-minute median; `package (linux)` and `compile (macos)` also compiled only this repository's crates.

The settings are cargo's own profile variables, set in the job's environment, so the binaries still land in `target/release`, the path `desktop/scripts/package.mjs` reads, and keep the release profile's name, strip and debug-assertion settings.
The cost is that a pull request's package never holds what ships.
`scripts/tests/test_quick_release_build.py` fails when another caller of `package.yml` turns the setting on, when a job that builds release binaries ignores it or reads another set, or when `package-cache.yml`'s steps or systems leave the compile jobs'.

## The toolchain is never copied

`scripts/toolchain-env.sh` is sourced by every script that calls cargo, and it resolves `CARGO_HOME` and `RUSTUP_HOME` from the cargo shim's own location so an isolated HOME reuses the machine's installed toolchain.

Without it a verification runner pays for a whole toolchain and keeps it.
rustup reads `RUSTUP_HOME` with a default of `$HOME/.rustup`, and a runner HOME makes that an empty directory; rustup does not fail there, it downloads and installs into it and reports the fact as a warning while exiting 0.
That exit 0 is why two earlier workarounds never ran: each had diagnosed the missing toolchain correctly, and each guarded its recovery behind a cargo invocation failing.
The cost was 1.3 GB of `.rustup` plus 128 MB of `.cargo` per run, 9.1 GB across eleven run directories, duplicating a toolchain already on the machine.

## One toolchain version

`rust-toolchain.toml` at the repository root names the exact Rust version, with rustfmt and Clippy, and every build uses it: each CI job on Linux, macOS and Windows, and every workstation checkout.
rustup reads the file on the first `rustc` or `cargo` call and installs that version if it is missing, so no workflow has a toolchain step and no runner image's own Rust builds anything.
Before the file existed, CI used whatever stable the runner image carried; on 2026-10-06 the ubuntu image moved to a new stable that deprecated one method and added a Clippy finding, and code already on `main` failed `-D warnings` in every pull request that touched Rust, and in `main` itself, with no change in this repository.

The version is written only in that file; `scripts/tests/test_rust_toolchain_pin.py` fails when a workflow, script or document restates it, or when a script reaches a toolchain by its directory rather than through rustup, which would build with another version.
`scripts/verify-cargo.sh` prints `rustc --version` and `cargo --version` on stderr before it runs cargo, so each CI job's log names the toolchain that built; the list of installed toolchains `rust-cache` prints does not say which one ran.
A verification run under its own HOME still sources `scripts/toolchain-env.sh`, so rustup looks for the pinned version in the machine's `~/.rustup`: when it is installed there, nothing is downloaded; when it is not, rustup installs it there once, never under the runner HOME.

Moving to a new version is a pull request that changes the file together with whatever the new compiler and Clippy ask of the code, proven by that pull request's CI; a finding is fixed, not silenced with `allow`.
Dependabot proposes that pull request (`.github/dependabot.yml`), checking every Monday for a newer stable release; whoever takes it up pushes the fixes to it.
