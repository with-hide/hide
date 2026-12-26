# Testing

This guide covers test design and review.
Start with [Choosing what to keep](testing/strategy.md#choosing-what-to-keep) when adding a test or deciding whether to fix, combine, move or delete one.
For a [flaky test](testing/flaky.md#flaky-tests), preserve the first failure and identify which assertion failed.
When reviewing a change, use the [test checklist](testing/strategy.md#reviewing-a-pull-request-that-adds-or-changes-a-test) to confirm what still catches the bug and which tests actually ran.
Running a check is not here: [VERIFICATION.md](VERIFICATION.md) owns which check proves a claim, the traps before an e2e run, native QA and device checks, and [CONTRIBUTING.md](../CONTRIBUTING.md#ci-gates) lists the gates.
Runtime isolation and its variables live in [PERFORMANCE_TESTING.md](PERFORMANCE_TESTING.md#3-isolate-runtime-state-before-making-fixtures).
Where a test file goes inside a crate or package is in that directory's `AGENTS.md`.

This guide is kept as pieces under [docs/testing/](testing/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/TESTING.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [Choosing a test, waiting and ordering, reviewing a test](testing/strategy.md) | `contracts/`, `hide-core/src/runtime/tests/`, `hided/tests/it/`, `hide-platform/tests/it/`, `web/e2e/wait.ts`, `web/src/mobile/testPage.ts`, `web/e2e/unit-runner.ts`, `scripts/check-timed-waits.py`, `scripts/timed-waits-baseline.json` |
| [Fixtures for tests](testing/fixtures.md) | `web/e2e/platform-fixture.ts`, `web/e2e/engine-fixture.ts`, `web/e2e/hided-fixture.ts`, `web/e2e/global-setup.ts`, `web/e2e/shims/`, `desktop/e2e/fixture.ts`, `desktop/e2e/native-teardown.ts` |
| [Playwright e2e tests](testing/playwright-e2e.md) | `web/e2e/`, `web/playwright.config.ts`, `web/e2e/daemon-actions.ts`, `web/e2e/hided-control.mjs`, `desktop/e2e/`, `desktop/playwright.config.ts` |
| [Rust tests](testing/rust-tests.md) | `.config/nextest.toml`, `hide-core/src/test_tables.rs`, `hide-core/src/delivery/worker/random_order_tests.rs`, `hide-platform/tests/it/`, `hide-session/tests/it/`, `hide-ai/src/router.rs`, `scripts/release-gate.sh`, `scripts/release_state/`, `scripts/check-agent-screen-rules.py` |
| [Mobile relay protocol gate](testing/relay-protocol.md) | `hide-relay-protocol/`, `hide-relay/`, `scripts/check-relay-protocol.sh` |
| [Pull request lanes and the checks behind them](testing/lanes.md) | `scripts/ci-plan.py`, `scripts/tests/test_ci_plan.py`, `.github/workflows/`, `hide-host/src/gh.rs`, `hide-host/src/glab.rs`, `hide-ai/tests/it/omp_sdk.rs`, `site/` |
| [Runners by system and the shards of each lane](testing/runners-and-shards.md) | `scripts/ci-plan.py`, `.github/workflows/rust.yml`, `scripts/prepare-ignored-tests.sh`, `scripts/tests/test_e2e_shard.py`, `desktop/playwright.config.ts`, `web/e2e/unit-sequencer.ts`, `hided/tests/it/wsl_device.rs`, `hide-vt/build.rs` |
| [The pane holder and holder restart lanes](testing/holder-lanes.md) | `hide-holder/tests/it/`, `hide-holder/tests/xterm/`, `.github/workflows/holder-restart.yml`, `scripts/holder-restart-check.py`, `scripts/fetch-conpty.py`, `scripts/install-agent-clis.py` |
| [Flaky tests, the repeat lane and nightly failures](testing/flaky.md) | `scripts/ci-flaky-report.py`, `scripts/ci-repeat.py`, `web/scripts/e2e-test-lines.mjs`, `scripts/check-stress-report.py`, `.github/workflows/repeat-comparison.yml`, `scripts/agent-canary-record.py`, `.config/nextest.toml`, `web/playwright.config.ts`, `web/e2e/windows-sockets-reporter.ts`, `web/e2e/unit-failure-reporter.ts` |

## Choose what to test and where

Moved to [Choosing a test, waiting and ordering, reviewing a test](testing/strategy.md#choose-what-to-test-and-where).

## Wait for state, not time

Moved to [Choosing a test, waiting and ordering, reviewing a test](testing/strategy.md#wait-for-state-not-time).

## The test decides the order

Moved to [Choosing a test, waiting and ordering, reviewing a test](testing/strategy.md#the-test-decides-the-order).

## Writing a fixture

Moved to [Fixtures for tests](testing/fixtures.md#writing-a-fixture).

### Operating-system differences belong to one fixture helper

Moved to [Fixtures for tests](testing/fixtures.md#operating-system-differences-belong-to-one-fixture-helper).

### Cleanup never hides the first failure

Moved to [Fixtures for tests](testing/fixtures.md#cleanup-never-hides-the-first-failure).

## Writing a Playwright e2e test

Moved to [Playwright e2e tests](testing/playwright-e2e.md#writing-a-playwright-e2e-test).

## Writing a Rust test

Moved to [Rust tests](testing/rust-tests.md#writing-a-rust-test).

### Upgrading a released state folder

Moved to [Rust tests](testing/rust-tests.md#upgrading-a-released-state-folder).

### The release A gate

Moved to [Rust tests](testing/rust-tests.md#the-release-a-gate).

### Agent screen rules

Moved to [Rust tests](testing/rust-tests.md#agent-screen-rules).

## Which lanes a pull request runs

Moved to [Pull request lanes and the checks behind them](testing/lanes.md#which-lanes-a-pull-request-runs).

### Where the macOS runners went

Moved to [Runners by system and the shards of each lane](testing/runners-and-shards.md#where-the-macos-runners-went).

### Where the Windows runners went

Moved to [Runners by system and the shards of each lane](testing/runners-and-shards.md#where-the-windows-runners-went).

### WSL device lane

Moved to [Runners by system and the shards of each lane](testing/runners-and-shards.md#wsl-device-lane).

### The pane holder

Moved to [The pane holder and holder restart lanes](testing/holder-lanes.md#the-pane-holder).

### The holder restart lane

Moved to [The pane holder and holder restart lanes](testing/holder-lanes.md#the-holder-restart-lane).

### OMP SDK boundary

Moved to [Pull request lanes and the checks behind them](testing/lanes.md#omp-sdk-boundary).

### The oldest gh Hide supports

Moved to [Pull request lanes and the checks behind them](testing/lanes.md#the-oldest-gh-hide-supports).

### The oldest glab Hide supports

Moved to [Pull request lanes and the checks behind them](testing/lanes.md#the-oldest-glab-hide-supports).

### The user docs

Moved to [Pull request lanes and the checks behind them](testing/lanes.md#the-user-docs).

### How many jobs a run starts

Moved to [Pull request lanes and the checks behind them](testing/lanes.md#how-many-jobs-a-run-starts).

### The Rust lane's shards

Moved to [Runners by system and the shards of each lane](testing/runners-and-shards.md#the-rust-lanes-shards).

### Balancing the e2e shards

Moved to [Runners by system and the shards of each lane](testing/runners-and-shards.md#balancing-the-e2e-shards).

### No real login on CI

Moved to [Pull request lanes and the checks behind them](testing/lanes.md#no-real-login-on-ci).

## Flaky tests

Moved to [Flaky tests, the repeat lane and nightly failures](testing/flaky.md#flaky-tests).

### The repeat lane

Moved to [Flaky tests, the repeat lane and nightly failures](testing/flaky.md#the-repeat-lane).

### Nightly failures

Moved to [Flaky tests, the repeat lane and nightly failures](testing/flaky.md#nightly-failures).

## Reviewing a pull request that adds or changes a test

Moved to [Choosing a test, waiting and ordering, reviewing a test](testing/strategy.md#reviewing-a-pull-request-that-adds-or-changes-a-test).

## Mobile relay protocol

Moved to [Mobile relay protocol gate](testing/relay-protocol.md#mobile-relay-protocol).
