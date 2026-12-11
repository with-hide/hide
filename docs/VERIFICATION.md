# Verification

This guide answers the question asked before a change is called verified: which check proves this claim, and how to run it without touching the operator's work.
It owns only what no other document does: the choice of check, the traps that have made a check prove nothing, the tools for native QA, and device checks.
How a test is written, its fixture included, lives in [TESTING.md](TESTING.md); the gates are listed in [CONTRIBUTING.md](../CONTRIBUTING.md), build identity lives in [dev-runtime.md](dev-runtime.md), and runtime isolation and measurement live in [PERFORMANCE_TESTING.md](PERFORMANCE_TESTING.md).

This guide is kept as pieces under [docs/verifying/](verifying/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/VERIFICATION.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [Picking the check, probing a real agent and a device check](verifying/pick-the-check.md) | `scripts/verify-cargo.sh`, `desktop/e2e/status-page.spec.ts`, `desktop/e2e/packaged-window.spec.ts`, `desktop/e2e/device-home.ts`, `desktop/e2e/remote-workspace.spec.ts`, `desktop/e2e/device-kit.spec.ts` |
| [Before an e2e run, manual native QA and run isolation](verifying/native-qa.md) | `desktop/e2e/fixture.ts`, `desktop/e2e/electron-window.ts`, `web/e2e/ime.ts`, `web/e2e/pane-holders.mjs`, `web/src/areaCycle.test.ts`, `scripts/agent_live_check/` |
| [The agent journey: what it proves, scenes and cells](verifying/journey.md) | `contracts/agent-journey.json`, `contracts/agent-clis.json`, `scripts/agent_journey/`, `scripts/agent-journey-lane.py`, `hide-agent-adapter/src/scene.rs` |
| [The agent journey: local mode, daily real login, CI lanes and canary](verifying/journey-modes.md) | `scripts/agent_live_check/`, `scripts/agent_journey/account.py`, `scripts/agent_journey/daily.py`, `scripts/agent_journey/runner_python.py`, `scripts/agent-journey-daily.py`, `.github/workflows/agent-journey.yml`, `.github/workflows/nightly.yml`, `scripts/agent-cli-latest.py`, `scripts/agent-canary-record.py`, `scripts/agent-cli-pins.py`, `.github/workflows/agent-pins.yml`, `scripts/install-agent-clis.py` |
| [The agent journey's fake model](verifying/fake-model.md) | `scripts/agent_journey/fake_model.py`, `scripts/agent_journey/fake_lane.py`, `scripts/agent_journey/local.py`, `contracts/agent-clis.json`, `web/e2e/shims/` |

## Pick the check by the claim

Moved to [Picking the check, probing a real agent and a device check](verifying/pick-the-check.md#pick-the-check-by-the-claim).

## Before an e2e run

Moved to [Before an e2e run, manual native QA and run isolation](verifying/native-qa.md#before-an-e2e-run).

## Probing a real agent

Moved to [Picking the check, probing a real agent and a device check](verifying/pick-the-check.md#probing-a-real-agent).

## Manual native QA

Moved to [Before an e2e run, manual native QA and run isolation](verifying/native-qa.md#manual-native-qa).

### Why targeting is the hard part

Moved to [Before an e2e run, manual native QA and run isolation](verifying/native-qa.md#why-targeting-is-the-hard-part).

### Tools

Moved to [Before an e2e run, manual native QA and run isolation](verifying/native-qa.md#tools).

### Procedure

Moved to [Before an e2e run, manual native QA and run isolation](verifying/native-qa.md#procedure).

### Evidence

Moved to [Before an e2e run, manual native QA and run isolation](verifying/native-qa.md#evidence).

### Focused-area navigation

Moved to [Before an e2e run, manual native QA and run isolation](verifying/native-qa.md#focused-area-navigation).

## Run isolation

Moved to [Before an e2e run, manual native QA and run isolation](verifying/native-qa.md#run-isolation).

## Agent journey

Moved to [The agent journey: what it proves, scenes and cells](verifying/journey.md#agent-journey).

### What it proves

Moved to [The agent journey: what it proves, scenes and cells](verifying/journey.md#what-it-proves).

### Agent scenes

Moved to [The agent journey: what it proves, scenes and cells](verifying/journey.md#agent-scenes).

### Cells, reasons and exit codes

Moved to [The agent journey: what it proves, scenes and cells](verifying/journey.md#cells-reasons-and-exit-codes).

### Local mode (macOS)

Moved to [The agent journey: local mode, daily real login, CI lanes and canary](verifying/journey-modes.md#local-mode-macos).

### The daily real-login journey

Moved to [The agent journey: local mode, daily real login, CI lanes and canary](verifying/journey-modes.md#the-daily-real-login-journey).

### The fake model (`--fake-model`)

Moved to [The agent journey's fake model](verifying/fake-model.md#the-fake-model---fake-model).

### The CI lanes

Moved to [The agent journey: local mode, daily real login, CI lanes and canary](verifying/journey-modes.md#the-ci-lanes).

### The agent canary

Moved to [The agent journey: local mode, daily real login, CI lanes and canary](verifying/journey-modes.md#the-agent-canary).

## A device check

Moved to [Picking the check, probing a real agent and a device check](verifying/pick-the-check.md#a-device-check).
