# Build output and worktrees

This document owns where build output goes and why: every build inside the worktree that asked for it, the release binaries at their fixed path, a debug build kept small, one Rust version named by the repository, the machine's toolchain reused rather than reinstalled, and the terminal parser's Zig build from pinned inputs.
The scripts named here are the executable authority; `scripts/tests/test_toolchain_reuse.py`, `test_rust_toolchain_pin.py`, `test_ci_gate_portability.py`, `test_verification_builds.py`, `test_debug_build_size.py`, `test_prepare_vt_inputs.py` and `test_vt_cache.py` assert the parts a workflow depends on.

This guide is kept as pieces under [docs/build/](build/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/BUILD.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [Build output, debug size and toolchain](build/build-output.md) | `scripts/toolchain-env.sh`, `scripts/verify-cargo.sh`, `scripts/verify-web.sh`, `scripts/install-hakari.sh`, `.config/hakari.toml`, `workspace-hack/` |
| [CI Rust caches and the Mac mini runner](build/ci-caches.md) | `.github/actions/rust-cache/`, `.github/workflows/package-cache.yml`, `.github/workflows/cache-generations.yml`, `scripts/cache-generations.py`, `scripts/candidate-runner/` |
| [The terminal parser and the vendored PTY crate](build/terminal-parser.md) | `hide-vt/`, `vendor/portable-pty/`, `scripts/prepare-vt-inputs.py`, `.github/workflows/vt.yml` |
| [Verify entrypoints and build inputs](build/entrypoints.md) | `scripts/verify-remote.py`, `scripts/verify-cargo.sh`, `scripts/verify-web.sh`, `scripts/merge-hide-cli-contract.py`, `contracts/hide-cli.json`, `hided/build.rs` |
| [The desktop app and device helper bundles](build/desktop-app.md) | `desktop/scripts/package.mjs`, `contracts/agent-desktop.json`, `desktop/scripts/agent-desktop.mjs`, `desktop/scripts/device-helpers.mjs`, `desktop/src/main/`, `contracts/device-kits.json`, `hide-node/src/ssh/kit/` |
| [Signing, release candidates and the asset gate](build/signing-and-candidates.md) | `desktop/scripts/macos-signing.mjs`, `desktop/resources/entitlements/`, `.github/workflows/release-candidate.yml`, `scripts/release-candidate.mjs`, `scripts/check-release-assets.mjs`, `scripts/update-signature.mjs` |
| [Phone WebAssembly, hosted phone release and relay servers](build/phone-and-relays.md) | `hide-relay-protocol/`, `scripts/build-relay-wasm.sh`, `scripts/phone-release.mjs`, `scripts/relay-deploy.py`, `scripts/build-iroh-relay.sh`, `deploy/relay/`, `.github/workflows/relay-artifact.yml`, `.github/workflows/relay-deploy-check.yml` |
| [iOS app build, store page and release](build/ios-app.md) | `mobile/scripts/build-ios.sh`, `mobile/scripts/mini-release.sh`, `mobile/scripts/check-release-app.sh`, `mobile/scripts/bundle-manifest.mjs`, `mobile/scripts/release-version.mjs`, `mobile/store/` |
| [Android app build, store page and release](build/android-app.md) | `mobile/android/`, `mobile/scripts/build-android.sh`, `mobile/scripts/mini-android.sh`, `mobile/scripts/check-versions.mjs`, `mobile/store/android/` |
| [The speech engine's native build](build/voice.md) | `hide-voice/Cargo.toml`, `hide-voice/build.rs`, `vendor/whisper-rs-sys/`, `.github/workflows/voice-engine.yml` |

## One rule: build output lives in the worktree

Moved to [Build output, debug size and toolchain](build/build-output.md#one-rule-build-output-lives-in-the-worktree).

## A debug build is kept small

Moved to [Build output, debug size and toolchain](build/build-output.md#a-debug-build-is-kept-small).

### Debug builds carry no debug info

Moved to [Build output, debug size and toolchain](build/build-output.md#debug-builds-carry-no-debug-info).

### One feature set per dependency

Moved to [Build output, debug size and toolchain](build/build-output.md#one-feature-set-per-dependency).

### Licenses and advisories

Moved to [Build output, debug size and toolchain](build/build-output.md#licenses-and-advisories).

### One integration test binary per crate

Moved to [Build output, debug size and toolchain](build/build-output.md#one-integration-test-binary-per-crate).

## The release profile

Moved to [Build output, debug size and toolchain](build/build-output.md#the-release-profile).

## A pull request's release build

Moved to [Build output, debug size and toolchain](build/build-output.md#a-pull-requests-release-build).

## The toolchain is never copied

Moved to [Build output, debug size and toolchain](build/build-output.md#the-toolchain-is-never-copied).

## One toolchain version

Moved to [Build output, debug size and toolchain](build/build-output.md#one-toolchain-version).

## CI's Rust caches

Moved to [CI Rust caches and the Mac mini runner](build/ci-caches.md#cis-rust-caches).

### What a cached release dependency can change

Moved to [CI Rust caches and the Mac mini runner](build/ci-caches.md#what-a-cached-release-dependency-can-change).

## The terminal parser and Zig

Moved to [The terminal parser and the vendored PTY crate](build/terminal-parser.md#the-terminal-parser-and-zig).

## The vendored PTY crate

Moved to [The terminal parser and the vendored PTY crate](build/terminal-parser.md#the-vendored-pty-crate).

## Two entrypoints

Moved to [Verify entrypoints and build inputs](build/entrypoints.md#two-entrypoints).

## Merging contracts/hide-cli.json

Moved to [Verify entrypoints and build inputs](build/entrypoints.md#merging-contractshide-clijson).

## Product analytics build input

Moved to [Verify entrypoints and build inputs](build/entrypoints.md#product-analytics-build-input).

## The desktop app

Moved to [The desktop app and device helper bundles](build/desktop-app.md#the-desktop-app).

## Device helper release bundles

Moved to [The desktop app and device helper bundles](build/desktop-app.md#device-helper-release-bundles).

### Which programs a device gets

Moved to [The desktop app and device helper bundles](build/desktop-app.md#which-programs-a-device-gets).

## Developer ID signing

Moved to [Signing, release candidates and the asset gate](build/signing-and-candidates.md#developer-id-signing).

### A local Developer ID build

Moved to [Signing, release candidates and the asset gate](build/signing-and-candidates.md#a-local-developer-id-build).

## Unsigned release candidates

Moved to [Signing, release candidates and the asset gate](build/signing-and-candidates.md#unsigned-release-candidates).

### The candidate's Mac build

Moved to [Signing, release candidates and the asset gate](build/signing-and-candidates.md#the-candidates-mac-build).

## The Mac mini CI runner

Moved to [CI Rust caches and the Mac mini runner](build/ci-caches.md#the-mac-mini-ci-runner).

## Release asset gate

Moved to [Signing, release candidates and the asset gate](build/signing-and-candidates.md#release-asset-gate).

## Mobile relay WebAssembly

Moved to [Phone WebAssembly, hosted phone release and relay servers](build/phone-and-relays.md#mobile-relay-webassembly).

## The hosted phone release

Moved to [Phone WebAssembly, hosted phone release and relay servers](build/phone-and-relays.md#the-hosted-phone-release).

### Deployment credentials and host setup

Moved to [Phone WebAssembly, hosted phone release and relay servers](build/phone-and-relays.md#deployment-credentials-and-host-setup).

### Retention and confirmation

Moved to [Phone WebAssembly, hosted phone release and relay servers](build/phone-and-relays.md#retention-and-confirmation).

## The iOS app

Moved to [iOS app build, store page and release](build/ios-app.md#the-ios-app).

### The store page

Moved to [iOS app build, store page and release](build/ios-app.md#the-store-page).

### The release build

Moved to [iOS app build, store page and release](build/ios-app.md#the-release-build).

#### What a release owns

Moved to [iOS app build, store page and release](build/ios-app.md#what-a-release-owns).

#### Uploading a commit twice

Moved to [iOS app build, store page and release](build/ios-app.md#uploading-a-commit-twice).

#### The release's secrets

Moved to [iOS app build, store page and release](build/ios-app.md#the-releases-secrets).

#### Release checks

Moved to [iOS app build, store page and release](build/ios-app.md#release-checks).

#### Swift tests are not in CI

Moved to [iOS app build, store page and release](build/ios-app.md#swift-tests-are-not-in-ci).

#### Later: from the desktop release

Moved to [iOS app build, store page and release](build/ios-app.md#later-from-the-desktop-release).

#### When a node adds an extension or a capability

Moved to [iOS app build, store page and release](build/ios-app.md#when-a-node-adds-an-extension-or-a-capability).

### Retained bundles and the pin

Moved to [iOS app build, store page and release](build/ios-app.md#retained-bundles-and-the-pin).

## The Android app

Moved to [Android app build, store page and release](build/android-app.md#the-android-app).

### Setting up the build machine

Moved to [Android app build, store page and release](build/android-app.md#setting-up-the-build-machine).

### Building and running

Moved to [Android app build, store page and release](build/android-app.md#building-and-running).

### The Android app's notifications

Moved to [Android app build, store page and release](build/android-app.md#the-android-apps-notifications).

### The upload key

Moved to [Android app build, store page and release](build/android-app.md#the-upload-key).

### The Android release build

Moved to [Android app build, store page and release](build/android-app.md#the-android-release-build).

#### The Android release's secrets

Moved to [Android app build, store page and release](build/android-app.md#the-android-releases-secrets).

#### Android release checks

Moved to [Android app build, store page and release](build/android-app.md#android-release-checks).

### The store page of the Android app

Moved to [Android app build, store page and release](build/android-app.md#the-store-page-of-the-android-app).

### In CI

Moved to [Android app build, store page and release](build/android-app.md#in-ci).

## Mobile relay server

Moved to [Phone WebAssembly, hosted phone release and relay servers](build/phone-and-relays.md#mobile-relay-server).

## Device relay server

Moved to [Phone WebAssembly, hosted phone release and relay servers](build/phone-and-relays.md#device-relay-server).

## What a build machine needs for dictation

Moved to [The speech engine's native build](build/voice.md#what-a-build-machine-needs-for-dictation).

## A build any processor of its kind runs

Moved to [The speech engine's native build](build/voice.md#a-build-any-processor-of-its-kind-runs).
