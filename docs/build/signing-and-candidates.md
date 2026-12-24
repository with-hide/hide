# Signing, release candidates and the asset gate

- Code: `desktop/scripts/macos-signing.mjs`, `desktop/resources/entitlements/`, `.github/workflows/release-candidate.yml`, `scripts/release-candidate.mjs`, `scripts/check-release-assets.mjs`, `scripts/update-signature.mjs`
- Index: [BUILD.md](../BUILD.md)

## Developer ID signing

A release's macOS app is signed with the team's Developer ID Application certificate and notarized with an App Store Connect team API key.
Both belong to the Apple Developer Program membership of the team that owns the certificate.
The account holder keeps the private key, certificate export and notary key outside the public repository.
Official signing credentials, their rotation and the CI environment that reads them are maintained privately.
Public CI prepares unsigned packages without those signing credentials.

A Developer ID build signs `hided` and `hide-holder` under the app's identifier (`contracts/app-identity.json`, `SIGNED_AS_APP` in `desktop/scripts/app-identity.mjs`), not under their own names: outside the app bundle, as the core a login item runs and the pane holders it starts are, a program answers macOS's consent as the app only when it meets the code requirement the app's consent is kept under ([ARCHITECTURE.md](../ARCHITECTURE.md#the-platform-layer)).
The package reads both back and fails otherwise: the built app's `Info.plist` says what the contract says (identifier, name, every usage sentence), and each of the two programs meets the contract's requirement (`codesign --verify -R`).
A build signed with a local identity that is not the Developer ID certificate, such as Apple Development (`HIDE_SIGN_IDENTITY` alone), is still made: the requirement refuses that certificate by design, the package prints one line saying so, and the two programs answer consent under their own names.
An ad-hoc build signs nothing as the app and its programs keep their own names, as every build did before 1.2.12.
The Mac programs of a release and of its device kit are signed by the private publisher, which signs the two the same way and reads the requirement back.

### A local Developer ID build

On a Mac whose keychain holds the certificate with its private key, `security find-identity -v -p codesigning` lists the identity's full name, and this builds, signs and notarizes the release app:

```sh
HIDE_VERSION=<version> HIDE_MACOS_SIGNING=developer-id \
HIDE_SIGN_IDENTITY="Developer ID Application: <team name> (<team id>)" \
HIDE_NOTARY_KEY_PATH=<absolute path to the .p8> HIDE_NOTARY_KEY_ID=<key id> HIDE_NOTARY_ISSUER=<issuer id> \
pnpm --dir desktop package
```

`desktop/scripts/macos-signing.mjs` refuses before the build when a value is missing or malformed, the identity is in no keychain on the search list, or `notarytool` is not installed.
Apple usually answers within minutes; the run leaves no archive unless Apple accepts the app and Gatekeeper accepts the app expanded from the archive as notarized.
Once Apple accepts the app or the dmg, its ticket exists, so a stapler that cannot fetch it (exit 65 or 68, as when a GitHub macOS runner loses the connection to Apple's ticket service) tries again, six times over about five minutes, and the run fails after the last try; any other stapler failure fails at once.
`xcrun notarytool history` lists past submissions and `xcrun notarytool log <submission id>` says why one was refused, each with `--key`, `--key-id` and `--issuer` given the same three values.
The command installs nothing; [The installed app is the operator's](../dev-runtime.md#the-installed-app-is-the-operators) governs replacing `/Applications/hide.app` with what it built.

## Unsigned release candidates

`release-candidate.yml` is a manual preparation workflow on protected `main`.
It creates no tag or release and reads no signing credential.
Its four required string inputs are `public_sha` (a full lowercase commit SHA), `tag` (`vX.Y.Z` or `vX.Y.Z-rc.N`), `verification_run_id` (the `pr.yml` push/main run of that exact source, pending, queued, running or passed), and `build_order` (a positive decimal integer no larger than 9007199254740991); `macos_runner` picks where [the Mac binaries](#the-candidates-mac-build) compile, `mini` unless the operator chooses `hosted`.
The source must already be an ancestor of main; a branch, fork, PR run or different source is refused by `validate` before building, and so is a verify run that failed or that a later main run replaced (`check` in `scripts/release-candidate.mjs`).
A verify run that still waits behind another main run (`pending`) passes `validate`, so the builds and the journey start at once; main merges queue their verify runs behind each other, so a fresh merge's run is usually pending when a release starts.
The `verify started` job, beside the builds, reads that run again every 30 seconds, for up to 45 minutes, until it starts, says in its summary how long it waited, and only then writes the source part of the receipt (`source`); the phone upload and the receipt wait for it.
When the next push to main replaces that pending run, it ends `cancelled` and the candidate is refused, so the source stays a commit whose verify actually runs; a run still pending after 45 minutes refuses the candidate too.
The candidate does not wait for that verify run to finish: it may build while the source's push verify runs, and the publish, not the candidate, requires that the run it names concluded success.
The workflow revision is main's dispatch revision and may differ from the source revision it builds.
`package.yml`, `device-helpers.yml` and `agent-journey.yml` run their steps from that dispatch revision on the source's checkout, so the workflow refuses a source at which any of them or the phone deployment script differs from main; choose a newer source instead.

Once the verify run has started, the workflow uploads and confirms [the hosted phone app](phone-and-relays.md#the-hosted-phone-release); the builds do not wait for it, since they read nothing it makes, but a failure there stops the receipt.
Right after `validate` it reuses `package.yml` for unsigned Linux and Windows installers, including their installation, packaged-window and update checks, and for the [device kits](desktop-app.md#device-helper-release-bundles) a candidate makes: both Linux kits, built beside them on public runners, and the Windows kit from the Windows app's own compile.
Beside them it compiles the Mac app's release binaries on the Mac mini ([The candidate's Mac build](#the-candidates-mac-build)).
It runs the existing `agent-journey.yml` on the same source, with stand-ins on Linux and macOS, Windows form checks, and fake-model lanes on all three systems.
It signs no agent in: since 2026-10-27, by the operator's decision, a real login is measured only by the daily real-login journey on the Mac mini's journey account, which a release runs once more on its source ([CONTRIBUTING.md: Releases](../../CONTRIBUTING.md#releases)), so the workflow summary records signed-in providers as **not measured**; a package failure blocks the receipt, and a stand-in or fake-model failure fails the run, which no consumer takes.
A successful candidate does not establish that any provider answered.
The receipt waits for the builds and not for the journey, which uploads none of the artifacts a release takes, so when only journey jobs fail, **Re-run failed jobs** reruns them alone and the run's successful latest attempt is selectable: the private publisher takes every artifact from the one attempt that made them, and refuses the run if any job other than an `agent-journey / ` job ran after it.
When a phone, package, helper, Mac binary or receipt job fails, use **Re-run all jobs** or dispatch again with the same inputs; a partial rerun can mix two attempts' artifacts and is refused.
The reusable workflows' optional `source-sha` defaults to the caller commit, and `package.yml`'s optional `build-order` defaults to its existing history-based ordering, so existing callers keep their behavior.
An explicit order allows separately prepared packages of one numeric version to share one build identity.
The operator assigns a strictly increasing order within that numeric version, including release-candidate to stable transitions; a private-only change takes a new patch version.

Only after the phone upload and confirmation, packaging, the device kits and the Mac binaries succeed does the workflow upload `hide-release-candidate`, containing only `candidate.json`; the run succeeds only when the journey passes too, and a consumer takes only a successful run:

```json
{"schema":5,"repository":"with-hide/hide","public_sha":"<source SHA>","tag":"vX.Y.Z","build_order":"<decimal>","verification_run_id":"<decimal>","workflow_sha":"<workflow SHA>","run_id":"<decimal>","run_attempt":1,"live_agents":false,
 "device_kits":{"linux-aarch64":{"asset":"hide-device-linux-aarch64-X.Y.Z.tar.gz","sha256":"<sha256>","size":<bytes>,"files":{"hide":{"sha256":"<sha256>","size":<bytes>},"…":{}}},"linux-x86_64":{"…":{}},
  "windows-x86_64":{"asset":"hide-device-windows-x86_64-X.Y.Z.tar.gz","sha256":"<sha256>","size":<bytes>,"files":{"hided.exe":{"sha256":"<sha256>","size":<bytes>},"holder-conpty/conpty.dll":{"…":{}},"…":{}}}},
 "macos_binaries":{"hide":"<sha256>","hide-agent-hooks":"<sha256>","hide-holder":"<sha256>","hided":"<sha256>"}}
```

The installer artifacts keep the names `hide-package-linux` and `hide-package-windows`, the kits `hide-device-bundles`, the helper artifacts `hide-device-helper-linux-x86_64` and `hide-device-helper-linux-aarch64`, and the Mac binaries `hide-macos-release-binaries`; candidate artifacts expire after seven days, except `hide-windows-release-binaries`, which only this run's jobs read and which expires after one.
All receipt fields describe public facts, with IDs and order as decimal strings and `schema` and `run_attempt` as integers.
Schema 2 adds the boolean `live_agents`, which records whether provider checks were requested, not their per-cell verdicts; since 2026-10-27 it is always `false`, kept so the private consumer that requires it reads the receipt unchanged.
Schema 3 adds `device_helpers`, each Linux platform's helper digests, recorded by the receipt job only after it checked both artifacts' manifests, executable headers and digests against `public_sha`, the tag's version and `build_order` (`withDeviceHelpers` in `scripts/release-candidate.mjs`); from schema 3, `verification_run_id` names the verify run without proving it passed.
Schema 4 adds `macos_binaries`, the digests of the release binaries (`hided`, `hide`, `hide-agent-hooks` and, since the pane holder shipped, `hide-holder`) compiled for macOS, recorded only after the compile artifact's `release-binaries.json` named `public_sha`, the tag's version and `build_order` and every binary matched it (`withMacosBinaries`).
Schema 5 replaces `device_helpers` with `device_kits`: the manifest entry (`asset`, `sha256`, `size`, `files`) of every kit the candidate made, read from the `hide-device-bundles` archives with the core's checks, and recorded only after every program in each matched the build its producer recorded for `public_sha`, the tag's version and `build_order`, a Linux helper's manifest or the Windows compile's `release-binaries.json` (`withDeviceKits`); the publisher copies those entries into the release's manifest unchanged.
Consumers retaining schema 1 support must treat its missing selection as the original live-enabled workflow, never as evidence that all providers passed.
A consumer verifies the successful manual main run, its trusted workflow revision, current attempt, matching receipt and artifact inventory, and that the verify run the receipt names and its `verify` job concluded success, before consuming it; a receipt alone proves neither GitHub origin nor that a package is signed.
Run evidence and reports remain workflow artifacts, separate from distributable files.
Release approval must disclose unmeasured provider coverage; it does not waive signing, installation, update checks or version approval.
Candidate preparation creates no public tag or Release; only the official publisher creates the approved release tag and publishes the final assets.

### The candidate's Mac build

The candidate's `compile (macos)` job runs `desktop package compile` on the source and uploads `hide-macos-release-binaries`: `target/release/{hided,hide,hide-agent-hooks,hide-holder}` and `desktop/out/release-binaries.json`, the record [`package.mjs assemble`](desktop-app.md#the-desktop-app) checks before it packages them.
The private publisher downloads that artifact from the candidate run, requires each binary's SHA-256 to equal the receipt's `macos_binaries`, puts them where `assemble` reads them, and assembles, signs and notarizes the app; it compiles nothing.
Waiting for a hosted macOS runner took 53 minutes at the 90th percentile of 40 pull request verify runs (October 2026), so the job runs on the operator's Mac mini, a self-hosted runner of this public repository labelled `hide-candidate`, which no other workflow names (`scripts/tests/test_release_candidate.py`).

Both the mini and hosted jobs explicitly prepare managed Python 3.12 before dependencies, the Zig inputs and the web build, then require `python3` to import the standard `tomllib` module (Python 3.11 or newer).
The web typecheck runs `prepare:relay`, whose WASM build reads `Cargo.lock` with `tomllib`; the runner's system Python is not a build prerequisite.
The pinned `astral-sh/setup-uv` action installs the pinned uv version in `runner.tool_cache` and activates a private environment on PATH, using only managed Python.
Python, that environment, the download cache and the tool binary directory stay under `runner.temp`, and Actions cache restore/save is disabled.
The existing work-folder cleanup owns the uv binary, and the runner empties its temporary directory at the start and end of the job.
Unlike this relocatable distribution, [`actions/setup-python` on self-hosted macOS](https://github.com/actions/setup-python/blob/6d4fd22b20465ccc0f7354476588e8df7c9ca0e0/docs/advanced-usage.md#macos) requires a fixed hosted tool-cache installation outside this cleanup boundary, so the candidate does not use it or change account permissions to accommodate it.

A self-hosted runner of a public repository would run whatever a pull request's workflow asks of it, so the Mac mini takes only this job:

- **Only this workflow, on main.** The Team plan's runner groups can be limited to repositories but not to workflows, so the runner refuses the rest itself: its job-started hook (`scripts/candidate-runner/job-started.sh`) stops every job, before any of its steps runs, unless the job's repository, event, ref and workflow ref are this repository's `release-candidate.yml` dispatched on `refs/heads/main`. Failing the hook would still let the worker run `if: always()` and `if: failure()` steps and actions' `pre` steps, so the hook empties the work folder and kills the job's worker, its parent; the listener completes the job as failed and stays online. The worker dies before it uploads the job's log, so GitHub shows the job failed with no log; the refusal is in the Mac mini's system log, `log show --last 1h --predicate 'process == "logger"'`. Where the hook's parent is not the worker, as an update of the runner could make it, the hook cannot stop that job's steps alone, so it stops the whole runner: it sets the registration aside as `~hiderunner/actions-runner/.runner.stopped` and kills the runner's worker and listener, and the LaunchDaemon, which has no `KeepAlive`, starts nothing more, so the runner stays offline until its administrator restores it. A hook sees the job's own `github` context and never a workflow's `env:`, so no pull request, fork or branch push can name those values. A pull request from an outside contributor also waits for a maintainer to approve each workflow run (the repository requires it of all outside contributors, because GitHub's first-time-contributor setting goes by merge history and cannot read the approved list), except one whose author is in `.github/APPROVED_CONTRIBUTORS`, whose runs the contribution gate approves (`CONTRIBUTING.md`, How the repository treats a pull request).
- **Its own account.** The runner runs as `hiderunner`, a standard account with no login and a password no one knows, from a LaunchDaemon, so it needs no one logged in; it cannot read the operator's home. Its hooks are root's, under `/usr/local/libexec/hide-candidate-runner`.
- **Nothing kept.** The job-completed hook (`scripts/candidate-runner/job-completed.sh`) empties the runner's work folder after every job, whatever its result: the checkout and its release build, the cargo registry (the daemon points `CARGO_HOME` there), setup-node's Node and pnpm with its store. The account keeps only rustup and the toolchain the source pins; the hook removes any other.

`scripts/candidate-runner/setup.sh` sets the Mac mini up; its administrator runs `sudo bash setup.sh` from a copy of that folder once and pastes the registration token GitHub shows under the repository's Settings, Actions, Runners, New self-hosted runner.
A second run keeps the account and the registration, installs the hooks again and replaces the LaunchDaemon only when it differs; each run fails unless the administrator's own launchd services, runner configuration and Rust toolchain are as it found them.
To retire it, `sudo launchctl bootout system/dev.withhide.candidate-runner`, remove the runner from the repository's settings, then delete the account.
After the runner updates itself (its version shows under the repository's Settings, Actions, Runners), check once that the hook's parent is still the worker: push a temporary branch whose only job asks for `hide-candidate` and has two harmless `if: always()` and `if: failure()` echo steps, see the job fail with neither step started and the system log say `refused` and not `is not Runner.Worker`, then delete the branch.
To bring the runner back after the hook stopped it, read why in the system log, then run `sudo -u hiderunner mv ~hiderunner/actions-runner/.runner.stopped ~hiderunner/actions-runner/.runner` and `sudo launchctl kickstart -k system/dev.withhide.candidate-runner`.

When the Mac mini does not answer (a queued `compile (macos)` waits up to a day for it), cancel the candidate and dispatch it again with `macos_runner: hosted`, which compiles the same binaries on GitHub's `macos-15`, free for this public repository, and the receipt checks them the same way.
The private publisher's signing job has the same choice, but a hosted macOS minute of a private repository counts ten times against the plan and the organization's Actions budget is $0, so it starts only after the operator raises that budget.

## Update signatures

An installed app takes an update only when the release's update file is signed with one of the two public keys in `UPDATE_PUBLIC_KEYS` of `scripts/update-signature.mjs`: the one in use, and a spare whose private key is never in GitHub.
The publisher signs with the first of the two only; a spare that has to sign moves to the first place first, with a new spare after it.
`scripts/update-signature.mjs` is the one owner of the format, for the app, the gate and the private publisher: `<update file>.sig` holds the base64 of an Ed25519 signature over the update file's name and exact bytes, which name the version and every installer's SHA-512.
The app checks it inside electron-updater's own read of the file (`desktop/src/main/signedFeed.ts`), so the bytes that were checked are the ones the download follows, and refuses a file whose version is not the tag's.
Public runs make no signature: the private publisher signs the three update files in a job of their own, the only one that reads the key, and then assembles the packages and checks each signature against them; the gate refuses a release whose signature is missing or by another key, because no app that asks for one could take that release.
An app passes over a release with no signature and takes the next signed one above it; one signed with a key the app does not hold reads as a failed look until a newer one it accepts is out.
A release therefore needs the public source it is made from to carry both keys, and a source from before them, or with a key the publisher does not sign with, is refused.
`HIDE_UPDATE_FEED_URL` does not skip the check: a feed on this machine is checked against the one key `HIDE_UPDATE_FEED_KEY` has to name beside it, which `desktop/e2e/packaged-update.spec.ts` makes and throws away.
Whoever can set those two already runs code as the account; a release cannot set either.

The signature covers the desktop app's own update and nothing else a release carries.
A device kit is checked only against `device-bundles.json` of the same release, and that is enough: a core reads the release of its own version alone, and GitHub lets no one change the files of a published immutable release or use its tag again.
The script that installs the `hide` command alone reads that file of the latest release, so whoever can publish a release can still give it another program ([Install only the hide command](../install/install-release.md#install-only-the-hide-command)).

## Release asset gate

Official release assets use a `vX.Y.Z` or `vX.Y.Z-rc.N` tag (`N` at least 1, no leading zeros) whose source commit is already an ancestor of protected `main`.
The tag is the one source of the release's kind: `releaseKind` in `scripts/check-release-assets.mjs` reads it for the workflow's tag check, the asset names, the draft's `prerelease` flag, every check of the draft, and the publish call, so no second input can disagree with it.
A `vX.Y.Z` tag is a stable release, published with `make_latest: "true"`; a `vX.Y.Z-rc.N` tag runs the same gates, the signed and notarized macOS build included, and is published as a pre-release with `make_latest: "false"`, which withhide.dev's download links ignore.
Its packages report the version without the `v`, such as `0.4.0-rc.1`, and are named for it, such as `hide-v0.4.0-rc.1-macos-arm64.zip`; the macOS bundle version and the Windows file version are the numeric prefix, `0.4.0`.
The publisher assembles all three systems' packages before `node scripts/release-draft.mjs <tag> <event-commit-sha> <directory>` prepares the matching draft.
A release that fixes a problem no one should keep running requires the update of every older app by naming the oldest version that may keep running in its notes, `<!-- hide-min-version: X.Y.Z -->`, never above its own version; the line can be added after publishing with `gh release edit <tag> --notes-file <file>`, and removed the same way ([INSTALL.md: Update](../INSTALL.md#update)).
The file-only entrypoint is `node scripts/check-release-assets.mjs <tag> <directory> [release-pages.json]`.
The directory must contain exactly that tag's twenty-three files (`expectedAssetNames`): the macOS ARM64 dmg and zip, the Windows x64 `setup.exe`, the Linux x64 deb and rpm, one SHA-256 sidecar per installer, `latest-mac.yml`, `latest.yml`, `latest-linux.yml` and a `.sig` beside each, the zip's and the setup's `.blockmap`, the device kit of every platform `contracts/device-kits.json` carries and `device-bundles.json`.
The gate rejects a missing target, extra or mixed-version files, symbolic links, empty files, an incorrectly named sidecar, and a mismatched digest, and reads each update file strictly: its version must be the tag's, and every file it names must be in the release with the SHA-512 digest and size it states, since the app's updater refuses a download that differs; it also checks each update file's signature as the app does ([Update signatures](#update-signatures)); hashing streams bytes rather than retaining each package in memory.
Before any release write, the writer checks that the current tag still resolves to the event commit; the workflow passes its contents-write token as `GH_TOKEN`.
A missing credential, moved tag, or failed initial API read blocks preparation before writes; package workflow artifacts remain available.
An API failure after an append may leave a partial or complete draft, including an upload whose success response was lost.
The writer stops further preparation and preserves accepted assets; a retry validates those bytes before skipping them.
The file and draft helpers do not establish whether repository immutability is enabled; the official publisher separately requires that setting before publication.

The authenticated release and asset inventories are fully paginated, with a 100-page and 16 MiB limit; a tag lookup alone cannot establish that a draft is absent.
Multiple releases for the same tag, an invalid inventory, a published release, or a draft of the other kind (a pre-release draft for a stable tag, or the reverse) block the run.
A new draft records its event commit in its body; an existing draft must have that exact provenance record.
Legacy drafts are not automatically reused.
The provenance record describes this controlled writer's origin; it is not a cryptographic attestation or a defense against administrative bypass.

The writer binds to that checked release ID, uploads only missing names, and skips an existing asset only when its uploaded state, size and SHA-256 digest match the local file.
It never changes an existing release's metadata, deletes an asset, or overwrites a name.
Mismatched assets, incomplete `starter` uploads and duplicate-name races stop for review; a retry resumes a matching partial draft without replacing completed bytes.
The final read must still show the complete unpublished draft and matching bytes.
[GitHub immutability](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases) supplies, once the operator setting is on, the server protection if publication happens between a read and upload; a GET alone is not an atomic draft-state condition.
The operational contract excludes concurrent owner-policy disabling, manual changes to the draft, and tag moves during preparation and publication.
Repeated tag reads do not make prepublication provenance atomic; the writer reads the tag and the draft's source record again right before it publishes.
Each writer request has a 30-second bound and JSON responses are limited to 8 MiB.

This gate proves the asset set and digests, not installation, terminal input/output, native first launch, signing or notarization.
The Windows and Linux package smoke checks cover bundled tools, daemon startup, the embedded shell and daemon shutdown; the macOS packaged-app specs and the Windows packaged window open the app itself, and the tagged commit's main `verify` run covers the end-to-end suites.
`release-draft.mjs --publish` publishes the draft, as the latest release for a stable tag and as a pre-release for an `-rc.N` tag, only after that final read, and only when every one of those release gates passed ([CONTRIBUTING.md](../../CONTRIBUTING.md#releases)); without `--publish` it prepares the draft only.
Its source guard does not establish that the repository setting is on; verify it before release work.
