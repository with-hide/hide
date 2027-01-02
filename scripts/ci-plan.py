#!/usr/bin/env python3
"""Which `pr.yml` lanes a change needs, and whether `verify` may pass.

`plan` classifies the paths a pull request changes into lanes; every job in
`pr.yml` runs when its lane is in the plan, and `aggregate` is `verify`'s one
step: a planned lane must have succeeded and an unplanned one must have been
skipped, so a lane whose `if:` is wrong fails `verify` instead of passing it.

A push to main, a comparison that cannot be computed and a path no rule
claims use the existing full plan (without `package` or `agent-clis`).
CI definition changes on a pull request exercise every lane, including those
two, but for `agent-journey-fake`, which runs the real agent CLIs for the
agents a pull request changes (`journey_agents`) and for nothing else.
No lane takes a macOS runner for anything but what only macOS proves
(`os-contract-macos`, `desktop-e2e`, `omp-contract`'s SDK boundary, `vt`'s
macOS build of libghostty-vt, and `package`'s packaged app); the rest of the macOS checks are jobs of `nightly.yml`.
A pull request runs those macOS jobs only when it changes a macOS path
(MACOS_PATHS, MACOS_CODE); otherwise the plan drops the macOS-only lanes and
its `macos` output leaves out the macOS legs of the others, and main's push
run and the nightly run every macOS job.
Nightly explicitly owns agy and the journey in its direct calls and removes
those two internal lanes from its verify plan. `nightly-scope` says which of
the nightly's jobs one run selects and on which systems (Linux and Windows
daily, macOS twice a week), and `nightly-aggregate` checks that run against it.

A pull request whose last green run still stands plans `policy` alone, or
also the unit checks when only registered desktop unit tests changed: what
it adds to main differs from what that run checked only in policy paths or
registered desktop unit tests, and main has changed none of the paths it adds that a lane
reads. Each pull request run keeps a plan record for the next one to read; a
missing run or record, or a lookup, fetch or comparison that fails, leaves
the plan as it is.
docs/TESTING.md, "Which lanes a pull request runs", owns the rules and the
reasons for them.
"""
import argparse
import bisect
from fnmatch import fnmatchcase
import importlib.util
import json
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parent.parent

# The tests a pull request adds or changes, which the `repeat` lane runs many
# times (scripts/ci-repeat.py owns what counts as one).
_REPEAT = importlib.util.spec_from_file_location("ci_repeat", Path(__file__).resolve().parent / "ci-repeat.py")
ci_repeat = importlib.util.module_from_spec(_REPEAT)
_REPEAT.loader.exec_module(ci_repeat)
NO_REPEAT = {"web": [], "units": [], "rust": [], "rust_sources": [], "rust_files": []}

# The order is the order the summary prints.
LANES = (
    "policy",
    "rust",
    "checks",
    "android",
    "docs",
    "relay-protocol",
    "os-contract",
    "os-contract-macos",
    "vt",
    "holder-restart",
    "agy-contract",
    "omp-contract",
    "agent-journey",
    "agent-journey-fake",
    "agent-clis",
    "windows-check",
    "windows-e2e",
    "windows-desktop",
    "windows-wsl",
    "web-e2e",
    "remote-mailbox",
    "remote-mailbox-arm",
    "repeat",
    "desktop-e2e",
    "package",
    "merge-rust",
    "merge-web",
)
# A merge queue group runs these and `policy` and nothing else, and no other run
# plans them. A group commit is main with the pull requests queued ahead of it and
# this one merged in, each of which passed `verify` on its own; what two changes
# that each passed break together without a conflict is mostly a compile, type or
# baseline failure (on 2026-10-05 one pull request removed an export another one
# imported, and both had passed), which these find in minutes. A behavior only
# the two changes together break is left to main's push run, which plans every
# lane (CONTRIBUTING.md, Merging into main).
MERGE_GROUP_ONLY_LANES = ("merge-rust", "merge-web")
MERGE_GROUP_LANES = ("policy",) + MERGE_GROUP_ONLY_LANES
# The real agent CLIs on the journey's fake model, planned with the agents it
# measures (`with_journey_agents`), never by a path alone.
JOURNEY_FAKE_LANE = "agent-journey-fake"
# What a path can plan: every lane but the merge group's own and the one above.
PATH_LANES = tuple(lane for lane in LANES if lane not in (*MERGE_GROUP_ONLY_LANES, JOURNEY_FAKE_LANE))
# What a full plan runs. `package` builds host packages and device kits from cold
# on their runners, so it runs for a change to what goes into one (PACKAGE_PATHS) and
# nothing else: main's push runs leave it out, the nightly calls
# `package.yml` itself and a release builds its own. `agent-clis` installs
# every pinned agent CLI on Linux and Windows for a change to
# the pin table, its installer or the adapter contract whose full-access
# flags it finds in each CLI's help, and nothing else, since no other path
# reaches what it installs; the nightly's and a release's journey install
# every CLI too. `holder-restart` installs every pinned CLI too and runs each
# in a pane holder across a node restart on all three systems, for a change to
# the holder, the node's holder code, the pins or the lane's own scripts; the
# nightly runs it on its own. `repeat` runs the tests a pull request adds or
# changes, which a push to main or the nightly has no diff to name (a pull
# request that edits a CI definition does plan it, with the tests it changes).
FULL_LANES = tuple(lane for lane in PATH_LANES if lane not in ("package", "agent-clis", "holder-restart", "repeat"))

# Crates whose change reaches what differs by operating system: the platform
# layer, the install kit and hooks, and the daemon and
# core that `windows check` and the OS contract run on each system.
OS_CRATES = {
    "hide-core",
    "hided",
    "hide-agent-hooks",
    "hide-host",
    "hide-kit",
    "hide-platform",
}
# The crates whose agy tests the agy contract runs on Linux and Windows: the
# agent table, the hook and trust writer, the install kit, the conversation
# readers and the Hide AI backend (`agy-contract.yml`).
AGY_CRATES = {"hide-agent-adapter", "hide-agent-hooks", "hide-ai", "hide-kit", "hide-session"}
# `windows-desktop` is among them because the desktop app starts hided
# through `hide connect` there, the system's processes and local stream.
OS_LANES = ("os-contract", "windows-check", "windows-e2e", "windows-desktop")
# The remote mailbox lane builds `hided`, `hide`, the host helper and the hook
# binary, and runs `hided`'s `remote_delivery`, `node_contract`,
# `device_bootstrap` and `system_ssh` tests against them over the system's
# ssh and sshd, its `old_state_folder` test against a real daemon, and
# `hide-host`'s check of another account's open on a device's bridge; a
# change to any crate they link (the device link's `hide-node` and
# `hide-node-link` reach it through `hided`), or to the tests, can change its
# result, and nothing else can. Web code and web specs do not reach it.
MAILBOX_CRATES = {"hide-core", "hided", "hide-agent-hooks", "hide-host"}
# The same lane on a Linux arm64 runner (with-hide/hide-private#501): an
# arm64 Linux machine is a device whose kit a core of another platform takes
# from its release, and here the core's own build connects to one. It is planned
# for the device link's own crates, its device test and the device kit
# contract (`DEVICE_KIT_CONTRACT`); a change elsewhere in what the lane builds
# is the x86_64 lane's to catch, with main's push run and the nightly running
# both.
ARM_DEVICE_CRATES = {"hide-node", "hide-node-link"}
ARM_DEVICE_FILES = ("hided/tests/it/device_own_engine.rs",)
# The platforms a device kit is made for: `hide-node` includes it in its
# source (`include_str!`), so a change to it is a change to that crate, and
# the packaging scripts read it too (READERS, MACOS_LANE_INPUTS).
DEVICE_KIT_CONTRACT = "contracts/device-kits.json"
# What two machines say to each other: `hide-peer-protocol` includes it in its
# source (`include_str!`) and a build that is not a release sends its hash in
# its hello, so a change to it is a change to that crate.
PEER_LINK_CONTRACT = "contracts/peer-link.json"
# The Mac app's identity as macOS's consent knows it: `hide-kit` includes it
# in its source (`include_str!`), so a change to it is a change to that crate,
# and the packaging scripts read it too (READERS, MACOS_LANE_INPUTS).
APP_IDENTITY_CONTRACT = "contracts/app-identity.json"
# What `cargo deny` (`scripts/verify-cargo.sh deny`) and the npm audit
# (`scripts/audit-shipped-packages.py`) read: a pull request that changes one
# has every crate's license and the advisory database checked in its Rust
# lane, and the npm packages that ship in `checks`. The nightly checks too, and
# finds an advisory published against a package main already has; main's push
# run does not, so a new advisory never stops merges (CONTRIBUTING.md, CI
# gates).
DENY_PATHS = ("Cargo.lock", "deny.toml", "scripts/install-cargo-deny.sh",
              "pnpm-lock.yaml", "pnpm-workspace.yaml", "scripts/audit-shipped-packages.py")
# The WSL device lane (`wsl-device.yml`) connects a real WSL 2 distribution
# through `wsl.exe`, and the runner's own OpenSSH Server and an sshd in that
# distribution over Windows' own `ssh.exe`: the crates the links cross (the
# platform layer's WSL listing, the connector and its pipe, the system ssh,
# the link's protocol, the helper's serve) and the node command the helper
# runs as, and the two kit files the redirection guard walk proves: the
# Windows command's shim (`cli_windows.rs`) and the helper root's `current`
# folder (`current.rs`); the rest of hide-kit does not reach the link
# (with-hide/hide-private#596). The core's decisions about a
# WSL device have their own unit tests, so a change to a crate that only
# consumes these does not plan it.
WSL_CRATES = {"hide-host", "hide-node", "hide-node-link", "hide-platform"}
WSL_CRATE_FILES = (
    "hide-kit/src/cli_windows.rs",
    "hide-kit/src/current.rs",
    "hided/src/node_cli.rs",
    "hided/tests/it/wsl_device.rs",
    "hided/tests/it/windows_ssh_device.rs",
)
# The vt lane builds the terminal parser, whose Zig build differs by system,
# and runs the pane holder's tests, since the holder links the parser and its
# tests start it on all three systems (docs/TESTING.md, The pane holder); the
# holder's version folders, a state folder's pane records and its bots' rooms
# are hide-kit code those tests check, and an agent held in a room
# (`hide-holder/tests/it/desk/`) hide-desk's.
VT_CRATES = {"hide-vt", "hide-holder", "hide-holder-protocol"}
VT_CRATE_FILES = ("hide-kit/src/holders.rs", "hide-kit/src/panes.rs", "hide-kit/src/panes/rooms.rs", "hide-desk/src/host.rs",
                  "hide-desk/src/rpc.rs", "hide-desk/src/session.rs", "hide-desk/src/read_ahead.rs")
# The node's holder code and the node the holder restart lane drives
# (`holder-restart.yml`); with the holder's crates and VT_CRATE_FILES, the
# crate paths that plan it.
HOLDER_NODE_FILES = ("hide-node/src/terminal/holder.rs", "hide-node/examples/holder_node/*")

# The desktop suite drives the web shell and the daemon inside the app, so
# every web shell file plans `desktop-e2e` beside `web-e2e`: a desktop spec
# that asserts what the shell shows breaks on main's full run otherwise (#1106
# did, issue #1288). A crate change plans `web-e2e` alone: the macOS queue it
# would wait in cost a crate-only pull request half its run, and main's full
# run is the net for a desktop spec that asserts what the core shows (#1147,
# the accepted risk).
#
# Web files the desktop host imports or drives through native input: the host
# bridge, the shortcut registry the menu is built from, the store and
# snapshot, terminal input, and the focus and area code chords move. What they
# do differs by system, so they also plan the Windows suites.
SHARED_WEB = (
    "web/src/host.ts",
    "web/src/revealExternal.ts",
    "web/src/shortcuts.ts",
    "web/src/shortcutLabels.ts",
    "web/src/keyboard.ts",
    "web/src/keys.ts",
    "web/src/store.ts",
    "web/src/snapshot.ts",
    "web/src/ws.ts",
    "web/src/connection.ts",
    "web/src/terminals.ts",
    "web/src/terminalLinks.ts",
    "web/src/terminalLinkProvider.ts",
    "web/src/selection.ts",
    "web/src/areaCycle.ts",
    "web/src/areaFocus.ts",
    "web/src/viewFocus.ts",
    "web/src/browserViews.ts",
    "web/src/BrowserDisplay.tsx",
    "web/src/PaneView.tsx",
    "web/src/App.tsx",
    "web/src/main.tsx",
)
SHARED_WEB_LANES = ("windows-e2e", "windows-desktop")

# Files a lane outside their own directory reads: a change to one also plans
# that lane, and the Rust crates whose tests read it. An entry ending in `/`
# is a folder. Keep this beside the test that reads the file. A path no other
# rule claims plans its readers here and nothing else.
READERS = (
    # No row for `web/src/`, `hided/src/`, `AGENTS.md` or `CLAUDE.md`: the text
    # of them a test holds is read by `scripts/check-shell-structure.py` in
    # `policy`, which every plan has, and no Rust test reads them.
    # web/e2e/s2, s3 and s7 import the wire path conversion.
    ("desktop/src/main/wirePath.ts", {"checks", "web-e2e", "windows-e2e"}, set()),
    # web/e2e/markdown-html.spec.ts opens the repository README with its logo
    # and hero picture and asserts what they draw (#1994 broke main by
    # changing the hero with no web-e2e run).
    ("README.md", {"web-e2e"}, set()),
    ("design/brand/hide-icon-blinking.svg", {"web-e2e"}, set()),
    # The web shell draws Hide's face from the still icon (`components/bot-mark.tsx`), so its build and tests read it.
    ("design/brand/hide-icon.svg", {"checks", "web-e2e"}, set()),
    ("site/public/assets/video/kick-conductor.gif", {"web-e2e"}, set()),
    # site/tests/legal.test.mjs holds the Play data safety answers to what the privacy
    # policy says (`docs` runs the site's tests); a `.md` is documentation otherwise.
    ("mobile/store/android/play-forms.md", {"docs"}, set()),
    # web/src/settings.test.ts, theme.test.ts and web/e2e/theme.spec.ts read the tokens.
    ("design/tokens.json", {"checks", "web-e2e"}, set()),
    # web/src/shortcutsDoc.test.ts checks the chord table in UI_BEHAVIOR.md's piece.
    ("docs/ui-behavior/navigation.md", {"checks"}, set()),
    # hide-agent-adapter's contract test checks the usage coverage table in
    # the guide and the logo manifest the shell bundles.
    ("docs/ai-providers/usage.md", {"rust"}, {"hide-agent-adapter"}),
    # hide-agent-hooks' folder_trust_contract test reads the support table's
    # folder trust gap row in INSTALL.md's piece (a split with no rust run broke main).
    ("docs/install/systems.md", {"rust"}, {"hide-agent-hooks"}),
    ("web/src/assets/agents/manifest.json", {"rust"}, {"hide-agent-adapter"}),
    # The contracts a test holds the code to; the code does not read them.
    # hide-core's memory_hook test reads the WebSocket schema, and hided's
    # desktop notices test holds a handed notice's codes and length to it.
    # The web shell's types are generated from it (`gen:types`) and committed,
    # and web/scripts/gen-types.test.mjs holds them to it.
    ("contracts/hided-ws.schema.json", {"rust", "checks"}, {"hide-core", "hided"}),
    # hide-core's `schema` test, and web/scripts/gen-types.test.mjs.
    ("contracts/snapshot-types.schema.json", {"rust", "checks"}, {"hide-core"}),
    # hide-core's `agent_state::notice_table` tests, and
    # web/src/noticeSurfaces.test.ts.
    ("contracts/notice-surfaces.json", {"rust", "checks"}, {"hide-core"}),
    # hide-agent-adapter's contract test; web/src/agentAdapters.ts imports it
    # into the shell, which plans what a web shell file plans.
    ("contracts/agent-adapters.json", {"rust", "checks", "web-e2e"}, {"hide-agent-adapter"}),
    # hided's `cli_contract` test, and the user docs' CLI reference, which reads the
    # commands it describes (`scripts/docs/cli-reference.mjs`).
    ("contracts/hide-cli.json", {"rust", "docs"}, {"hided"}),
    # policy's test_agent_journey_cells shares the hook's prompt identity examples.
    ("hide-agent-hooks/tests/fixtures/bell-prompt-identity.json", {"policy"}, set()),
    # hide-agent-adapter's contract test.
    ("contracts/usage-coverage.json", {"rust"}, {"hide-agent-adapter"}),
    # desktop/scripts/device-helpers.mjs reads the device kit contract (tested
    # by the desktop unit suite), and site/tests/cli-install.test.mjs holds the
    # CLI-only installers to its format, manifest and asset pattern (`docs` and
    # `windows-check`); `classify` plans hide-node's lanes for it.
    (DEVICE_KIT_CONTRACT, {"checks", "windows-check", "docs"}, set()),
    # desktop/scripts/app-identity.mjs reads the app identity contract, and
    # its test runs in the desktop unit suite; `classify` plans hide-kit's
    # lanes for it.
    (APP_IDENTITY_CONTRACT, {"checks", "windows-check"}, set()),
    # hide-node's kit contract test holds the Windows kit's runtime to the
    # pinned ConPTY files, so a pin that changes them fails in the pull
    # request, not in a release's kit.
    ("contracts/conpty.json", {"rust"}, {"hide-node"}),
)


def reader_entries(name):
    """The READERS entries that read the changed path `name`."""
    return [entry for entry in READERS
            if name == entry[0] or (entry[0].endswith("/") and name.startswith(entry[0]))]


# Each macOS lane's inputs, from the reusable workflow it runs. A glob's `*`
# includes descendants. Desktop's two shards share one lane and one decision.
# Crate-only desktop coverage stays on main/nightly (the accepted #1147 risk).
# OMP keeps whole crates: its public SDK contract uses hide-ai and hide-platform.
# A new/unknown input still takes the full fallback below, never a silent skip.
MACOS_LANE_INPUTS = {
    "relay-protocol": {"paths": ("hide-relay-protocol/*", "hide-relay/*", "scripts/build-relay-wasm.sh", "scripts/check-relay-protocol.sh")},
    "desktop-e2e": {
        "paths": (
            "desktop/src/*", "desktop/static/*", "desktop/e2e/*",
            "desktop/playwright.config.ts", "desktop/vitest.config.ts", "desktop/scripts/build.mjs",
            # global-setup.ts -> fused-electron.ts applies the shipped fuses.
            "desktop/scripts/fuses.mjs", "desktop/scripts/fuses.d.mts",
            "web/src/*", "web/test/*", "web/public/*", "web/index.html", "web/e2e/*", "web/vite.config.ts",
            "contracts/agent-adapters.json",
        ),
        # The app never loads the phone page; web specs run only in web-e2e.
        # Desktop fixtures import the other web/e2e helpers and C shims.
        "exclude": ("web/public/m/*", "web/e2e/*.spec.ts", "web/e2e/*.md", "desktop/e2e/*.md"),
    },
    "os-contract-macos": {"paths": ("hide-platform/*",)},
    "omp-contract": {"paths": ("hide-ai/*", "hide-platform/*")},
    "package": {
        # compile (macos) and package (macos) are one dependency chain. Keep
        # both for the package's scripts, resources, kit, hooks and updater.
        "paths": (
            "desktop/scripts/*", "desktop/package.json", "desktop/resources/*", "desktop/native/*",
            "contracts/conpty.json", "contracts/device-kits.json", APP_IDENTITY_CONTRACT, "scripts/fetch-conpty.py",
            "scripts/verify-cargo.sh", "scripts/verify-web.sh", "scripts/toolchain-env.sh", "scripts/package-e2e.sh", "scripts/package-e2e-report.py",
            "hided/build.rs", "hided/src/cli.rs", "hide-kit/*", "hide-agent-hooks/*",
            "desktop/src/main/updater*", "desktop/src/main/signedFeed*", "scripts/check-release-assets.mjs", "scripts/update-signature.*", "desktop/e2e/packaged-*",
        ),
    },
}
# Used by green-run reuse too: package inputs are never policy-only changes.
PACKAGE_PATHS = MACOS_LANE_INPUTS["package"]["paths"]
# A change to CI's own decisions must exercise every lane, including packaging
# and pinned CLI installation, even when a workflow is normally nightly-only.
ALL_LANE_PATHS = (".github/workflows/*", ".github/actions/*", "scripts/ci-plan.py")


def macos_lanes(name):
    """The macOS checks that read this input; registered unit tests run elsewhere."""
    if is_unit_test(name):
        return set()
    return {lane for lane, inputs in MACOS_LANE_INPUTS.items()
            if any(fnmatchcase(name, pattern) for pattern in inputs["paths"])
            and not any(fnmatchcase(name, pattern) for pattern in inputs.get("exclude", ()))}


# Whether a pull request takes a macOS runner at all (operator decision
# 2026-11-01). GitHub's hosted macOS runners are shared by every pull request
# of the organization, and over the 40 green `pr.yml` runs of 2026-10-31 and
# 11-01 the macOS jobs ended 24 of them, mostly by waiting for a runner; a
# pull request therefore runs its macOS jobs only when it changes one of
# these paths, and main's push run and the nightly run all of them. A macOS
# break another change causes shows up on main and is fixed before the next
# release (CONTRIBUTING.md, When main's push run fails).
#
# The lanes that run on macOS alone, dropped from a pull request's plan
# without a macOS path, and the lanes with a macOS leg beside their Linux and
# Windows ones, which run without it (`pr.yml` reads the plan's `macos`).
MACOS_ONLY_LANES = ("os-contract-macos", "desktop-e2e")
MACOS_LEG_LANES = ("relay-protocol", "vt", "holder-restart", "omp-contract", "package")
# Each entry is code or CI whose macOS form only a macOS job of a pull
# request proves. A glob's `*` includes descendants.
MACOS_PATHS = (
    "hide-relay-protocol/*", "hide-relay/*", "scripts/build-relay-wasm.sh", "scripts/check-relay-protocol.sh",
    ".github/workflows/relay-protocol.yml",
    # The workflows that define the macOS jobs a pull request runs, and
    # `pr.yml`, which calls them and picks their runners and legs.
    ".github/workflows/pr.yml", ".github/workflows/desktop-e2e.yml", ".github/workflows/os-contract.yml",
    ".github/workflows/vt.yml", ".github/workflows/holder-restart.yml", ".github/workflows/omp-contract.yml",
    ".github/workflows/package.yml",
    # Steps every macOS job runs: the Rust and vt caches keyed by system and
    # `compile (macos)`'s quick release build.
    ".github/actions/*",
    # This plan, which decides which macOS jobs run.
    "scripts/ci-plan.py",
    # The packaged macOS app, which only `package (macos)` builds and starts:
    # its signing and notarization, the packager and installers that make the
    # .app, dmg and zip (their Windows and Linux forms are the package lane's
    # other jobs), and the entitlements, icon and Swift helper only the .app carries.
    "desktop/scripts/macos-*.mjs", "desktop/scripts/package.mjs", "desktop/scripts/installers.mjs",
    # The name the app's programs outside the bundle answer macOS's consent
    # under, which `package (macos)` signs them with and reads back.
    "desktop/scripts/app-identity.mjs", APP_IDENTITY_CONTRACT,
    "desktop/resources/entitlements/*", "desktop/resources/hide.icns", "desktop/native/*",
    # The desktop host's macOS forms, which only the macOS desktop suite
    # runs: the title bar under the traffic lights, the app menu's macOS
    # items, the notification permission read through the Swift helper, VS
    # Code found by its bundle, and the update installed from the zip.
    "desktop/src/main/windowChrome.ts", "desktop/src/main/menu.ts", "desktop/src/main/notificationPermission.ts",
    "desktop/src/main/editor.ts", "desktop/src/main/updater.ts",
    # hide-vt's Zig build: the macOS target it maps and the macOS Zig and
    # inputs it downloads, which `vt (macos)` builds.
    "hide-vt/build.rs", "hide-vt/build-inputs.json",
)
# Folders whose macOS form sits in shared files: a file there counts when it
# holds macOS-only code. `hide-platform` is where each system's form is
# written once: its process, host, local stream, file and launchd login-item
# forms and their contract tests carry `target_os = "macos"` and reach `os
# contract (macOS)` and `omp SDK (macos)`; a file with none (the WSL listing,
# the Windows listeners, path spelling) is proved on Linux and Windows. Its
# manifest names macOS dependencies and holds no code: like every crate's, it
# is proved on macOS by main's push run.
MACOS_CODE = (("hide-platform/*.rs", re.compile(r'target_os\s*=\s*"macos"')),)


def macos_path(status, name, root=ROOT):
    """Why a changed path makes a pull request run its macOS jobs, or None."""
    if is_unit_test(name):
        # Registered desktop unit tests run on Linux and Windows only.
        return None
    if status not in ("A", "M", "D"):
        return f"{status} change, unreadable: {name}"
    if any(fnmatchcase(name, pattern) for pattern in MACOS_PATHS):
        return f"macOS path: {name}"
    for pattern, marker in MACOS_CODE:
        if fnmatchcase(name, pattern):
            if status == "D":
                # A deleted file cannot be read for its code.
                return f"deleted from a folder with macOS code: {name}"
            if marker.search((root / name).read_text(encoding="utf-8", errors="replace")):
                return f"macOS code: {name}"
    return None


def with_macos(result, runs, why):
    """Record whether the macOS jobs run; without them, drop the macOS-only lanes."""
    result["macos"] = {"runs": runs, "why": why}
    if not runs:
        result["lanes"] = [lane for lane in result["lanes"] if lane not in MACOS_ONLY_LANES]
        for lane in MACOS_ONLY_LANES:
            result["reasons"].pop(lane, None)
    return result


def pull_request_macos(result, entries, root=ROOT):
    """A pull request's plan with its macOS jobs only when it changes a macOS path."""
    why = [reason for reason in (macos_path(status, name, root) for status, name in entries) if reason]
    if why:
        return with_macos(result, True, why)
    return with_macos(result, False, ["no macOS path changed; main's push run and the nightly run the macOS jobs"])


# Whether a pull request takes a Windows runner at all (operator decision
# 2026-11-21, the macOS rule of 2026-11-01 applied to Windows). Over 28 hours
# of pull request runs `windows check` and the Windows e2e shards were the
# longest jobs and held the most runner slots, and 39 of 285 failed pull
# request runs in two weeks failed in Windows jobs only; a pull request
# therefore runs its Windows jobs only when it changes a Windows path, and
# main's push run and the nightly run all of them. A Windows break another
# change causes shows up on main and is fixed before the next release
# (CONTRIBUTING.md, When main's push run fails).
#
# The lanes that run on Windows alone in a pull request (`agy-contract` runs
# only its Windows leg there; `rust` runs the same agy tests on Linux), and
# the lanes with a Windows leg beside their Linux one, which run without it
# (`pr.yml` reads the plan's `windows`). `package` is neither: every package
# input is a Windows path (`windows_path`), since the Windows installer and
# the Windows device kit are what it builds, so it never runs without them.
WINDOWS_ONLY_LANES = ("windows-check", "windows-e2e", "windows-desktop", "windows-wsl", "agy-contract")
WINDOWS_LEG_LANES = ("relay-protocol", "os-contract", "vt", "holder-restart", "omp-contract", "agent-journey", "agent-clis")
# Each entry is code or CI whose Windows form only a Windows job of a pull
# request proves. A glob's `*` includes descendants. When it is unclear
# whether a path needs Windows, it does: a Windows path left out is a break
# no pull request shows.
WINDOWS_PATHS = (
    # The workflows that define the Windows jobs a pull request runs, and
    # `pr.yml`, which calls them and picks their legs.
    ".github/workflows/pr.yml", ".github/workflows/web-e2e.yml", ".github/workflows/desktop-e2e.yml",
    ".github/workflows/wsl-device.yml", ".github/workflows/os-contract.yml", ".github/workflows/vt.yml",
    ".github/workflows/holder-restart.yml", ".github/workflows/omp-contract.yml", ".github/workflows/agy-contract.yml",
    ".github/workflows/agent-journey.yml", ".github/workflows/agent-clis.yml", ".github/workflows/relay-protocol.yml",
    ".github/workflows/package.yml", ".github/workflows/windows-check.yml",
    # Steps every Windows job runs: the caches, the fixture shims and their PATH.
    ".github/actions/*",
    # This plan, which decides which Windows jobs run.
    "scripts/ci-plan.py",
    # How a shell reads a command line, PowerShell's syntax among them, which
    # `windows check` runs in Windows PowerShell for the hooks.
    "hide-shell/*",
    # A crate's dependencies, features and build script: a dependency that
    # does not build on Windows, or a Windows-only one, shows only there.
    "*/Cargo.toml", "*/build.rs",
    # The web code whose Windows form differs from Linux's, of the files the
    # desktop host imports or drives (SHARED_WEB above): the host bridge (the
    # firewall ask, the taskbar badge), the chords, their labels and the
    # keyboard (AltGr, a Windows IME, Ctrl+C with a selection), and terminal
    # links (a drive path, the right-click order). The rest of SHARED_WEB is
    # the same code on every system, which the Linux suites run.
    "web/src/host.ts", "web/src/revealExternal.ts", "web/src/shortcuts.ts", "web/src/shortcutLabels.ts",
    "web/src/keyboard.ts", "web/src/keys.ts", "web/src/terminalLinks.ts", "web/src/terminalLinkProvider.ts",
    # The pins a Windows leg installs or runs from: the agent CLIs (agy's
    # Windows download among them), the journey's agents and the flags only
    # their Windows help shows, the device kits (the Windows kit's target),
    # and the terminal parser's build inputs.
    "contracts/agent-clis.json", "contracts/agent-journey.json", "contracts/device-kits.json", "hide-vt/build-inputs.json",
    # The files the WSL device lane proves besides its crates (WSL_CRATE_FILES above).
    *WSL_CRATE_FILES,
)
# A path named for Windows or a piece only Windows has: the ConPTY runtime
# and its pin, PowerShell, WSL, a `win` folder (portable-pty's Windows side),
# the Windows installer's resources and the Windows fixtures and tests; and a
# PowerShell, batch or NSIS script, which runs on Windows alone (a Windows
# device's bootstrap, the installer's script).
WINDOWS_NAME = re.compile(r"(?i)(?:^|[/_.-])(?:windows|win|win32|powershell|conpty|wsl)(?:[/_.-]|$)")
WINDOWS_SCRIPTS = (".ps1", ".psm1", ".cmd", ".bat", ".nsh")
# A changed file that holds Windows-only code: a Rust `cfg` or target that
# names Windows (over several lines, or nested in `any`, `all` or `not`),
# `std::os::windows`, a `win32` branch in desktop, web or script code, a
# Python `os.name` or `platform.system()` branch, a C `_WIN32` branch, or a
# shell's `MINGW*|MSYS*|CYGWIN*` case. A test tagged `@platform` is no
# Windows path by its tag: the Linux suite runs it, and its Windows leg runs
# on main, as its macOS leg does.
WINDOWS_CODE = re.compile(
    r'cfg(?:_attr)?!?\s*\([^;{}\]]*?\bwindows\b|target_(?:os|family)\s*=\s*"windows"|std::os::windows'
    r'|\bwin32\b|os\.name\s*[!=]=\s*["\']nt["\']|platform\.system\(\)'
    r'|\b_WIN(?:32|64)\b|\b_MSC_VER\b|\b__MINGW(?:32|64)__\b|\b__CYGWIN__\b|\b(?:MINGW|MSYS|CYGWIN)\*'
)
# The files whose code `WINDOWS_CODE` reads; a deleted one cannot be read.
CODE_SUFFIXES = (".rs", ".ts", ".tsx", ".mts", ".cts", ".js", ".mjs", ".cjs", ".py", ".sh", ".c", ".h")


# The layer where each system's form is written once, and the Windows-only
# pieces beside it: a file there that holds Windows code runs its Windows
# jobs whatever line changed. Elsewhere a Rust file's change is read against
# its Windows items (`windows_change`).
WINDOWS_LAYER = ("hide-platform/*", "hide-shell/*", "hide-holder/*", "vendor/portable-pty/*", *WSL_CRATE_FILES)
# The Rust tokens the item reader follows; an identifier is kept for `else`,
# `macro_rules` and a macro's name.
RUST_TOKEN = re.compile(r"[A-Za-z_][A-Za-z0-9_]*|[{}()\[\];,#!.?]")
RAW_STRING = re.compile(r'b?r(#*)"')


class Unreadable(Exception):
    """The reader cannot place an item's extent with certainty."""


def rust_tokens(text):
    """The text's tokens with their offsets, and the spans comments cover.

    Strings, characters and comments are skipped; a string, comment or
    raw string left open raises Unreadable.
    """
    tokens, comments, i, size = [], [], 0, len(text)
    while i < size:
        char = text[i]
        if text.startswith("//", i):
            end = text.find("\n", i)
            end = size if end < 0 else end
            comments.append((i, end))
            i = end
        elif text.startswith("/*", i):
            depth, j = 1, i + 2
            while depth:
                if j >= size:
                    raise Unreadable("a block comment is left open")
                if text.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif text.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            comments.append((i, j))
            i = j
        elif (raw := RAW_STRING.match(text, i)) and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
            close = '"' + raw.group(1)
            end = text.find(close, raw.end())
            if end < 0:
                raise Unreadable("a raw string is left open")
            i = end + len(close)
        elif char == '"' or (char == "b" and text.startswith('b"', i) and (i == 0 or not text[i - 1].isalnum())):
            j = i + (2 if char == "b" else 1)
            while j < size and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            if j >= size:
                raise Unreadable("a string is left open")
            i = j + 1
        elif char == "'":
            # A character ('x', '\n', '\u{1F600}') or a lifetime or label ('a).
            if text.startswith("\\", i + 1):
                end = text.find("'", i + 3)
                if end < 0:
                    raise Unreadable("a character is left open")
                i = end + 1
            elif i + 2 < size and text[i + 2] == "'":
                i += 3
            else:
                i += 1
        else:
            token = RUST_TOKEN.match(text, i)
            if token:
                tokens.append((token.group(0), i))
                i = token.end()
            else:
                i += 1
    return tokens, comments


def windows_items(text):
    """The line ranges (first, last, from 1) of the items that carry Windows
    code: from a marker, or the attribute it sits in, to the end of the item,
    statement or block it is on. Raises Unreadable when it cannot tell."""
    tokens, comments = rust_tokens(text)
    lines = [0] + [index + 1 for index, char in enumerate(text) if char == "\n"]

    def line(offset):
        return bisect.bisect_right(lines, offset)
    # Each opening bracket: its token index, its closer's index and whether a
    # macro's body opens there (`name!(`, `macro_rules! name {`).
    opener, stack = {}, []
    for index, (token, _) in enumerate(tokens):
        if token in "([{":
            before = [value for value, _ in tokens[max(0, index - 3):index]]
            macro = ((before[-1:] == ["!"] and len(before) >= 2 and before[-2] != "cfg" and RUST_TOKEN.fullmatch(before[-2])
                      and before[-2][0].isalpha()) or before[-3:-1] == ["macro_rules", "!"])
            stack.append((index, token, macro))
        elif token in ")]}":
            if not stack or {")": "(", "]": "[", "}": "{"}[token] != stack[-1][1]:
                raise Unreadable("the brackets do not balance")
            start, _, macro = stack.pop()
            opener[start] = (index, macro)
    if stack:
        raise Unreadable("the brackets do not balance")
    offsets = [offset for _, offset in tokens]
    items = []
    for marker in WINDOWS_CODE.finditer(text):
        if any(start <= marker.start() < end for start, end in comments):
            continue
        at = bisect.bisect_left(offsets, marker.start())
        enclosing = [start for start, (end, _) in opener.items() if start < at <= end]
        if any(opener[start][1] for start in enclosing):
            raise Unreadable("Windows code inside a macro's body")
        attribute = next((start for start in sorted(enclosing, reverse=True)
                          if tokens[start][0] == "[" and start and tokens[start - 1][0] in ("#", "!")), None)
        if attribute is not None and tokens[attribute - 1][0] == "!":
            # An inner attribute (`#![cfg(windows)]`) holds the whole module.
            return [(1, len(lines))]
        if attribute is not None:
            first = attribute - 1
            scan = opener[attribute][0] + 1
        else:
            first = scan = at
        items.append((line(tokens[first][1]), line(item_end(tokens, opener, scan))))
    return items


def item_end(tokens, opener, scan):
    """The offset where the item that starts at token `scan` ends: a `;` at
    its own depth, the close of a block it opened that no `else`, `.` or `?`
    continues, or the close of the block that holds it."""
    index = scan
    while index < len(tokens):
        token, offset = tokens[index]
        if token in ";":
            return offset
        if token in "([{":
            close = opener[index][0]
            if token == "{" and not (close + 1 < len(tokens) and tokens[close + 1][0] in ("else", ".", "?")):
                return tokens[close][1]
            index = close + 1
            continue
        if token in ")]}":
            # The block that holds the item closes.
            return offset
        index += 1
    raise Unreadable("an item runs to the end of the file")


class Change:
    """A pull request's change read from git: each Rust file's text on both
    sides and the line ranges its hunks replace. The prefixes are named, so a
    clone's `diff.noprefix` or `diff.mnemonicPrefix` cannot move the names
    the headers are read by."""

    def __init__(self, base, head, root=ROOT):
        self.base, self.head, self.root = base, head, root
        self.hunks, self.texts, self.modules = {}, {}, {}
        raw = subprocess.check_output(
            ["git", "diff", "-U0", "--no-renames", "--no-color", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/",
             base, head, "--", "*.rs"],
            cwd=root, stderr=subprocess.PIPE,
        ).decode("utf-8", errors="replace")
        name = None
        for row in raw.splitlines():
            if row.startswith("--- "):
                # A deleted file keeps its old name; an added one takes the new.
                name = None if row == "--- /dev/null" else row[len("--- a/"):]
            elif row.startswith("+++ "):
                name = name if row == "+++ /dev/null" else row[len("+++ b/"):]
            elif row.startswith("@@ ") and name:
                old_start, old_count, new_start, new_count = re.match(
                    r"@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@", row).groups()
                self.hunks.setdefault(name, []).append(
                    (int(old_start), int(old_count or 1), int(new_start), int(new_count or 1), [], []))
            elif name and self.hunks.get(name) and row[:1] in ("-", "+"):
                self.hunks[name][-1][4 if row[0] == "-" else 5].append(row[1:])

    def text(self, side, name):
        """The file's text at the base (`old`) or the head (`new`); empty only
        when the commit's tree lists no such path. Any other failure to read
        it (the commit, the tree or the blob) raises Unreadable, which is no
        answer about the file."""
        key = (side, name)
        if key not in self.texts:
            revision = self.base if side == "old" else self.head
            done = subprocess.run(["git", "show", f"{revision}:{name}"], cwd=self.root, capture_output=True)
            if done.returncode == 0:
                self.texts[key] = done.stdout.decode("utf-8", errors="replace")
            else:
                # The tree says whether the path is there without reading its blob.
                listed = subprocess.run(["git", "ls-tree", revision, "--", name], cwd=self.root, capture_output=True)
                if listed.returncode != 0 or listed.stdout.strip():
                    raise Unreadable(f"git cannot read {name} at {revision}")
                self.texts[key] = ""
        return self.texts[key]


def source(name, side, root, change):
    """A Rust file's text on one side of the change, or on disk without one; empty when absent."""
    if change is not None:
        return change.text(side, name)
    try:
        return (root / name).read_text(encoding="utf-8", errors="replace")
    except FileNotFoundError:
        return ""
    except OSError as error:
        raise Unreadable(f"{name}: {error.strerror}") from error


def module_of(path, root):
    """The module a Rust file is and the folder its module sits in, or None
    for a crate's root (`lib.rs`, `main.rs`, `build.rs`, a binary, a test, an
    example or a bench target)."""
    parent = path.parent
    if (path.name in ("lib.rs", "main.rs", "build.rs")
            or (parent.name == "bin" and parent.parent.name == "src")
            or (parent.name in ("tests", "examples", "benches") and (root / parent.parent / "Cargo.toml").is_file())):
        return None
    return (parent.name, parent.parent) if path.name == "mod.rs" else (path.stem, parent)


def declarations(name, side, root, change):
    """Each (file, line) in the file's crate that may declare its module: a
    `mod` of its name in a module above its folder, or a `path` attribute
    naming the file."""
    path = PurePosixPath(name)
    module, folder = module_of(path, root)
    crate = next((str(above) for above in path.parents if (root / above / "Cargo.toml").is_file()), "")
    pattern = (rf"mod[[:space:]]+(r#)?{module}[[:space:]]*;"
               rf'|path[[:space:]]*=[[:space:]]*"([^"]*/)?{re.escape(path.name)}"')
    revision = [] if change is None else [change.base if side == "old" else change.head]
    done = subprocess.run(["git", "grep", "-n", "-I", "-E", pattern, *revision, "--", f"{crate}/*.rs" if crate else "*.rs"],
                          cwd=root, capture_output=True)
    if done.returncode not in (0, 1):
        raise Unreadable("git cannot search the crate for its module")
    found = []
    for row in done.stdout.decode("utf-8", errors="replace").splitlines():
        if revision:
            row = row[len(revision[0]) + 1:]
        other, line, text = row.split(":", 2)
        place = PurePosixPath(other)
        above = place.parent if place.name in ("mod.rs", "lib.rs", "main.rs") else place.parent / place.stem
        if other != name and ("path" in text or folder == above or above in folder.parents):
            found.append((other, int(line)))
    return found


def windows_module(name, side, root, change, seen=None):
    """Why a Rust file compiles for Windows alone, because its module is
    declared under a Windows `cfg` or inside an outer module that is, or None.
    Raises Unreadable when no file declares it or a declaration cannot be
    placed."""
    if module_of(PurePosixPath(name), root) is None:
        return None
    if change is not None and (side, name) in change.modules:
        return change.modules[side, name]
    seen = seen or {name}
    found = declarations(name, side, root, change)
    if not found:
        raise Unreadable("no file declares its module")
    for parent in sorted({other for other, _ in found}):
        text = source(parent, side, root, change)
        lines = [line for other, line in found if other == parent]
        if WINDOWS_CODE.search(text):
            items = windows_items(text)
            if any(first <= line <= last for line in lines for first, last in items):
                return f"a Windows module: {name}, declared for Windows in {parent}"
        if parent not in seen:
            seen.add(parent)
            reason = windows_module(parent, side, root, change, seen)
            if reason:
                return reason
    if change is not None:
        change.modules[side, name] = None
    return None


def windows_change(name, change):
    """Why a change to a shared Rust file touches its Windows code, or None.

    A changed line that holds a Windows marker does, and so does a hunk inside
    an item a marker is on; a file whose items cannot be read with certainty
    counts as touched, never as untouched.
    """
    hunks = change.hunks.get(name, [])
    for _, _, _, _, removed, added in hunks:
        for row in removed + added:
            if WINDOWS_CODE.search(row):
                return f"Windows code changed: {name}"
    try:
        old_text, new_text = change.text("old", name), change.text("new", name)
    except Unreadable as error:
        return f"Windows code it cannot place the change against ({error}): {name}"
    if not (WINDOWS_CODE.search(old_text) or WINDOWS_CODE.search(new_text)):
        return None
    try:
        old_items = windows_items(old_text)
        new_items = windows_items(new_text)
    except Unreadable as error:
        return f"Windows code it cannot place the change against ({error}): {name}"
    for old_start, old_count, new_start, new_count, _, _ in hunks:
        # The lines a hunk removes, on the old side, and the lines it adds, on the new.
        old_span = (old_start, old_start + old_count - 1) if old_count else None
        new_span = (new_start, new_start + new_count - 1) if new_count else None
        for span, items in ((old_span, old_items), (new_span, new_items)):
            if span and any(first <= span[1] and span[0] <= last for first, last in items):
                return f"a change inside a Windows item: {name}:{span[0]}"
    return None


def windows_path(status, name, crates, root=ROOT, change=None):
    """Why a changed path makes a pull request run its Windows jobs, or None.

    With the pull request's `change`, a Rust file outside WINDOWS_LAYER counts
    only when the change touches its Windows code (`windows_change`); without
    it, the whole file is read.
    """
    if status not in ("A", "M", "D"):
        return f"{status} change, unreadable: {name}"
    if any(fnmatchcase(name, pattern) for pattern in WINDOWS_PATHS):
        return f"Windows path: {name}"
    path = PurePosixPath(name)
    lanes, reason, _ = classify(path, status, crates, root)
    if lanes is None:
        if any(fnmatchcase(name, pattern) for pattern in ALL_LANE_PATHS):
            # A CI definition that defines no Windows job a pull request runs.
            return None
        if fnmatchcase(name, "desktop/resources/*") and not WINDOWS_NAME.search(name):
            # A package resource no other rule names (a Linux install script, a
            # notice): `package` builds and installs it on Windows.
            return f"package input, which the Windows installer and kit carry: {name}"
        # A path no rule narrows plans every lane, and it cannot be shown to leave Windows alone.
        return f"every lane: {reason}"
    package = any(fnmatchcase(name, pattern) for pattern in PACKAGE_PATHS)
    if (not lanes and not reader_entries(name) and not package) or path.suffix in (".md", ".mdx"):
        # Documentation, the design library and paths only `policy` reads; a
        # user docs page about Windows is built and checked on Linux.
        return None
    if WINDOWS_NAME.search(name) or path.suffix.lower() in WINDOWS_SCRIPTS:
        return f"Windows path: {name}"
    if path.suffix == ".rs":
        try:
            inherited = windows_module(name, "old" if status == "D" else "new", root, change)
        except Unreadable as error:
            return f"a module it cannot show to be built off Windows too ({error}): {name}"
        if inherited:
            return inherited
    shared_rust = (change is not None and path.suffix == ".rs"
                   and not any(fnmatchcase(name, pattern) for pattern in WINDOWS_LAYER))
    if shared_rust:
        reason = windows_change(name, change)
        if reason:
            return reason
    elif path.suffix in CODE_SUFFIXES:
        if status == "D":
            return f"deleted code, which cannot be read for its Windows code: {name}"
        try:
            code = (root / name).read_text(encoding="utf-8", errors="replace")
        except OSError as error:
            return f"unreadable, so it cannot be shown to hold no Windows code: {name} ({error.strerror})"
        if WINDOWS_CODE.search(code):
            return f"Windows code: {name}"
    if package:
        return f"package input, which the Windows installer and kit carry: {name}"
    return None


WINDOWS_LANES = WINDOWS_ONLY_LANES + WINDOWS_LEG_LANES
# What a Rust change's Windows form is proved by: `windows check`, which
# compiles the workspace for Windows and runs its Windows tests, and the
# Windows legs of the crate's own lanes (the OS contract, vt and the holder,
# agy, WSL, the relay). The Windows e2e suites drive the app, not the crate's
# Windows code, and the journey's Windows forms run its Python scripts; both
# stay with main's push run and the nightly for a crate, as the macOS desktop
# suite does for every crate change.
RUST_WINDOWS_OFF = ("windows-e2e", "windows-desktop", "agent-journey")


def windows_lanes(status, name, crates, root=ROOT, change=None):
    """The Windows jobs (a Windows-only lane, or a lane's Windows leg) that
    prove a changed path, and why; nothing when no Windows job does."""
    why = windows_path(status, name, crates, root, change)
    if why is None or why.startswith("package input"):
        # A package input without Windows code is proved by `package`, which
        # builds the Windows installer and kit on every run of its lane.
        return set(), why
    own = set(select([(status, name)], crates, root)["lanes"]) & set(WINDOWS_LANES)
    path = PurePosixPath(name)
    lanes, _, _ = classify(path, status, crates, root) if status in ("A", "M", "D") else (None, None, None)
    rust = (name == "Cargo.lock" or (lanes is not None and (
        path.parts[0] in crates
        or path.parts[:2] in (("vendor", "portable-pty"), ("vendor", "whisper-rs-sys")))))
    if rust:
        return own - set(RUST_WINDOWS_OFF), why
    return own, why


def with_windows(result, lanes, why):
    """Record the Windows jobs that run; drop the Windows-only lanes outside them.

    `package` builds the Windows installer and kit whenever it is planned, so
    a plan with it takes Windows runners too.
    """
    result["windows"] = {"runs": bool(lanes) or "package" in result["lanes"],
                         "lanes": [lane for lane in WINDOWS_LANES if lane in lanes], "why": why}
    result["lanes"] = [lane for lane in result["lanes"] if lane not in WINDOWS_ONLY_LANES or lane in lanes]
    for lane in set(WINDOWS_ONLY_LANES) - set(lanes):
        result["reasons"].pop(lane, None)
    return result


def pull_request_windows(result, entries, crates, root=ROOT, change=None):
    """A pull request's plan with the Windows jobs that prove the Windows paths it changes."""
    lanes, why = set(), []
    for status, name in entries:
        proved, reason = windows_lanes(status, name, crates, root, change)
        if proved:
            lanes |= proved
            why.append(f"{reason} ({', '.join(lane for lane in WINDOWS_LANES if lane in proved)})")
        elif reason:
            why.append(f"{reason} (package)")
    if why:
        return with_windows(result, lanes, why)
    return with_windows(result, set(), ["no Windows path changed; main's push run and the nightly run the Windows jobs"])


def pull_request_systems(result, entries, crates, root=ROOT, change=None):
    """A pull request's plan with its macOS and Windows jobs decided; `change`
    reads a shared Rust file's change against its Windows code."""
    return pull_request_windows(pull_request_macos(result, entries, root), entries, crates, root, change)


def every_system(result, why):
    """A plan that runs every macOS and Windows job its lanes have."""
    return with_windows(with_macos(result, True, why), set(WINDOWS_LANES), why)


# Paths named here and in READERS are the only ones narrower than "every
# lane"; a path no rule names still plans every lane. Each entry says who reads the path, and
# `scripts/tests/test_ci_plan.py` checks the claim where it can be checked.
#
# Paths no `pr.yml` lane reads: `policy` alone. Its script suite and the
# repository invariants are what reads them.
POLICY_ONLY = (
    "agents/*",
    ".gitignore", "web/.gitignore", "desktop/.gitignore", "mobile/.gitignore",
    # hide's own license and copyright notice; no build or package reads them.
    "LICENSE", "NOTICE",
    ".github/pull_request_template.md", ".github/dependabot.yml",
    # The contribution intake: forms, the approved list and the gate that reads it.
    ".github/ISSUE_TEMPLATE/*", ".github/DISCUSSION_TEMPLATE/*", ".github/APPROVED_CONTRIBUTORS",
    "scripts/tests/*",
    "scripts/run-script-tests.py",
    # Scripts only `policy`, another workflow or nobody runs.
    "scripts/check-capability-readers-off-lock.sh",
    "scripts/check-harness-ignore-anchor.sh",
    "scripts/check-core-touches-no-machine.py",
    "scripts/check-iroh-stays-behind-the-seam.py",
    "scripts/check-code-host-seam.py", "scripts/check-agent-seam.py",
    "scripts/check-timed-waits.py", "scripts/timed-waits-baseline.json",
    "scripts/check-poisoned-locks.py",
    "scripts/check-ai-prompt-language.py", "scripts/check-pr-screenshots.py",
    "scripts/check-agent-screen-rules.py", "scripts/check-device-kits-single-source.py",
    "scripts/check-agent-folders.sh", "scripts/check-docs.py",
    # The size hook reads check-docs.py at write time; the script suite tests it.
    "scripts/hooks/docs-size-cap.sh",
    # The guide splitter and its tables: run by hand, tested by the script suite.
    "scripts/split-doc.py", "scripts/split-tables/*",
    "scripts/check-retired-spellings.py",
    # What the shell, the daemon and the agent notes must keep saying, read as text.
    "scripts/check-shell-structure.py",
    # The check of a retired name in product text and the list of files that keep
    # it; `policy`'s structural step and its script suite read both, and nothing
    # else does.
    "scripts/check-*-names.py", "scripts/*-names-allowlist.json",
    # The raw-control count and its baseline: `design-contract.yml` runs the check
    # (through `check-design-contract.mjs`) and `scripts/tests/ui-parts.test.mjs` on every pull request.
    "scripts/check-ui-parts.mjs", "scripts/ui-parts-baseline.json",
    # The release checklist runs the generator by hand with Docker; no lane does. The
    # upgrade tests read the state folders it writes under `hide-core/tests/fixtures/`,
    # which plan their own crates, not the generator.
    "scripts/release_state/*",
    "scripts/check-no-workstation-identity.*", "scripts/check-worktree-removal-boundary.sh",
    "scripts/check-release-assets.mjs", "scripts/release-draft.mjs",
    "scripts/merge-order.py", "scripts/pull_requests.py", "scripts/merge-hide-cli-contract.py",
    "scripts/web-shell-measure/*",
    # The pane holder's measurement, run by hand on macOS (docs/PERFORMANCE_TESTING.md).
    "scripts/holder-perf.py",
    # The design contract's token generator and its checks:
    # `design-contract.yml` runs the checks on every pull request, and what
    # the generator writes (`web/src/tokens.css`) is committed and planned as
    # its own path.
    "scripts/gen-tokens.mjs", "scripts/check-design-contract.mjs",
    "scripts/check-web-tokens.mjs", "scripts/check-agent-logos.mjs",
)

# Paths whose readers are a known set of lanes. `web/e2e` helpers are imported
# by the desktop suites too, and `desktop/e2e` unit tests run in `windows
# check`, so neither is web-only or desktop-only.
WEB_E2E_LANES = {"checks", "web-e2e", "windows-e2e", "windows-desktop", "windows-check"}
DESKTOP_E2E_LANES = {"checks", "windows-desktop", "windows-check"}
# Desktop Vitest inputs, outside the app's explicit esbuild entry graphs:
# `checks` and `windows-check` run them. Web tests are deliberately absent:
# Tailwind's web-root scanner reads web tests as CSS inputs, so their existing
# app lanes must stay (`check-shell-structure.py` scans them too, in `policy`).
# An unregistered convention keeps its folder's existing plan.
UNIT_TEST_PATHS = (
    "desktop/src/*.test.ts", "desktop/scripts/*.test.mjs",
    "desktop/e2e/fixture-cleanup.unit.ts", "desktop/e2e/native-teardown.unit.ts",
    "desktop/e2e/windows-processes.unit.ts",
)


def is_unit_test(name):
    return any(fnmatchcase(name, pattern) for pattern in UNIT_TEST_PATHS)


# The agent journey's keyless lane runs its code on the compiled stand-ins
# (`agent-journey.yml`); the stand-ins' sources are also the e2e's.
JOURNEY_LANES = {"agent-journey"}
# The pinned agent CLIs and their installer: a pin moves in the pull request
# that installs it on every system (contracts/README.md, Agent CLI pins).
AGENT_CLI_LANES = {"agent-clis"}
# The holder restart lane reads the pins, their installer, the fake model and
# the journey helpers that point each CLI at it, and the xterm it draws on.
HOLDER_RESTART_LANES = {"holder-restart"}
# Files inside a crate the journey runs as its own tools: Hide's conversation
# reader, its Project Memory card writer, the composer judge and Codex's
# app-server stand-in.
JOURNEY_CRATE_FILES = ("hide-session/examples/journey_conversation.rs", "hide-memory/examples/journey_memory.rs",
                       "hide-agent-adapter/examples/journey_composer.rs",
                       "hide-agent-hooks/tests/fixtures/fake-codex.py")
# The product code the journey's cells judge: what a crate builds into the
# programs the journey runs (`hided`, `hide`, the hooks and the examples
# above), which every workspace crate reaches. A Memory, guidance, spawn,
# letter, sleep or conversation change breaks a cell here before the nightly
# canary blames an agent release for it (with-hide/hide-private#358, from
# #1816). A crate's tests, test modules and other examples build into none
# of those programs.
JOURNEY_PRODUCT_FILES = ("Cargo.toml", "build.rs")


def is_journey_product(path):
    """True for a crate path that builds into the programs the journey runs."""
    parts = path.parts
    if len(parts) == 2:
        return parts[1] in JOURNEY_PRODUCT_FILES
    return (len(parts) > 2 and parts[1] == "src" and "tests" not in parts[2:-1]
            and path.stem != "tests" and not path.stem.endswith("_tests"))


# The agents whose real CLI a pull request runs on the journey's fake model, on
# all three systems (`agent-journey-fake`): the stand-ins above imitate Claude
# Code and Codex alone, so a change to an agent's own facts went green with no
# run of its CLI (#4503 changed every agent's), and the nightly was the first
# to say. An agent is touched by its definition file, its row of the CLI pins,
# and a file of its hooks, its kit or its session reader, which is named for
# it; what every agent shares in `hide-agent-adapter` touches them all. What
# they share elsewhere runs none: it would double the pull requests that run
# every agent on the shared macOS runners (docs/verifying/journey-modes.md,
# The CI lanes, has the replay).
AGENT_DEFINITIONS = "hide-agent-adapter/agents/*.toml"
AGENT_PINS = "contracts/agent-clis.json"
AGENT_CONTRACT = "contracts/agent-journey.json"
AGENTS_SHARED_CRATE = "hide-agent-adapter"
AGENT_CODE_CRATES = ("hide-agent-hooks", "hide-kit", "hide-session")
# The files, there and elsewhere, that are for an agent their name does not
# say, by its id.
AGENT_FILES = (
    # Grok's hook events, beside the retired Cursor's.
    ("hide-agent-hooks/src/basic.rs", ("grok",)),
    # omp loads Pi's extension and keeps Pi's session records.
    ("hide-agent-hooks/src/pi_extension*", ("omp",)),
    ("hide-session/src/pi.rs", ("omp",)),
    ("hide-session/src/thread/pi.rs", ("omp",)),
    # The read of a session database: agy's index, Hermes's and OpenCode's.
    ("hide-session/src/sqlite.rs", ("antigravity", "hermes", "opencode")),
    # A session kept as rows of a database, and one process that runs every
    # conversation: Hermes's and OpenCode's.
    ("hide-session/src/rows.rs", ("hermes", "opencode")),
    ("hide-host/src/shared_process*", ("hermes", "opencode")),
    # Hermes alone keeps its plugins in a list of its settings and is counted
    # from its hook's words.
    ("hide-agent-hooks/src/yaml_list.rs", ("hermes",)),
    ("hide-session/src/usage/kept.rs", ("hermes",)),
    ("hide-session/src/pasted.rs", ("claude-code",)),
)
# The reader of the agents whose definition file proves a session by its own
# file (`[session] native_proof`).
AGENT_NATIVE_PROOF = "hide-session/src/native_file.rs"


def read_agents(root):
    """Each journey agent by its id: the names its definition file gives it,
    as a source file's name spells them, whether it proves a session by its
    own file, and its row's name in the pin table, as the contract has it."""
    pins = {row["id"]: row["agent_cli"] for row in json.loads((root / AGENT_CONTRACT).read_text(encoding="utf-8"))}
    agents = {}
    for path in sorted(root.glob(AGENT_DEFINITIONS)):
        definition = tomllib.loads(path.read_text(encoding="utf-8"))
        if definition["id"] in pins:
            spelled = {definition["id"], *definition["executables"], *definition.get("aliases", [])}
            agents[definition["id"]] = {
                "names": {name.replace("-", "_") for name in spelled}, "pin": pins[definition["id"]],
                "native_proof": definition.get("session", {}).get("native_proof", False)}
    return agents


def pins_moved(before, after):
    """The CLIs whose row the two texts of the pin table give differently."""
    old, new = (json.loads(text)["clis"] if text else {} for text in (before, after))
    return {kind for kind in {*old, *new} if old.get(kind) != new.get(kind)}


def journey_agents(entries, change, root=ROOT):
    """The journey agents the changed paths touch, each with why."""
    agents, touched = None, {}
    for _, name in entries:
        path = PurePosixPath(name)
        definition = fnmatchcase(name, AGENT_DEFINITIONS)
        code = is_journey_product(path) and (
            path.parts[0] in (AGENTS_SHARED_CRATE, *AGENT_CODE_CRATES)
            or any(fnmatchcase(name, pattern) for pattern, _ in AGENT_FILES))
        if not (definition or code or name == AGENT_PINS):
            continue
        agents = read_agents(root) if agents is None else agents
        if definition:
            # A definition file is named by its agent's id.
            found = {path.stem} & set(agents)
        elif name == AGENT_PINS:
            moved = pins_moved(change.text("old", name), change.text("new", name))
            found = {agent for agent, facts in agents.items() if facts["pin"] in moved}
        elif path.parts[0] == AGENTS_SHARED_CRATE:
            found = set(agents)
        elif name == AGENT_NATIVE_PROOF:
            found = {agent for agent, facts in agents.items() if facts["native_proof"]}
        else:
            words = [f"_{PurePosixPath(part).stem}_" for part in path.parts[2:]]
            found = {agent for agent, facts in agents.items()
                     if any(f"_{one}_" in word for one in facts["names"] for word in words)}
            found.update(agent for pattern, listed in AGENT_FILES if fnmatchcase(name, pattern) for agent in listed)
        for agent in found:
            touched.setdefault(agent, []).append(name)
    return {agent: touched[agent] for agent in agents or () if agent in touched}


def with_journey_agents(result, agents):
    """Plan the fake model lane for `agents`, or leave it out when there are none."""
    result["journey_agents"] = list(agents)
    if agents:
        result["lanes"] = [lane for lane in LANES if lane in {*result["lanes"], JOURNEY_FAKE_LANE}]
        result["reasons"][JOURNEY_FAKE_LANE] = [f"{agent}: {', '.join(names)}" for agent, names in agents.items()]
    return result


# The live check's code, which the journey runs; its unit tests are `policy`'s.
LIVE_CHECK_LANES = JOURNEY_LANES
# Script tests that also run on another system than `policy`'s Linux, in
# these lanes: `agent-journey.yml` runs the live check's Windows forms on Windows.
SYSTEM_TESTS = (
    ("scripts/tests/test_agent_live_windows.py", JOURNEY_LANES),
)
# The user docs lane: `scripts/docs/check-all.mjs` over `site/`, the live parts it
# frames and the `hide` this checkout builds (docs/TESTING.md, The user docs).
DOCS_LANES = {"docs"}
# The files that own the help the CLI reference reads (scripts/docs/cli-reference.mjs): the first
# screen and each listed topic's `hide <topic> --help`, the topic's usage (`TOPICS` in
# hided/src/cli.rs and the command modules it names). A command added in any of them needs its
# note in the same pull request. The
# test `help_text_owners_are_the_files_the_topics_name` keeps this list equal to what `TOPICS` names.
HELP_SOURCES = (
    "hided/src/cli.rs",
    "hided/src/agent_cli.rs",
    "hided/src/ps_cli.rs",
    "hided/src/pane_cli.rs",
    "hided/src/delivery_cli.rs",
    "hided/src/wait_cli.rs",
    "hided/src/mission_cli.rs",
    "hided/src/plan_cli.rs",
    "hided/src/todo_cli.rs",
    "hided/src/automation_cli.rs",
    "hided/src/session_cli.rs",
    "hided/src/thread_cli.rs",
    "hided/src/app_cli.rs",
    "hided/src/device_cli.rs",
    "hided/src/phone_cli.rs",
    "hided/src/access_cli.rs",
    "hided/src/store_cli.rs",
    "hided/src/guide.rs",
    "hided/src/issue_cli.rs",
)
NAMED_LANES = (
    ("web/e2e/worker-owned.ts", WEB_E2E_LANES | {"relay-protocol"}),
    ("scripts/build-relay-wasm.sh", {"relay-protocol"}),
    ("scripts/check-relay-protocol.sh", {"relay-protocol"}),
    # The repeat lane's selection and budget, which the plan job also imports,
    # and the Rust module scanner it reads a crate's test modules with.
    ("scripts/ci-repeat.py", {"repeat"}),
    ("scripts/rust_scan.py", {"repeat"}),
    # The lines of each test of a spec, which the repeat lane's count reads to
    # leave out a known flaky test whose own lines did not change, and its
    # unit test, which the web package's Vitest runs in `checks`.
    ("web/scripts/e2e-test-lines.mjs", {"repeat", "checks"}),
    ("web/scripts/e2e-test-lines.test.mjs", {"checks"}),
    # The vt lane's own scripts; `prepare-vt-inputs.py`, which every Rust lane
    # runs through `verify-cargo.sh`, plans every lane.
    ("scripts/check-vt-build-refusals.sh", {"vt"}),
    ("scripts/agent_live_check/*", LIVE_CHECK_LANES | HOLDER_RESTART_LANES),
    ("web/e2e/shims/claude-shim.c", WEB_E2E_LANES | JOURNEY_LANES),
    ("web/e2e/shims/live-check.h", WEB_E2E_LANES | JOURNEY_LANES),
    # The journey's controller builds the desktop e2e's spawn provider.
    ("web/e2e/shims/spawn-provider.c", WEB_E2E_LANES | JOURNEY_LANES),
    # The pin table's reader, which the installer imports too.
    ("scripts/agent_journey/clis.py", JOURNEY_LANES | AGENT_CLI_LANES | {"agy-contract"} | HOLDER_RESTART_LANES),
    ("scripts/agent_journey/fake_lane.py", JOURNEY_LANES | HOLDER_RESTART_LANES),
    ("scripts/agent_journey/fake_model.py", JOURNEY_LANES | HOLDER_RESTART_LANES),
    ("scripts/agent_journey/fake_private.py", JOURNEY_LANES | HOLDER_RESTART_LANES),
    ("scripts/agent_journey/ci.py", JOURNEY_LANES | HOLDER_RESTART_LANES),
    ("scripts/agent_journey/local.py", JOURNEY_LANES | HOLDER_RESTART_LANES),
    # The pinned Windows ConPTY runtime a holder runs on: the vt lane's
    # Windows tests, the restart lane's Windows cells and the Windows e2e
    # lane's own-engine job fetch it, and the package carries it beside the
    # holder.
    ("contracts/conpty.json", {"vt", "package", "windows-e2e"} | HOLDER_RESTART_LANES),
    ("scripts/fetch-conpty.py", {"vt", "package", "windows-e2e"} | HOLDER_RESTART_LANES),
    ("scripts/holder-restart-check.py", HOLDER_RESTART_LANES),
    ("scripts/holder_owned.py", HOLDER_RESTART_LANES),
    ("scripts/holder-restart-spawn.mjs", HOLDER_RESTART_LANES),
    # Asked of the installed Hermes by the installer alone.
    ("scripts/agent_journey/hermes_words.py", JOURNEY_LANES | AGENT_CLI_LANES),
    ("scripts/agent_journey/opencode_words.py", JOURNEY_LANES | AGENT_CLI_LANES),
    ("scripts/agent_journey/*", JOURNEY_LANES),
    ("scripts/agent-journey-check.py", JOURNEY_LANES),
    ("scripts/agent-journey-lane.py", JOURNEY_LANES),
    # The installer finds each declared full-access flag in its CLI's help,
    # and the holder restart lane reads the agent table.
    ("contracts/agent-journey.json", JOURNEY_LANES | AGENT_CLI_LANES | HOLDER_RESTART_LANES),
    ("web/e2e/*", WEB_E2E_LANES),
    ("desktop/e2e/*", DESKTOP_E2E_LANES),
    # The iOS app host's package (`mobile/package.json` stays out: a dependency
    # change reaches the lock and every lane). Its unit suite (`verify-web.sh mobile
    # test`, the `checks` lane) runs vitest over `mobile/scripts/*.test.mjs`, which read
    # the scripts, the release inputs, the Xcode project and Swift sources
    # (`release.test.mjs`, `check-versions.mjs`), the Capacitor config, and the real store text
    # (`check-store-text.test.mjs`). Nothing else reads them: the Android lane builds
    # `mobile/android` alone, and the iOS app is built on the Mac mini, not in CI.
    ("mobile/scripts/*", {"checks"}),
    ("mobile/ios/*", {"checks"}),
    ("mobile/store/*", {"checks"}),
    ("mobile/release-env.json", {"checks"}),
    ("mobile/release-expect.json", {"checks"}),
    ("mobile/release.env.example", {"checks"}),
    ("mobile/android-release-env.json", {"checks"}),
    ("mobile/android-release-expect.json", {"checks"}),
    ("mobile/android-release.env.example", {"checks"}),
    ("mobile/capacitor.config.json", {"checks"}),
    ("mobile/retained-bundles.json", {"checks"}),
    # The user docs' scripts and the build of the live parts they frame; the parts
    # import the web shell's own components, which is why a `web/src` change plans `docs` too.
    ("scripts/docs/*", DOCS_LANES),
    ("web/docs-embed.html", DOCS_LANES),
    ("web/docs-embed.config.ts", DOCS_LANES),
    ("web/playwright.config.ts", {"checks", "web-e2e", "windows-e2e"}),
    ("desktop/playwright.config.ts", DESKTOP_E2E_LANES),
    ("desktop/vitest.config.ts", DESKTOP_E2E_LANES),
    # `web` and `desktop` lint share the e2e rules and the size check.
    ("web/eslint.config.js", {"checks"}),
    ("web/eslint.e2e.mjs", {"checks"}),
    ("web/eslint-rules/*", {"checks"}),
    ("web/scripts/check-e2e-test-size.mjs", {"checks"}),
    ("web/scripts/gen-types.mjs", {"checks", "web-e2e"}),
    ("web/scripts/gen-types.test.mjs", {"checks"}),
    # `vite build` in `checks` and in the web and desktop e2e builds (Linux,
    # Windows, macOS), and its `test` block is vitest's in `checks` and
    # `windows check`.
    ("web/vite.config.ts", {"checks", "web-e2e", "windows-e2e", "windows-desktop", "windows-check"}),
    ("desktop/eslint.config.mjs", {"checks"}),
    ("desktop/eslint.globals.mjs", {"checks"}),
    # `build.mjs` is the e2e's build; `package.mjs` and `smoke-package.mjs` run
    # in the `package` lane, which PACKAGE_PATHS plans for this folder.
    ("desktop/scripts/build.mjs", {"checks", "windows-desktop"}),
    ("desktop/scripts/package.mjs", {"checks"}),
    ("desktop/scripts/smoke-package.mjs", {"checks"}),
    # The packager imports these helpers; package covers their native effects.
    ("desktop/scripts/app-identity.mjs", {"checks"}),
    ("desktop/scripts/build-identity.mjs", {"checks"}),
    ("desktop/scripts/device-helpers.mjs", {"checks"}),
    ("desktop/scripts/fuses.mjs", {"checks", "windows-desktop"}),
    ("desktop/scripts/fuses.d.mts", {"checks", "windows-desktop"}),
    ("desktop/scripts/installers.mjs", {"checks"}),
    # Bundled into the desktop host, whose updater checks an update with it; the packaged update test signs its feed with it.
    ("scripts/update-signature.*", {"checks", "windows-desktop"}),
    ("desktop/scripts/macos-signing.mjs", {"checks"}),
    ("desktop/scripts/release-binaries.mjs", {"checks"}),
    ("desktop/scripts/smoke-windows-installer.mjs", {"checks"}),
    # The agy contract installs the pinned agy with the same script.
    ("contracts/agent-clis.json", {"agy-contract"} | AGENT_CLI_LANES | HOLDER_RESTART_LANES),
    ("scripts/install-agent-clis.py", {"agy-contract"} | AGENT_CLI_LANES | HOLDER_RESTART_LANES),
)


def named_lanes(path):
    """The lanes a named path needs, or None when no rule names it."""
    name = path.as_posix()
    for pattern, lanes in SYSTEM_TESTS:
        if fnmatchcase(name, pattern):
            return set(lanes), f"script test that also runs on another system: {name}"
    if any(fnmatchcase(name, pattern) for pattern in POLICY_ONLY):
        return set(), f"named path, no lane reads it: {name}"
    # Documentation below a folder no rule claims (a crate's own README is
    # claimed by its crate, which may include it in a doc test).
    if path.suffix == ".md":
        return set(), f"documentation: {name}"
    for pattern, lanes in NAMED_LANES:
        if fnmatchcase(name, pattern):
            return set(lanes), f"named path read by a known set of lanes: {name}"
    return None


def cargo_crates(root=ROOT):
    """Each workspace crate's directory, mapped to the crates that consume it.

    `targets` carries the crate's `lib`, `main` and `bin` source targets, the
    way `cargo metadata` names them, which `scripts/ci-repeat.py` reads to
    select the tests a changed `src` file declares.
    """
    raw = subprocess.check_output(
        ["bash", "scripts/verify-cargo.sh", "metadata", "--format-version", "1", "--no-deps"],
        cwd=root,
        stderr=subprocess.PIPE,
    )
    metadata = json.loads(raw)
    workspace = PurePosixPath(Path(metadata["workspace_root"]).as_posix())
    directory = {}
    targets = {}
    for package in metadata["packages"]:
        manifest = PurePosixPath(Path(package["manifest_path"]).as_posix())
        directory[package["name"]] = manifest.parent.relative_to(workspace).as_posix()
        targets[package["name"]] = [
            ("lib" if "lib" in target["kind"] else "bin", target["src_path"])
            for target in package["targets"]
            if "lib" in target["kind"] or "bin" in target["kind"]
        ]
    consumers = {name: set() for name in directory}
    for package in metadata["packages"]:
        for dependency in package["dependencies"]:
            # Normal, build and dev edges alike: a dev-dependency's tests run
            # against the changed crate too.
            if dependency.get("path") and dependency["name"] in directory:
                consumers[dependency["name"]].add(package["name"])
    return {directory[name]: {"name": name, "consumers": consumers[name], "targets": targets[name]}
            for name in directory}


def reverse_closure(crates, start):
    """The crate named `start` and every crate that depends on it, transitively."""
    by_name = {crate["name"]: crate for crate in crates.values()}
    seen, pending = {start}, [start]
    while pending:
        for consumer in by_name[pending.pop()]["consumers"]:
            if consumer not in seen:
                seen.add(consumer)
                pending.append(consumer)
    return seen


def is_docs(path):
    parts = path.parts
    if parts[0] == "docs":
        return True
    if path.name in ("AGENTS.md", "CLAUDE.md"):
        return True
    return len(parts) == 1 and path.suffix == ".md"


def classify(path, status, crates, root):
    """The lanes one changed path needs, a reason, and the Rust packages it reaches.

    None for the lanes means the path needs every lane.
    """
    parts = path.parts
    if status not in ("A", "M", "D"):
        return None, f"{status} change: {path}", set()
    if any(fnmatchcase(path.as_posix(), pattern) for pattern in ALL_LANE_PATHS):
        return None, f"CI definition: {path}", set()
    if is_docs(path):
        return set(), f"documentation: {path}", set()
    if parts[0] == "design":
        # design-contract.yml checks the library; no pr.yml lane reads it.
        return set(), f"design library: {path}", set()
    if parts[0] == "site":
        # The Windows CLI install script and its test run in `windows-check`
        # besides the site's `docs` lane.
        if path.as_posix() in ("site/public/cli.ps1", "site/tests/cli-install.test.mjs"):
            return set(DOCS_LANES) | {"windows-check"}, f"site Windows CLI installer: {path}", set()
        # One Astro project: the landing page in `public/` and the user docs, built by `docs`.
        return set(DOCS_LANES), f"site: {path}", set()
    if is_unit_test(path.as_posix()):
        return {"checks", "windows-check"}, f"registered desktop unit test: {path}", set()
    crate = crates.get(parts[0])
    if parts[:2] == ("vendor", "portable-pty"):
        # The root manifest patches it in for the holder, its one user.
        crate = crates.get("hide-holder")
    if parts[:2] == ("vendor", "whisper-rs-sys"):
        # The root manifest patches it in for hide-voice, its one user.
        crate = crates.get("hide-voice")
    if path.as_posix() == DEVICE_KIT_CONTRACT:
        crate = crates.get("hide-node")
    if path.as_posix() == PEER_LINK_CONTRACT:
        crate = crates.get("hide-peer-protocol")
    if path.as_posix() == APP_IDENTITY_CONTRACT:
        crate = crates.get("hide-kit")
    if crate is not None:
        packages = reverse_closure(crates, crate["name"])
        # Every crate compiles into the Windows workspace `windows check` builds.
        lanes = {"rust", "windows-check"}
        # The web suite drives hided, so a crate it links reaches it; the
        # desktop suite drives it too, and main's full run runs that one. The
        # suite's own-engine job runs each pane in the holder beside hided,
        # which hided does not link, so a crate the holder links reaches it too.
        if packages & {"hided", "hide-holder"}:
            lanes.add("web-e2e")
        if packages & MAILBOX_CRATES:
            lanes.add("remote-mailbox")
        if crate["name"] in ARM_DEVICE_CRATES or path.as_posix() in ARM_DEVICE_FILES:
            lanes.add("remote-mailbox-arm")
        if crate["name"] in WSL_CRATES or path.as_posix() in WSL_CRATE_FILES:
            lanes.add("windows-wsl")
        # The topics' help lists the commands the CLI reference holds a note for.
        if path.as_posix() in HELP_SOURCES:
            lanes.update(DOCS_LANES)
        if crate["name"] in OS_CRATES:
            lanes.update(OS_LANES)
        if crate["name"] in AGY_CRATES:
            lanes.add("agy-contract")
        if crate["name"] in VT_CRATES or path.as_posix() in VT_CRATE_FILES:
            lanes.update({"vt", "holder-restart"})
        if crate["name"] in ("hide-relay-protocol", "hide-relay"):
            lanes.add("relay-protocol")
        if any(fnmatchcase(path.as_posix(), pattern) for pattern in HOLDER_NODE_FILES):
            lanes.add("holder-restart")
        # The device kit contract is compiled into hide-node's code, the
        # peer link contract into hide-peer-protocol's and the app identity
        # contract into hide-kit's.
        if (path.as_posix() in JOURNEY_CRATE_FILES or is_journey_product(path)
                or path.as_posix() in (DEVICE_KIT_CONTRACT, PEER_LINK_CONTRACT, APP_IDENTITY_CONTRACT)):
            lanes.update(JOURNEY_LANES)
        return lanes, f"crate {crate['name']}: {path}", packages
    if parts[0] == "web" and len(parts) > 1:
        if parts[1] == "e2e" and len(parts) == 3 and path.name.endswith(".spec.ts"):
            lanes = {"checks", "web-e2e"}
            spec = root / path
            # A deleted spec cannot be read; keep the platform lanes for it.
            if status == "D" or "@platform" in spec.read_text(encoding="utf-8"):
                lanes.add("windows-e2e")
            return lanes, f"web e2e spec: {path}", set()
        if parts[1:3] == ("public", "m"):
            # The phone app's static sources: only its own build reads them
            # (`web/scripts/build-phone.mjs`), and the desktop app never does.
            return {"checks", "web-e2e"}, f"phone app sources: {path}", set()
        # `web/test/` holds what the unit tests share: the gallery imports it, and
        # Tailwind's web-root scan reads it, as they do `web/src`.
        if parts[1] in ("src", "public", "test") or path.as_posix() == "web/index.html":
            lanes = {"checks", "web-e2e"}
            # The user docs build their live parts from the shell's own components; a unit
            # test is not among them.
            if not re.search(r"\.test\.tsx?$", path.name):
                lanes.add("docs")
            if path.as_posix() in SHARED_WEB:
                lanes.update(SHARED_WEB_LANES)
                return lanes, f"web shared with the desktop host: {path}", set()
            return lanes, f"web shell: {path}", set()
    if parts[:2] == ("mobile", "android") and len(parts) > 2:
        # The Android app host's Gradle project: its JVM tests and debug build, and
        # `checks`, whose mobile unit test reads its plugin and library lists
        # (`mobile/scripts/check-versions.mjs`). The rest of `mobile/` is named in `NAMED_LANES`.
        return {"android", "checks"}, f"Android app host: {path}", set()
    if parts[0] == "desktop" and len(parts) > 1:
        if parts[1] == "e2e" and len(parts) == 3 and path.name.endswith(".spec.ts"):
            lanes = {"checks"}
            spec = root / path
            # A deleted spec cannot be read; keep the Windows lane for it.
            if status == "D" or "@platform" in spec.read_text(encoding="utf-8"):
                lanes.add("windows-desktop")
            return lanes, f"desktop e2e spec: {path}", set()
        if parts[1] in ("src", "static"):
            lanes = {"checks", "windows-desktop"}
            if parts[1:3] == ("src", "main"):
                # The main process owns paths, child processes and the daemon
                # start; its unit suite runs on Windows in `windows check`.
                lanes.add("windows-check")
            return lanes, f"desktop host: {path}", set()
    named = named_lanes(path)
    if named is not None:
        return named[0], named[1], set()
    if reader_entries(path.as_posix()):
        # `select` adds the readers' lanes and crates.
        return set(), f"read by a known set of readers: {path}", set()
    # `pr.yml`, the scripts the lanes call, the contracts, lockfiles,
    # toolchain and package configuration, and any path no rule above, in
    # `named_lanes` or in READERS names: every lane. `Cargo.lock` is among
    # them: every member but two depends on `workspace-hack`, which holds
    # nearly every third-party crate, so a lock change reaches every crate.
    return None, f"shared or unclassified: {path}", set()


def select(entries, crates, root=ROOT, full_reason=None):
    """The plan for a list of (status, path) entries from `git diff --name-status`."""
    reasons = {lane: [] for lane in LANES}
    packages = set()
    full = []
    crate_dirs = {directory: crate["name"] for directory, crate in crates.items()}
    targets = {directory: crate["targets"] for directory, crate in crates.items() if crate.get("targets")}
    repeat = ci_repeat.select(entries, crate_dirs, targets)
    all_lanes = any(fnmatchcase(name, pattern) for _, name in entries for pattern in ALL_LANE_PATHS)
    if full_reason:
        full.append(full_reason)
    elif not entries:
        full.append("the comparison listed no changed path")
    for status, name in entries:
        path = PurePosixPath(name)
        if not name or path.is_absolute() or ".." in path.parts:
            raise ValueError(f"invalid changed path: {name!r}")
        covered = macos_lanes(name)
        if "package" in covered:
            reasons["package"].append(f"package input: {name}")
        lanes, reason, reached = classify(path, status, crates, root)
        if lanes is None:
            full.append(reason)
            continue
        lanes |= covered
        for _, extra_lanes, extra_packages in reader_entries(name):
            lanes |= extra_lanes
            reached = reached | extra_packages
        packages |= reached
        reasons["policy"].append(reason)
        for lane in lanes:
            reasons[lane].append(reason)
        if any(ci_repeat.select([(status, name)], crate_dirs, targets).values()):
            reasons["repeat"].append(f"changed test: {name}")
    if full:
        # Preserve main/nightly defaults; a PR editing CI exercises everything.
        for lane in PATH_LANES if all_lanes else FULL_LANES:
            reasons[lane] = list(full)
        packages = {crate["name"] for crate in crates.values()}
        if full_reason or not entries:
            # A push to main, the nightly and a comparison that could not be
            # listed (each a `full_reason`) have no diff of a pull request's
            # own to name the tests it changed, so `repeat` is not one of
            # their lanes. A pull request
            # whose diff plans every lane still names its changed tests, and
            # they are repeated as on any other pull request.
            reasons["repeat"] = []
    planned = [lane for lane in LANES if reasons[lane]]
    return {
        "full": bool(full),
        "lanes": planned,
        "rust_packages": sorted(packages) if reasons["rust"] else [],
        "reasons": {lane: reasons[lane] for lane in planned},
        # What the `repeat` lane runs; a plan of that lane for a CI definition
        # or the script itself, with no changed test, runs nothing.
        "repeat": repeat,
        "deny": any(name in DENY_PATHS for _, name in entries),
    }


def reads_no_lane(status, name, crates, root=ROOT):
    """True when no lane but `policy` reads the changed path."""
    if status not in ("A", "M", "D") or any(fnmatchcase(name, pattern) for pattern in PACKAGE_PATHS) or reader_entries(name):
        return False
    # The status decides only whether a spec is read for its tag, never
    # whether a path has a lane, so the answer comes from the name alone.
    lanes, _, _ = classify(PurePosixPath(name), "D", crates, root)
    return lanes == set() and not macos_lanes(name)


def changed_entries(base, head, root=ROOT):
    raw = subprocess.check_output(
        ["git", "diff", "--name-status", "-z", "--no-renames", base, head], cwd=root, stderr=subprocess.PIPE
    )
    fields = raw.decode("utf-8").split("\0")
    if fields[-1] != "" or len(fields[:-1]) % 2:
        raise ValueError("malformed diff output")
    return list(zip(fields[:-1:2], fields[1:-1:2]))


# The workflow whose green runs a pull request may reuse, and the artifact
# each of its pull request runs keeps the plan record in.
WORKFLOW = "pr.yml"
RECORD_ARTIFACT = "ci-plan"
RECORD_FILE = "ci-plan.json"
RECORD_VERSION = 1
COMMIT = re.compile(r"[0-9a-f]{40}")


class NotReused(Exception):
    """Why the last green run does not stand for this one; the plan stays as it is."""


def error_detail(error):
    if isinstance(error, subprocess.CalledProcessError):
        stderr = error.stderr if isinstance(error.stderr, str) else (error.stderr or b"").decode(errors="replace")
        return stderr.strip() or str(error)
    return str(error)


def listing(names, shown=5):
    return ", ".join(names[:shown]) + (f" (+{len(names) - shown} more)" if len(names) > shown else "")


def call_gh(*args):
    try:
        # gh speaks UTF-8; without a named encoding a Windows runner reads it as cp1252.
        done = subprocess.run(["gh", *args], capture_output=True, encoding="utf-8")
    except OSError as error:
        raise NotReused(f"gh could not run: {error}") from error
    if done.returncode != 0:
        raise NotReused(f"`gh {args[0]} {args[1]}` failed: {done.stderr.strip()}")
    return done.stdout


def verified_commits(record, number, run):
    """What a green run's plan record says its lanes checked: a run, a main and a head."""
    if not isinstance(record, dict) or record.get("version") != RECORD_VERSION:
        raise NotReused(f"run {run['id']} kept a plan record this plan cannot read")
    if record.get("pr") != number or record.get("head") != run["head_sha"]:
        raise NotReused(f"run {run['id']}'s plan record is not for this pull request's head {run['head_sha']}")
    verified = record.get("verified")
    if (not isinstance(verified, dict) or type(verified.get("run")) is not int
            or not all(isinstance(verified.get(key), str) and COMMIT.fullmatch(verified[key]) for key in ("base", "head"))):
        raise NotReused(f"run {run['id']} recorded no commits its lanes checked")
    return {"run": verified["run"], "base": verified["base"], "head": verified["head"]}


def last_green_run(repo, number, head_repo, head_ref, run_id, gh=call_gh):
    """The commits the lanes of this pull request's latest green run checked.

    A run that reused an earlier one recorded that run's commits, so the
    answer always names a run whose lanes ran.
    """
    if not head_repo:
        raise NotReused("the pull request's head repository is gone")
    runs = json.loads(gh(
        "api", "-X", "GET", f"repos/{repo}/actions/workflows/{WORKFLOW}/runs",
        "-f", "event=pull_request", "-f", "status=success", "-f", f"branch={head_ref}", "-F", "per_page=100",
    ))["workflow_runs"]
    # Another fork's branch of the same name is not this pull request.
    runs = [run for run in runs if run["id"] != run_id and (run.get("head_repository") or {}).get("full_name") == head_repo]
    if not runs:
        raise NotReused("this pull request has no earlier green run")
    run = max(runs, key=lambda run: (run["created_at"], run["id"]))
    with tempfile.TemporaryDirectory() as directory:
        gh("run", "download", str(run["id"]), "--repo", repo, "--name", RECORD_ARTIFACT, "--dir", directory)
        record = json.loads((Path(directory) / RECORD_FILE).read_text(encoding="utf-8"))
    # The head this run checked (its `policy` among the checks), beside the
    # commits its lanes checked, which an earlier run may have checked.
    return {**verified_commits(record, number, run), "pr_head": run["head_sha"], "run_id": run["id"]}


def fetch_history(root, *commits):
    """Make the commits and their history readable: a pull request's checkout is two commits deep."""
    shallow = subprocess.check_output(
        ["git", "rev-parse", "--is-shallow-repository"], cwd=root, text=True, stderr=subprocess.PIPE
    ).strip() == "true"
    missing = [
        commit for commit in commits
        if subprocess.run(["git", "cat-file", "-e", f"{commit}^{{commit}}"], cwd=root, capture_output=True).returncode
    ]
    if shallow or missing:
        # Commits and trees only, about 9 MB for main's whole history;
        # `merge-tree` fetches the few file contents it has to merge.
        subprocess.check_output(
            ["git", "fetch", "--quiet", "--no-tags", "--filter=blob:none", *(["--unshallow"] if shallow else []),
             "origin", *commits],
            cwd=root, stderr=subprocess.PIPE,
        )


def still_stands(verified, base, head, entries, crates, root=ROOT):
    """Why the run stands and the unit-test delta to recheck, or NotReused.

    It stands when the pull request adds to main what that run's head added,
    but for policy paths and registered desktop unit tests, and main has changed none of the
    paths the pull request changes that a lane reads since that run's main.
    """
    run, old_base, old_head = verified["run"], verified["base"], verified["head"]
    fetch_history(root, old_base, old_head)
    # The checked head merged into main as it is now. A conflict leaves its
    # markers in the tree, so a path resolved differently since differs here.
    merged = subprocess.run(
        ["git", "merge-tree", "--write-tree", "--no-messages", base, old_head], cwd=root, capture_output=True, text=True
    )
    if merged.returncode not in (0, 1) or not merged.stdout.split():
        raise NotReused(f"`git merge-tree` failed: {merged.stderr.strip()}")
    delta = [(status, name) for status, name in changed_entries(merged.stdout.split()[0], head, root)
             if not reads_no_lane(status, name, crates, root)]
    changed = [name for status, name in delta if status not in ("A", "M", "D") or not is_unit_test(name)]
    if changed:
        raise NotReused(f"since run {run} the pull request changed {listing(changed)}, which a lane reads")
    main_changed = {name for _, name in changed_entries(old_base, base, root)}
    overlap = [name for status, name in entries if name in main_changed and not reads_no_lane(status, name, crates, root)]
    if overlap:
        raise NotReused(f"since run {run} main changed {listing(overlap)}, which the pull request changes too")
    why = (f"run {run} checked head {old_head[:9]} on main {old_base[:9]}; since then the pull request changed only "
           "policy paths or registered desktop unit tests, and main none of the paths it changes that a lane reads")
    return why, delta


def plan(event, base, head, root=ROOT, crates=None, draft=False, last_green=None, nightly_agent_checks=False,
         body_edit=False, branch_commit=False):
    """The lanes for base..head. `last_green` answers the commits of the pull
    request's latest green run, or raises; None skips the reuse check.
    `body_edit` is a run started by an edit of the pull request's body.
    `branch_commit` is the agent pins job's dispatch on its pull request's
    branch (agent-pins.yml), whose pull request run GitHub holds for approval: the
    branch is one commit on the base the pull request goes into, so that
    commit's change is the pull request's and plans as one does."""
    if nightly_agent_checks:
        if event not in ("schedule", "workflow_dispatch"):
            raise ValueError("only nightly's scheduled or dispatched call can own the agent checks")
        # The caller runs agy on all systems and the journey's stand-ins,
        # Windows forms and fake model. Keep their failures in nightly's
        # own jobs; verify requires these two internal jobs to skip.
        result = plan(event, base, head, root, crates, draft, last_green)
        owned = {"agy-contract", "agent-journey"}
        result["lanes"] = [lane for lane in result["lanes"] if lane not in owned]
        for lane in owned:
            result["reasons"].pop(lane, None)
        return result
    if event == "merge_group":
        why = "merge group: the checks two changes that each passed can fail together"
        result = {"full": False, "lanes": list(MERGE_GROUP_LANES), "rust_packages": [],
                  "reasons": {lane: [why] for lane in MERGE_GROUP_LANES}}
        return with_windows(with_macos(result, False, ["merge group: no macOS job"]), set(), ["merge group: no Windows job"])
    if draft:
        # A draft is not a merge candidate: no lane runs, `aggregate` fails
        # `verify` for it, and marking the pull request ready for review
        # starts the run that plans lanes.
        return {"full": False, "lanes": [], "rust_packages": [], "reasons": {}, "draft": True,
                "macos": {"runs": False, "why": ["draft"]}, "windows": {"runs": False, "lanes": [], "why": ["draft"]}}
    if crates is None:
        try:
            crates = cargo_crates(root)
        except (subprocess.CalledProcessError, ValueError, KeyError) as error:
            # Without the crate graph no Rust change can be narrowed; the full
            # Rust lane runs the whole workspace and needs no package list.
            reason = f"crate graph unavailable: {error}"
            return every_system(select([], {}, root, reason), [reason])
    if event != "pull_request" and not branch_commit:
        result = select([], crates, root, f"{event}: every lane runs on main")
        result["deny"] = event != "push"
        return every_system(result, [f"{event}: every macOS and Windows job runs"])
    try:
        # A pull request's checkout is the merge commit GitHub made; anything
        # else would compare against a parent that is not the base.
        parents = subprocess.check_output(
            ["git", "rev-list", "--parents", "-n", "1", head], cwd=root, text=True, stderr=subprocess.PIPE
        ).split()
        if len(parents) != (2 if branch_commit else 3):
            raise ValueError(f"{head} is not {'one commit on its base' if branch_commit else 'a merge commit'}")
        entries = changed_entries(base, head, root)
        change = Change(base, head, root)
    except (subprocess.CalledProcessError, UnicodeDecodeError, ValueError) as error:
        # Paths that cannot be listed cannot be shown to leave macOS or Windows alone.
        reason = f"comparison unavailable: {error_detail(error)}"
        return every_system(select([], crates, root, reason), [reason])
    result = with_journey_agents(select(entries, crates, root), journey_agents(entries, change, root))
    if branch_commit:
        return pull_request_systems(result, entries, crates, root, change)
    result["commits"] = {"base": parents[1], "head": parents[2]}
    # `policy` alone is what a reuse plans; nothing to save. A body edit still
    # asks which head the last green run checked, for `body_only` below.
    if last_green is None or (result["lanes"] == ["policy"] and not body_edit):
        return pull_request_systems(result, entries, crates, root, change)
    try:
        green = last_green()
        verified = {key: green[key] for key in ("run", "base", "head")}
        if result["lanes"] != ["policy"]:
            why, delta = still_stands(verified, base, head, entries, crates, root)
    except (NotReused, subprocess.CalledProcessError, OSError, ValueError) as error:
        # Every failure keeps the plan the change itself needs.
        result["reuse"] = {"run": None, "why": error_detail(error)}
        return pull_request_systems(result, entries, crates, root, change)
    if result["lanes"] != ["policy"]:
        # Never call select with an empty delta: an empty comparison deliberately
        # plans every lane. Preserve the original green anchor even after these
        # checks succeed, so a later run compares with the app code actually tested.
        rerun = select(delta, crates, root) if delta else {"lanes": ["policy"], "rust_packages": [], "reasons": {"policy": []}, "repeat": NO_REPEAT}
        rerun["reasons"]["policy"].append(f"reuses run {verified['run']}: {why}")
        result = {
            "full": False,
            "lanes": rerun["lanes"],
            "rust_packages": rerun["rust_packages"],
            "reasons": rerun["reasons"],
            "repeat": rerun["repeat"],
            "deny": rerun.get("deny", False),
            "commits": result["commits"],
            "reuse": {"run": verified["run"], "why": why},
            "verified": verified,
        }
    if body_edit and green.get("pr_head") == parents[2]:
        # The green run's `policy` ran the script suite and the structural
        # checks on this head, and a body edit changes no file they read; only
        # the checks that read the body run again.
        result["body_only"] = f"body edit of head {parents[2][:9]}, which run {green['run_id']} checked"
    return pull_request_systems(result, entries, crates, root, change)


def plan_record(result, number, run_id):
    """The app-tested anchor, preserved across policy and unit-only reruns."""
    commits = result.get("commits")
    verified = result.get("verified") or (commits and {"run": run_id, **commits})
    return {"version": RECORD_VERSION, "pr": number, "head": commits and commits["head"], "verified": verified}


def aggregate(needs):
    """Raise unless every planned lane succeeded and every other lane was skipped."""
    if set(needs) != set(LANES) | {"plan"}:
        missing = sorted((set(LANES) | {"plan"}) - set(needs))
        unknown = sorted(set(needs) - set(LANES) - {"plan"})
        raise ValueError(f"verify's needs do not match the lanes: missing {missing}, unknown {unknown}")
    if needs["plan"]["result"] != "success":
        raise ValueError(f"plan: {needs['plan']['result']}")
    # A skipped required check counts as passed, so a draft's `verify` fails
    # instead; the run that follows marking it ready replaces this one.
    if needs["plan"]["outputs"].get("draft") == "true":
        raise ValueError("draft: lanes not run, mark ready for review")
    planned = json.loads(needs["plan"]["outputs"]["lanes"])
    if not planned or not set(planned) <= set(LANES):
        raise ValueError(f"plan named no lane or an unknown one: {planned}")
    errors = []
    for lane in LANES:
        expected = "success" if lane in planned else "skipped"
        result = needs[lane]["result"]
        if result != expected:
            errors.append(f"{lane}: {'planned' if lane in planned else 'not planned'}, expected {expected}, got {result}")
    if errors:
        raise ValueError("; ".join(errors))


# The nightly's schedule (nightly.yml): Linux and Windows every day, and
# macOS, whose runners every repository of the account shares five of, on
# Monday and Thursday in Korea (Sunday and Wednesday 17:17 UTC), when the run
# is `all` and also runs `verify` (pr.yml whole) and the macOS package. A
# hand run names its lane; `daily` is what the schedule runs on the other days.
NIGHTLY_SCHEDULES = {"17 17 * * 0,3": "all", "17 17 * * 1,2,4,5,6": "daily"}
NIGHTLY_LANES = ("all", "daily", "linux", "macos", "windows", "agy")
# The jobs the report job waits for and `nightly_aggregate` checks; the agent
# canary's jobs are left out, so a vendor's release that breaks Hide is filed
# only in its agent's record (scripts/agent-canary-record.py), never as a
# nightly failure as well.
NIGHTLY_JOBS = ("web-e2e-macos", "web-e2e-windows", "remote-mailbox-macos", "agy-contract-all",
                "agent-trust-contract-all", "agent-journey", "holder-restart", "desktop-e2e", "perf", "verify",
                "package")
NIGHTLY_SYSTEMS = {"all": ["linux", "macos", "windows"], "daily": ["linux", "windows"], "linux": ["linux"],
                   "macos": ["macos"], "windows": ["windows"], "agy": ["linux", "macos", "windows"]}


def nightly_scope(lane, schedule=""):
    """What one nightly run does, from its hand run's lane or, for the
    schedule, from the cron line that started it: the lane, its systems, the
    jobs it selects, the desktop suite's systems, the agent canary's systems
    and whether the package includes macOS. Every job's `if:` and system list
    in nightly.yml reads this, and `nightly_aggregate` checks against it."""
    if not lane:
        if schedule not in NIGHTLY_SCHEDULES:
            raise ValueError(f"nightly was started by an unknown schedule {schedule!r}")
        lane = NIGHTLY_SCHEDULES[schedule]
    if lane not in NIGHTLY_LANES:
        raise ValueError(f"nightly has no lane {lane!r}")
    systems = NIGHTLY_SYSTEMS[lane]
    jobs = {"agy-contract-all", "agent-trust-contract-all"}
    if lane != "agy":
        jobs.update({"agent-journey", "holder-restart", "desktop-e2e"})
    if lane in ("all", "macos"):
        jobs.update({"web-e2e-macos", "remote-mailbox-macos", "perf"})
    if lane in ("daily", "windows"):
        jobs.add("web-e2e-windows")
    if lane == "all":
        jobs.add("verify")
    if lane in ("all", "daily"):
        jobs.add("package")
    # `verify` runs the whole desktop suite on macOS and its Windows
    # `@platform` tests, so an `all` run calls the desktop suite directly on
    # Linux only.
    desktop = ["linux"] if lane == "all" else systems
    # The canary measures each CLI's latest release on Linux and macOS; on
    # Windows no journey leaves its pane holder inside the CI job
    # (docs/INSTALL.md), and the agy lane measures no journey.
    canary = [system for system in systems if system != "windows"] if lane != "agy" else []
    return {"lane": lane, "systems": systems, "jobs": sorted(jobs), "desktop": desktop, "canary": canary,
            "package-macos": lane == "all"}


def nightly_aggregate(needs, lane):
    """Require the selected nightly jobs to succeed, and all others to skip."""
    if set(needs) != set(NIGHTLY_JOBS) | {"scope"}:
        raise ValueError("nightly's needs do not match its job contract")
    if needs["scope"]["result"] != "success":
        raise ValueError(f"scope: {needs['scope']['result']}")
    if lane not in NIGHTLY_LANES:
        raise ValueError(f"nightly has no lane {lane!r}")
    selected = set(nightly_scope(lane)["jobs"])
    errors = []
    for job in sorted(NIGHTLY_JOBS):
        expected = "success" if job in selected else "skipped"
        result = needs[job]["result"]
        if result != expected:
            errors.append(f"{job}: expected {expected}, got {result}")
    if errors:
        raise ValueError("; ".join(errors))


def summary(result, runs_url=None):
    if result.get("draft"):
        return "A draft pull request plans no lane; marking it ready for review runs them.\n"
    lines = ["| Lane | Runs | Why |", "| --- | --- | --- |"]
    for lane in LANES:
        reasons = result["reasons"].get(lane, [])
        why = "; ".join(reasons[:3]) + (f" (+{len(reasons) - 3} more)" if len(reasons) > 3 else "")
        lines.append(f"| {lane} | {'yes' if reasons else 'no'} | {why} |")
    if result["rust_packages"]:
        lines.append("")
        lines.append("Rust packages: " + ", ".join(result["rust_packages"]))
    for key, label in (("macos", "macOS"), ("windows", "Windows")):
        system = result[key]
        why = "; ".join(system["why"][:3]) + (f" (+{len(system['why']) - 3} more)" if len(system["why"]) > 3 else "")
        lines.append("")
        lines.append(f"{label} jobs: {'run' if system['runs'] else 'skipped'}: {why}.")
    if result.get("journey_agents"):
        lines.append("")
        lines.append(f"Whatever the two lines above say, `{JOURNEY_FAKE_LANE}` runs on Linux, macOS and Windows: "
                     f"{', '.join(result['journey_agents'])}.")
    if result.get("body_only"):
        lines.append("")
        lines.append(f"`policy` runs only the checks that read the body: {result['body_only']}.")
    reuse = result.get("reuse")
    if reuse:
        lines.append("")
        if reuse["run"] is None:
            lines.append(f"No earlier green run stands for this one: {reuse['why']}.")
        else:
            run = f"[run {reuse['run']}]({runs_url}{reuse['run']})" if runs_url else f"run {reuse['run']}"
            lines.append(f"Reuses {run} for unchanged lanes; this run checks {', '.join(result['lanes'])}: {reuse['why']}.")
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    plan_parser = sub.add_parser("plan", help="classify base..head and write the job outputs")
    plan_parser.add_argument("--event", required=True)
    plan_parser.add_argument("--base", default="HEAD^1")
    plan_parser.add_argument("--head", default="HEAD")
    plan_parser.add_argument("--draft", choices=("true", "false"), default="false", help="the pull request is a draft")
    plan_parser.add_argument("--body-edit", choices=("true", "false"), default="false",
                             help="the run was started by an edit of the pull request's body")
    plan_parser.add_argument("--nightly-agent-checks", choices=("true", "false"), default="false",
                             help="nightly owns agy and the journey in its direct jobs")
    plan_parser.add_argument("--branch-commit", choices=("true", "false"), default="false",
                             help="the agent pins job's dispatch: plan the branch's one commit as a pull request")
    plan_parser.add_argument("--record", type=Path, help="write the plan record a pull request's next run reads here")
    sub.add_parser("aggregate", help="check toJSON(needs), read from NEEDS")
    scope_parser = sub.add_parser("nightly-scope", help="write what one nightly run does as job outputs")
    scope_parser.add_argument("--lane", default="", help="the hand run's lane; empty for the schedule")
    scope_parser.add_argument("--schedule", default="", help="the cron line that started a scheduled run")
    nightly_parser = sub.add_parser("nightly-aggregate", help="check nightly's direct jobs, read from NEEDS")
    nightly_parser.add_argument("--lane", default="", help="the lane nightly-scope chose; empty when it failed")
    args = parser.parse_args()

    if args.command == "nightly-scope":
        try:
            scope = nightly_scope(args.lane, args.schedule)
        except ValueError as error:
            print(f"nightly scope: {error}", file=sys.stderr)
            sys.exit(1)
        print(json.dumps(scope, indent=2))
        if os.environ.get("GITHUB_OUTPUT"):
            with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
                for key, value in scope.items():
                    text = value if isinstance(value, str) else json.dumps(value, separators=(",", ":"))
                    output.write(f"{key}={text}\n")
        return

    if args.command == "plan":
        draft = args.draft == "true"
        repo = os.environ.get("GITHUB_REPOSITORY")
        run_id = int(os.environ["GITHUB_RUN_ID"]) if os.environ.get("GITHUB_RUN_ID") else None
        pull = None
        if args.event == "pull_request" and os.environ.get("GITHUB_EVENT_PATH"):
            pull = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text(encoding="utf-8"))["pull_request"]
        last_green = None
        if pull is not None and repo and run_id is not None:
            # A deleted fork leaves the pull request no head repository.
            head_repo = (pull["head"].get("repo") or {}).get("full_name")

            def last_green():
                return last_green_run(repo, pull["number"], head_repo, pull["head"]["ref"], run_id)
        result = plan(args.event, args.base, args.head, draft=draft, last_green=last_green,
                      nightly_agent_checks=args.nightly_agent_checks == "true", body_edit=args.body_edit == "true",
                      branch_commit=args.branch_commit == "true")
        print(json.dumps(result, indent=2))
        if args.record and pull is not None and not draft:
            args.record.write_text(json.dumps(plan_record(result, pull["number"], run_id), indent=2) + "\n", encoding="utf-8")
        if os.environ.get("GITHUB_OUTPUT"):
            with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
                output.write(f"lanes={json.dumps(result['lanes'])}\n")
                output.write(f"full={str(result['full']).lower()}\n")
                output.write(f"draft={str(result.get('draft', False)).lower()}\n")
                output.write(f"macos={str(result['macos']['runs']).lower()}\n")
                # The lanes whose Windows leg runs; a Windows-only lane runs when the plan names it.
                legs = [lane for lane in result["windows"]["lanes"] if lane in WINDOWS_LEG_LANES]
                output.write(f"windows-legs={json.dumps(legs, separators=(',', ':'))}\n")
                output.write(f"journey-agents={','.join(result.get('journey_agents', []))}\n")
                output.write(f"body-only={str(bool(result.get('body_only'))).lower()}\n")
                output.write(f"deny={str(result.get('deny', False)).lower()}\n")
                output.write(f"rust-packages={json.dumps(result['rust_packages'])}\n")
                repeat = result.get("repeat", NO_REPEAT)
                output.write(f"repeat-web={json.dumps(repeat['web'], separators=(',', ':'))}\n")
                output.write(f"repeat-units={json.dumps(repeat['units'], separators=(',', ':'))}\n")
                # The Rust leg runs the `tests/it` modules and the `src` test
                # modules in one nextest call, so the plan carries both as the
                # `{package, test, module}` entries nextest selects by.
                output.write(f"repeat-rust={json.dumps(repeat['rust'] + repeat['rust_sources'], separators=(',', ':'))}\n")
                # The changed files that selected them, so the lane repeats a
                # known flaky test whose own file changed and leaves out one a
                # parent module or helper reached (`leave_out_known_flaky`).
                output.write(f"repeat-rust-files={json.dumps(repeat['rust_files'], separators=(',', ':'))}\n")
        if os.environ.get("GITHUB_STEP_SUMMARY"):
            with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as output:
                server = os.environ.get("GITHUB_SERVER_URL", "https://github.com")
                output.write(summary(result, f"{server}/{repo}/actions/runs/" if repo else None))
    else:
        needs = json.loads(os.environ["NEEDS"])
        try:
            if args.command == "nightly-aggregate":
                nightly_aggregate(needs, args.lane)
            else:
                aggregate(needs)
        except ValueError as error:
            print(f"verify failed: {error}", file=sys.stderr)
            print(json.dumps(needs, indent=2), file=sys.stderr)
            sys.exit(1)
        print("every planned lane succeeded and every other lane was skipped")


if __name__ == "__main__":
    main()
