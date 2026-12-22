# Install hide

hide runs on Apple Silicon Macs with macOS 14 or later, on Windows x64 and on Linux x64.
You can install a published release when one is available or build the same app from source today.
Each release carries a signed macOS app and unsigned Windows and Linux packages, built from the same source; [Install on Windows](#install-on-windows) and [Install on Linux](#install-on-linux) say how to install those, and [What each system supports](#what-each-system-supports) records where each system stands.

This guide is kept as pieces under [docs/install/](install/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/INSTALL.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [Install, build from source and verify](install/install-release.md) | `desktop/scripts/package.mjs`, `desktop/scripts/smoke-package.mjs`, `desktop/resources/`, `.github/workflows/package.yml`, `.github/workflows/release-candidate.yml`, `site/public/cli`, `site/public/cli.ps1`, `site/public/vercel.json`, `site/tests/cli-install.test.mjs` |
| [Per-system support record](install/systems.md) | `hide-platform/`, `desktop/src/main/`, `hided/src/browser_routes.rs`, `hided/src/screen_net.rs`, `hide-agent-hooks/tests/it/windows_hook_command.rs`, `hide-agent-hooks/tests/it/windows_scripts.rs`, `.github/workflows/pr.yml`, `.github/workflows/os-contract.yml`, `.github/workflows/package.yml`, `.github/workflows/nightly.yml` |
| [First launch and the install kit](install/first-launch.md) | `hide-kit/src/agent_kit.rs`, `hide-kit/src/coordination_retirement.rs`, `hide-kit/src/retirement_inspection.rs`, `hide-kit/src/legacy.rs`, `hide-kit/src/hooks.rs`, `hided/src/core_install/` |
| [Hide state folder layout](install/state-folders.md) | `hide-kit/src/layout.rs`, `hide-kit/src/holders.rs`, `hided/src/attachments.rs`, `hide-agent-hooks/`, `hide-core/src/latest_file.rs`, `hide-core/src/stored_state_tests.rs` |
| [Connect a phone or another computer](install/connect.md) | `hided/src/mobile/`, `hided/src/moved_core.rs`, `hide-peer/`, `hide-node/src/ssh/`, `hide-relay-protocol/` |
| [Update, uninstall and troubleshooting](install/update-uninstall.md) | `hided/src/core_update.rs`, `hide-kit/src/agent_update.rs`, `hide-holder/`, `hided/src/cli.rs` |

## Requirements

Moved to [Install, build from source and verify](install/install-release.md#requirements).

## Install a release

Moved to [Install, build from source and verify](install/install-release.md#install-a-release).

### Install on macOS

Moved to [Install, build from source and verify](install/install-release.md#install-on-macos).

### Install on Windows

Moved to [Install, build from source and verify](install/install-release.md#install-on-windows).

### Install on Linux

Moved to [Install, build from source and verify](install/install-release.md#install-on-linux).

### Moving from a zip or tar.gz build

Moved to [Install, build from source and verify](install/install-release.md#moving-from-a-zip-or-targz-build).

### What differs from the macOS app

Moved to [Install, build from source and verify](install/install-release.md#what-differs-from-the-macos-app).

### What each system supports

Moved to [Per-system support record](install/systems.md#what-each-system-supports).
For a limitation shared by macOS, Windows and Linux, see [Pi's live bot notices](ui-behavior/hide-bot.md#pi-live-notices).

### Make the command available in a new shell

Moved to [Install, build from source and verify](install/install-release.md#make-the-command-available-in-a-new-shell).

## Install only the hide command

Moved to [Install, build from source and verify](install/install-release.md#install-only-the-hide-command).

## Build and install from source

Moved to [Install, build from source and verify](install/install-release.md#build-and-install-from-source).

### Try hide in a browser

Moved to [Install, build from source and verify](install/install-release.md#try-hide-in-a-browser).

## Verify the installed app

Moved to [Install, build from source and verify](install/install-release.md#verify-the-installed-app).

## First launch

Moved to [First launch and the install kit](install/first-launch.md#first-launch).

### What the first launch installs

Moved to [First launch and the install kit](install/first-launch.md#what-the-first-launch-installs).

### Coordination retirement

Moved to [First launch and the install kit](install/first-launch.md#coordination-retirement).

### When a kit pass stops before changing anything

Moved to [First launch and the install kit](install/first-launch.md#when-a-kit-pass-stops-before-changing-anything).

### Desk's agents

Moved to [First launch and the install kit](install/first-launch.md#desks-agents).

### Where Hide keeps its files

Moved to [Hide state folder layout](install/state-folders.md#where-hide-keeps-its-files).

## Connect your phone

Moved to [Connect a phone or another computer](install/connect.md#connect-your-phone).

## Connect another computer that runs Hide

Moved to [Connect a phone or another computer](install/connect.md#connect-another-computer-that-runs-hide).

## Connect another Mac over SSH

Moved to [Connect a phone or another computer](install/connect.md#connect-another-mac-over-ssh).

## A core moved to another Mac before 1.2.0

Moved to [Connect a phone or another computer](install/connect.md#a-core-moved-to-another-mac-before-120).

## Update

Moved to [Update, uninstall and troubleshooting](install/update-uninstall.md#update).

### When an update goes wrong

Moved to [Update, uninstall and troubleshooting](install/update-uninstall.md#when-an-update-goes-wrong).

## Uninstall

Moved to [Update, uninstall and troubleshooting](install/update-uninstall.md#uninstall).

### Earlier builds and the transition

Moved to [Update, uninstall and troubleshooting](install/update-uninstall.md#earlier-builds-and-the-transition).

## Troubleshooting

Moved to [Update, uninstall and troubleshooting](install/update-uninstall.md#troubleshooting).

### The window shows a connection failure instead of the app

Moved to [Update, uninstall and troubleshooting](install/update-uninstall.md#the-window-shows-a-connection-failure-instead-of-the-app).

### A pane does not open

Moved to [Update, uninstall and troubleshooting](install/update-uninstall.md#a-pane-does-not-open).

### An agent cannot start

Moved to [Update, uninstall and troubleshooting](install/update-uninstall.md#an-agent-cannot-start).

### Remote workspaces do not connect

Moved to [Update, uninstall and troubleshooting](install/update-uninstall.md#remote-workspaces-do-not-connect).
