# Verify entrypoints and build inputs

- Code: `scripts/verify-remote.py`, `scripts/verify-cargo.sh`, `scripts/verify-web.sh`, `scripts/merge-hide-cli-contract.py`, `contracts/hide-cli.json`, `hided/build.rs`
- Index: [BUILD.md](../BUILD.md)

## Two entrypoints

`scripts/verify-cargo.sh` and `scripts/verify-web.sh` are the only way a check script or the PRD harness builds this repository.
The Cargo entrypoint uses the portable `C` locale for its subprocesses, so an unavailable caller locale cannot crash system helpers before a test starts.
`scripts/tests/test_verification_builds.py` exercises this boundary with the real system Perl under a caller's `LANG=C.UTF-8`.
The harness runs a verify command with no shell, so an `ENV=value cargo ...` binding fails with ENOENT at verify time, when a sealed run can no longer be amended; a script is the only place that environment decision can live.
A check script calls these scripts rather than cargo or pnpm directly, so the target directory and toolchain decisions are made once.

| Binding | Command | Output and proof |
| --- | --- | --- |
| test | `bash scripts/verify-cargo.sh test` | `target/debug`; locked workspace tests |
| lint | `bash scripts/verify-cargo.sh lint` | `cargo fmt --check` then `cargo clippy -D warnings` over every target |
| hakari | `bash scripts/verify-cargo.sh hakari` | nothing written; fails when `workspace-hack` is out of date ([One feature set per dependency](build-output.md#one-feature-set-per-dependency)) |
| update | `bash scripts/verify-cargo.sh update -p <crate> --precise <version>` | updates one dependency in `Cargo.lock` without building; verification continues to use the lockfile |
| release | `bash scripts/verify-cargo.sh release` | `target/release/{hided,hide,hide-agent-hooks,hide-holder}`, the binaries the desktop packager ships |
| cli | `bash scripts/verify-cargo.sh cli` | `target/debug/{hide,hided,hide-agent-hooks}` for isolated CLI, daemon, SessionStart and install kit checks |
| web | `bash scripts/verify-web.sh` | `pnpm install --frozen-lockfile`, then typecheck, lint, test and build for both `web` and `desktop`: `web/dist` and `desktop/dist` |

The Cargo `test` mode forwards trailing test arguments, so an explicitly configured live probe can run as `verify-cargo.sh test <test-name> -- --ignored` without bypassing worktree isolation or toolchain ownership.
The no-argument `test` mode remains the full locked workspace gate.
Focused delivery and session-activity filters and their nonzero-test prerequisite are listed in [delivery.md: Verification](../delivery.md#verification).
Each compiler or test process's failure reaches the caller.

## Yielding to the person at the computer

Outside CI (`CI` unset or empty) both entrypoints run themselves, and everything they start, under `nice -n 10`, so a build or a test run gives the processor to what a person is doing first.
Git Bash ships `nice` and Windows then runs the build one priority class down (Below Normal); a system without `nice` runs it at normal priority.
The `web` and `desktop` vitest configurations also use a quarter of the processors as unit test workers, so a direct `vitest` call is bounded too, and a caller's `--maxWorkers` wins.
CI runs both as before.
This is the repository's tooling only: Hide lowers no pane's priority.

CI uses scoped Cargo modes `test-scoped`, `check`, `build` and `clippy` with trailing Cargo arguments, for example `bash scripts/verify-cargo.sh test-scoped -p hide-platform -p hide-holder`.
Each adds `--locked`, reuses the installed toolchain, clears inherited Herdr and legacy coordination overrides, and fixes output to this worktree's `target/`.
Scoped modes accept at most 128 arguments and refuse `--target-dir`, `--manifest-path` and `--config`; an unknown mode exits 2.
The sealed `test`, `lint`, `release` and `cli` invocations keep their existing behavior.
`verify-web.sh install [--ignore-scripts]` locks dependency installation; `verify-web.sh <web|desktop> <typecheck|lint|test|build>` runs one package step.
`web build` includes its typecheck before Vite bundles, so the no-argument gate and CI's web checks run it once before lint and unit tests, with no separate web typecheck over the same inputs.
The web typecheck gives `tsc` a 4 GiB heap in `web/package.json`'s `typecheck` script, the same on every system: it needed about 2.3 GB of heap on 2026-12-05 (`--extendedDiagnostics` 2.24 GB at main `2a13fb3a50`, 2.30 GB at `7f3067ad04`, growing with the shell rather than in one change; it fails under a 2048 MB limit and passes under 2304 MB), past the heap Node sizes for itself on the 7 GB macOS package runner, where `package / compile (macos)` ran out of it.
Desktop build uses esbuild without typechecking, so its separate typecheck remains required.
Standalone package `build` and `e2e` commands keep their preparation: web build typechecks, web package e2e builds the shell, and desktop e2e builds the host.
The desktop packager also runs the web build with its typecheck by default, for local builds and standalone CI calls alike.
The web package's `bundle` script prepares the relay WASM and owns the Vite command; both `build` after its typecheck and the packager's CI-only path call it.
`typecheck`, `test`, `dev` and `build:phone` also prepare their WASM prerequisite through `prepare:relay`; a call finds the package built from the same sources and starts no Cargo, and a preparation failure stops the caller.
`package.yml` accepts `web-typechecked: true` only from a caller that requires the same source's verify web build before accepting or publishing its packages.
It passes that source as `HIDE_WEB_TYPECHECKED_SHA`; `package.mjs` requires GitHub Actions, an exact checkout commit match and unchanged web inputs and lockfile with no untracked web source, then runs Vite without repeating `tsc`.
The `GITHUB_ACTIONS=true` check guards against mistakes, not a security boundary; a caller that sets the environment still owns the verify dependency contract.
The same source pins `pnpm-lock.yaml`, and both verify and packaging install it frozen with Node 22 and pnpm 10.
The PR/main caller opts in only when its plan requires the `checks` lane, and the existing aggregate refuses a failed, cancelled or skipped planned check.
`release-candidate.yml` also opts in and may build in parallel with verify; its receipt names that exact source's verify run, whose success the final publication requires.
For macOS, the override reaches only `compile`, where the web shell is built; `assemble` uses the compiled binaries without another web build.
Until that gate passes, a built package is unverified; the opt-in is a dependency contract, not independent proof of success.
Other callers leave the input false, and setting the source override outside GitHub Actions or for another commit fails packaging.
`web e2e` through this wrapper builds the phone bundle and native relay fixture, then runs Playwright against the web output already built; `desktop e2e` always rebuilds the desktop host before Playwright, including a direct local invocation.
Both forward the test arguments and their exit status, so a missing test filter fails the caller.
`<web|desktop> e2e-list [args...]` only discovers tests (`playwright test --list`); it needs no app build and cannot execute tests.
Both web and desktop CI jobs use discovery for the complete and filtered shard lists, then execute: preparation happens once per execution, never while listing tests.
`web e2e-run [args...]` runs Playwright alone, on a phone bundle, relay fixture and web output already in place; only a CI shard that downloaded them from its own run's build jobs calls it, and it checks nothing about their age.
There is no freshness marker and no reuse of a previous job's desktop output.
`playwright-install` installs Chromium for web or desktop; `desktop package` packages this runner's app.
`desktop package compile` builds only the web shell and the release binaries and records them in `desktop/out/release-binaries.json` (commit, version, build order and each binary's SHA-256); `desktop package assemble` builds the host and packages exactly those binaries, refusing a record of another commit, version or order and any binary that is missing, linked or changed.
`package.yml`'s macOS lane runs the two halves as two jobs of one run at one identity (see [Device helper release bundles](desktop-app.md#device-helper-release-bundles)), the one place a release binary crosses a job; nothing reuses a release binary from another run or source.
An invalid package/action pair or more than 128 trailing arguments exits 2; the no-argument gate retains both packages' typecheck, lint, unit tests and build coverage.
`test_ci_verification_entrypoints.py` checks this external command boundary without building or installing; it complements the real build tests below.

In `web-e2e.yml`, a lane with several shards builds the web shell once in a job parallel to its daemon build job, on Linux whatever the lane's runner is, as `desktop-e2e.yml` does.
The shell build job and each shard check out the same workflow commit and use Node 22, pnpm 10 and the frozen workspace lockfile, with the same web build command and environment.
The build uploads `web/dist`, the phone bundle `web/phone-dist` and the relay WebAssembly `hide-relay-protocol/pkg` as `web-dist-<lane>` with one-day retention and an error on missing output; each shard downloads that named artifact from its own workflow run over its checkout before Playwright, and a lane whose call names another lane in `built-by` downloads that lane's.
The lane suffix separates simultaneous reusable calls, as it does for `hided-debug-<lane>`; there is no cross-run lookup or cache of built shell output.
The HTML, CSS and JavaScript need no executable bits; the daemon binaries still restore theirs after download on Unix.
The shards wait for both builds; a failed or cancelled build stops them and a missing artifact fails the download step, without rebuilding or accepting stale output.
A single-shard lane, such as a hand run with `shards=1`, skips both shared build jobs and retains its in-place daemon and web builds.
Every shard still installs dependencies for Playwright and test discovery; test selection and reporting remain shard-owned.

The build regression tests in `test_verification_builds.py` use a tiny real Cargo workspace, not compiler mocks.
They check that a caller's `CARGO_TARGET_DIR` cannot move the release binaries, that output stays in the checkout, warm build reuse, a core value change, a changed failing test, and compiler and prerequisite failure propagation.
They require macOS with Cargo.


The Windows/Linux package smoke uses an isolated HOME and state folder to check the command from a fresh shell, both configured agent hooks and the completed retirement row.
It then uses a second complete package fixture with an executable overlay that changes the daemon hash, proving replacement, refreshed command and hook paths, same-build reuse and standalone refusal.
All test daemons and temporary files are cleaned up on failure as well as success.

## An attached check on a shared macOS builder

Where the operator keeps a shared macOS builder, such as the Mac mini, run Rust builds and tests there, not on the Mac they work at, even when `cargo` is installed on it.
Prepare a private clean Git checkout of the commit on the builder and check free space first.
Use the absolute remote checkout path and the same absolute lock path as every other build on that machine.
Keep the SSH command attached and let your runtime notify you when it exits, including when it fails.

```sh
python3 scripts/verify-remote.py --host "$builder" --checkout "$checkout" --lock "$lock" --commit "$(git rev-parse HEAD)" fmt-check
```

The helper reports the disk and refuses a dirty checkout or wrong commit before entering the queue.
Every lane runs under the same shared lock.
A format-only check waits up to 15 seconds for it. Builds and tests wait up to an hour.
Set `--wait-seconds 0` before the lane to try once, or choose up to 3600 seconds to wait longer.
This bounds queueing only. It never stops a running check.
A busy lock (exit 75) means the check did not run. Keep independent work moving and run the outstanding check before claiming a pass.
The wait and run lines include the same job ID (UTC start and lock process ID), the commit and the relevant process ID.
Save the output in the local run evidence when a later handoff needs it.
It checks the commit and clean tree under the lock before and after the command.
Keep the checkout exclusive throughout.
After the process ends, delete only that checkout's own `target/`; every other folder there belongs to another session.
The host needs noninteractive SSH, macOS `lockf` and the pinned toolchain.
SSH probes a silent connection every 15 seconds and allows three missed replies.
On disconnect the helper checks the host's boot session once.
A different session means the builder restarted.
An unchanged or unreadable session leaves the result unknown, even if the source looks unchanged.
Check the remote process and lock holder against the job's start time and checkout before starting anything again.
A process ID alone can be reused.
The helper never retries a job or treats a missing result as success.

## Merging contracts/hide-cli.json

`contracts/hide-cli.json` is one generated 10,000-line file, so two branches that each add or change a command used to conflict on it when main was merged in, and the only fix was to build `hide` and regenerate the file.
`scripts/merge-hide-cli-contract.py` is a git merge driver that merges the three versions as data instead, and `.gitattributes` names it for the file.

Register it once in each clone, from any worktree of it:

```
python3 scripts/merge-hide-cli-contract.py --register
```

That writes `merge.hide-cli-contract.driver` into the clone's own git config, which every worktree of the clone reads; running it again changes nothing.
A clone that never ran it merges the file as plain text, as before, because git ignores a driver nobody configured.
`.gitattributes` is read from the checked-out tree, so the first merge of main into a branch that does not have the attribute line yet still merges as text.

What the driver does:

- Objects merge key by key, and `commands` merges entry by entry on each `command` name, so a command one side added, removed or changed, and a field of a command one side changed, are taken.
- The order of the commands is merged by `git merge-file` over their names, so two branches that add a command at the same place in the list still conflict: only the Rust source says which comes first.
  An order that would list one command twice (two branches moved it to different places) is a conflict too.
- `digest` is computed again exactly as `digest_of` in `hided/src/cli_contract.rs` does: the sha256 of the body without it, keys sorted, written compactly.
  A float whose text serde_json and Python write differently (any with an exponent) is refused, since the digest could not be promised: the file is left as a text merge to regenerate.
- The file is written in the committed format (`python3 -m json.tool`, four spaces, non-ASCII escaped, one final newline).
- When both sides changed the same entry differently, or one changed what the other removed, the driver picks neither: it leaves git's ordinary text merge of the three files with its conflict markers and exits non-zero.
  Merge it by hand, or take either side and regenerate with `target/debug/hide contract --json | python3 -m json.tool > contracts/hide-cli.json`.

The driver never builds `hide`.
It merges what the three files say, so a merge whose Rust changes alter the contract in a way neither file shows (a command another branch added that the merged code now hides, a refusal the merged code now returns) comes out clean and wrong.
`the_committed_contract_is_the_exported_one` in `hided/src/cli_contract.rs` is the check for that: it fails in CI until the file is regenerated.
Of the 54 merges of main that conflicted on the file between 11-10 and 11-28, 39 finish with exactly the file the author committed.
One differs only by a digest the author committed wrong, and 4 changed one entry on both sides and stay conflicts.
Of the other 10, 8 committed a file that lacks what the Rust source at the same commit exports (a `hidden` flag, a command, refusals), so the driver's file is the nearer to the source, and 2 were changed by the merged code beyond both files (a `hidden` flag, a refusal), which only a build shows.
`scripts/tests/test_merge_hide_cli_contract.py` replays them by commit id and runs a real `git merge` of two branches in a temporary repository, registered and not; the replay skips in a shallow clone.

## Product analytics build input

`HIDE_POSTHOG_PROJECT_TOKEN` is an optional public ingestion token embedded into hided at build time, validated by `hided/build.rs` and listed in `hided/src/env.rs` and `hided/.env.example`.
It must start with `phc_`, contain only ASCII letters, digits or underscores, and have 20 to 128 bytes; invalid values fail the build without printing the value.
An absent or empty value produces a build with no external analytics transport.
A test build, whose version starts with `0.0.0-` (`0.0.0-ci.<run>` from `pr.yml`, `0.0.0-nightly.<run>` from `nightly.yml`), starts no transport either, although `package.yml` gives it the token; a release and a release candidate are built under their tag's version and do.
The disable-only `~/.hide/product-analytics-disabled` marker suppresses transport even in a configured build; shared browser/desktop fixtures and package smoke homes write it on every system, without granting the privileged device fixture's service-control rights.
`package.yml` supplies the repository Actions variable of the same name on every packaging system; a personal PostHog API key must never be used.
Local builders export the variable before the build; the example file is not auto-loaded, and the running binary does not read a runtime override.
See [product usage statistics](../ARCHITECTURE.md#product-usage-statistics) for the events and privacy boundary.
