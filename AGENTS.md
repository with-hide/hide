# Agent Notes

This file routes and keeps the rules that hold everywhere; the reasons and the procedures live in the documents it names.
Read [docs/README.md](docs/README.md) before choosing supporting documents: it says which are current contracts, who owns them in code and tests, and which are historical.
Do not apply superseded architecture decisions, old milestone reports, or old PRD implementation paths to current code.
Update the owning guide and its active references in the same change as the behavior; keep run evidence outside `docs/`.
Edit the sentence that is wrong in place rather than appending a paragraph, and keep every Markdown file within 60 KB: a file over it is split in the same change, as [docs/README.md, Splitting a document](docs/README.md#splitting-a-document) describes, and `scripts/hooks/docs-size-cap.sh`, a `PreToolUse` hook registered like the design-guide hook below, refuses an edit that would grow one past it.
Before changing browser displays, read the table in `docs/BROWSER_DISPLAYS.md`, then the pieces under `docs/browser-displays/` whose Code paths cover what you change, for who owns a page, the `file:` address boundary, and native display verification.
Before calling a change verified, read the table in `docs/VERIFICATION.md`, then the pieces under `docs/verifying/` whose Code paths cover what you verify, for which check proves the claim, the traps that made a check prove nothing, and the native QA tools that can address a candidate app without reaching the operator's.
Before reviewing a change, yours before you open its pull request or anyone else's, read `docs/CODE_REVIEW.md` for the perspectives every review covers (correctness, fragmentation, simplicity, module boundaries, ownership and limits, tests, every agent, system and host, the command line), how a finding is graded, and which grades block a merge.
Before adding or changing a `hide` command or option, read `hided/AGENTS.md` for the one name each thing has, the verb registry, and how a rename keeps its old spelling and its contract entry.
Before writing or changing a test, read the table in `docs/TESTING.md`, then the pieces under `docs/testing/` whose Code paths cover the test you write, for which layer to test at, how to build its fixture, the writing rules that keep it deterministic, the flaky policy, and, for the kind of test you write, its [Playwright e2e](docs/TESTING.md#writing-a-playwright-e2e-test) or [Rust](docs/TESTING.md#writing-a-rust-test) section.

## Repository Layout

- `hided/` - the product daemon and `hide` CLI. It links `hide-core` on an owner thread, serves loopback HTTP (`/`, `/assets`, `/health`) and a token-gated WebSocket for dispatch and snapshot deltas.
- `web/` - the React web shell (Vite, zustand, xterm.js). Build output is `web/dist/` inside this worktree and is gitignored.
- `desktop/` - the Electron desktop host and the only shipped app: the web shell hided serves, in its own macOS window, attached through `hide connect`. The packaged `hide.app` carries `hided`, `hide`, `hide-agent-hooks`, `hide-holder` and the device helper flat in `Contents/Resources`, ad-hoc signed by `pnpm --dir desktop package` and, for a release, signed with the Developer ID certificate and notarized (`docs/BUILD.md`); quitting the host leaves hided running, while the bundled `hide connect` replaces a healthy daemon of another build in the same state folder and an unbundled `hide` refuses that mismatch. Build output is `desktop/dist/` and the app and archive under `desktop/out/`, all gitignored; see `docs/ARCHITECTURE.md`, The desktop host.
- `mobile/` - the Capacitor host of the iOS and the Android app: the phone web app (`web/src/mobile/`) served from the app's own origin with every supported protocol bundle inside it, the Swift package and the Android project (`mobile/android/`) that close the bridge to frames, and the scripts that build them on the Mac mini; see `docs/ARCHITECTURE.md`, The iOS app host and The Android app host, and `docs/BUILD.md`, The iOS app and The Android app.
- `hide-core/` - platform-neutral Rust runtime, an rlib whose owner-thread handle (`hide-core/src/handle.rs`) `hided` drives. It projects the engine's pane topology and owns Hide's UI state; the shell owns neither.
- `hide-kit/` - the install kit and `hide_kit::layout`, the one place every hide-owned path under `~/.hide` is named; see `docs/INSTALL.md`, Where Hide keeps its files.
- `hide-agent-hooks/` - the only code that writes a configuration file the operator owns (each agent runtime's hook file). A separate crate because a `settings.json` write must never sit behind the render lock; read the table in `docs/agent-hooks.md`, then the pieces under `docs/agent-hooks/` whose Code paths cover what you change.
- `hide-platform/` - the operating-system layer under every other crate: what differs between macOS, Linux and Windows is written here once and checked by contract tests that run on all three; today the local stream (`ipc`) that nodes, holders and hooks talk over, the processes (`process`: the one child-start helper and what the kernel says about a pid), the files (`fs`: private files and folders, locks, atomic replacement, links, file identity, a folder below a trusted one reached with no link), how a path is spelled between machines (`path`: `/` between names on every system, converted to a native path only on the machine that owns it), and whose name macOS asks the user's consent under (`privacy`: the app's, for a core and a pane holder that run with no app above them; nothing on Windows and Linux). It has no hide dependencies and keeps no state of a caller's; the things it remembers are the login shell's `PATH` (`programs`), a fact about the account keyed by the shell and home it was read for, so the kit, Hide AI and a device helper share one answer instead of each starting the operator's shell, the open-file limit the process started with before it raised its own (`process`), which a resident child starts with, and the process's one diagnostic sink (`diagnostic`): the log the role that owns the process installs once, `hide_core::diagnostics::emit` in the daemon and the link's forward in a device's node, so a record from the platform layer, the kit, the node host or a peer link lands in that role's log, with a write to stderr that ignores its failure until then; see `docs/ARCHITECTURE.md`, The platform layer.
- `hide-ai/` - the provider boundary for background AI features, backed by the user's own logged-in CLIs; read the table in `docs/AI_PROVIDERS.md`, then the pieces under `docs/ai-providers/` whose Code paths cover what you change.
- `workspace-hack/` - no code: kept by `cargo hakari`, it turns on the union of every member's features for each third-party crate, so every cargo command builds a dependency once; see `docs/BUILD.md`, One feature set per dependency.
- `hide-shell/` - how a shell reads one command line (words, quotes, lists, redirections, heredoc bodies), in the syntax of a POSIX shell or of PowerShell (`Syntax`, the one type that names a shell's kind), shared by the hooks, which read a call before it runs, and `hide-session`, which reads the calls a session file recorded; it reads text only. Its `retired` module is the `hide` command line's retired-words table, the one place `hided`'s parser, `hide-session`'s thread reader and `hide-desk`'s step reader read an old spelling as the command it is now (`hided/AGENTS.md`, Renaming).
- `hide-screen-rules/` - how an agent's state is read from its screen: Herdr's agent detection rule grammar, limits, compiler and evaluator, over rules a caller hands in (an agent definition's `[screen]`), never a download; the agent definition files themselves are `hide-agent-adapter/agents/*.toml`, read by `hide_agent_adapter::definition`. See `docs/ARCHITECTURE.md`, Agent definition files.
- `hide-vt/` - the terminal parser the pane holder links: Herdr's libghostty-vt binding, renamed, built by Zig from inputs `scripts/prepare-vt-inputs.py` downloads once and checks against `hide-vt/build-inputs.json`. See `docs/BUILD.md`, The terminal parser and Zig, and `hide-vt/PATCHES.md`.
- `hide-holder/` - a pane's holder: one resident program per pane that keeps its PTY, program and parsed terminal and serves one node connection at a time; `hide-holder-protocol/` is what a node and a holder say to each other, and the only holder crate a node links. The PTY comes from `vendor/portable-pty` (Herdr's patched copy plus Hide's changes, `PATCHES.md`); the version folders a holder runs from are `hide_kit::holders`. Every pane runs in one: every package carries `hide-holder` (and on Windows its pinned ConPTY runtime in `holder-conpty`), and every node starts and adopts them (`hide-node/src/terminal/holder.rs`) for the core's own engine (`hide-core/src/engine/own/`), the engine every daemon runs. See `docs/ARCHITECTURE.md`, The pane holder and The core's own engine.
- `hide-relay-protocol/` - the shared mobile relay routing, device admission, Noise NK sessions and QR v2 contract, linked by native Rust and compiled to WASM for the phone; see `docs/RELAY_PROTOCOL.md`.
- `hide-peer-protocol/` - what two machines that each run Hide say to each other on their one connection: the hello and its versions, the stream kinds and their priorities, the pairing, revoke and management messages, what the two machines' cores say to each other on their own stream (`core`, handled only in `hided/src/peer_core.rs`), the events one core hands another, a guest node's launch contract with its folder and socket names, and the tap; `contracts/peer-link.json` is written from it and a test holds the two equal. `hide-peer/` is that connection above any transport: the machine key, the grant and known-host stores (saved before they take effect), each direction's generation gate, the dial rule, the event inbox, a loopback transport for tests, and the link multiplexer (`mux`): its streams are a peer pipe's and every node link's carrier once the node greeted its core (`hide-node/src/streams.rs`), where a writer waits for its reader, and its link form is the attach role's. `hide-peer-iroh/` is the only crate that links iroh and noq, an endpoint behind `hide_peer`'s `PeerTransport` that the core role opens in `hided/src/peer_host.rs` only on a machine that is paired, sharing itself or adding a machine; `scripts/check-iroh-stays-behind-the-seam.py` keeps every other member off them. See `docs/ARCHITECTURE.md`, The peer connection.
- `hide-session/` - shared local Claude and Codex session location, incremental and backwards page reading, and conversation parsing used by the core's label worker, the core usage fallback and the phone's conversation, and every supported agent's session read as ACP session updates (`thread`); `tests/it/adapters.rs` is each agent reader's contract and `tests/it/thread.rs` each thread converter's.
Agent registration, spawning and lineage are owned by the core, in `hide-core/src/coordination/`; read the table in `docs/delivery.md` and in `docs/status-model.md`, then the pieces under `docs/delivery/` and `docs/status-model/` whose Code paths cover what you change.
Agent labels are made by the core, in `hide-core/src/labels/`; see `docs/task-identity.md` in with-hide/hide-private.

## Every Agent And Feature On Every System

Every agent Hide supports and every feature works on macOS, Windows and Linux; design and deliver the Windows and Linux forms with the macOS one, not after it.
It works the same on a pane of a connected device as on one of this machine, so design and check a feature's device form with it too: a pane's screen, input, selection and clipboard cross the device link, and what reaches the program, or leaves it, on the device is not what reaches the operator's machine.
A system-specific difference is written once in its layer (`hide-platform` for the Rust side, `desktop/src/main/` for the desktop host) and proved on that system's CI lane, not assumed from macOS.
A gap, on a system or on a device, is allowed only as a cell in `docs/INSTALL.md`, What each system supports, with its reason and what would close it, changed in the same pull request as the behavior.

## Explaining To The Operator

When you tell the operator about a problem and its fix, in a reply, a letter or a pull request's `Summary`, say in plain words what is wrong and what changes, core first and short.
Leave out the technical detail and the comparison of alternatives unless the operator asks for them; a pull request keeps the files to watch and the proof in its folded `Risky files` and `Evidence` blocks.

## Private Design Documents

The core design of missions and of the main services is owned by documents in with-hide/hide-private's `docs/` folder: missions (`missions.md`), session plans (`plans.md`), task identity and delegated escalation (`task-identity.md`), Project Memory (`project-sessions-and-memory.md`), Desk (`desk.md`), the Hide AI tool (`hide-ai-tool.md`), the 태스크 list, 보기 slot and PR list (`tasks-and-pr-list.md`), the suggestion investigation (`suggestion-investigation.md`), the measured performance figures (`performance-results.md`), how a Conductor runs a mission (`mission-operations.md`) and the security and ownership specification of the connection between two Hides (`device-connection-security.md`); [docs/README.md](docs/README.md) maps each to the public section that points at it.
A public pull request that changes behavior one of them owns comes with a paired with-hide/hide-private pull request that updates it, and the two name each other; a public file may name a private path and section, never restate its content.

## Working Beside Open Pull Requests

Other agents' pull requests are open while you work, and a green pull request that a merge then breaks waits through `verify` again; `CONTRIBUTING.md`, Starting work beside open pull requests, owns the rule and the measurements.
Do these three things, at these three moments, on every task; `python3 scripts/merge-order.py` reads git and GitHub as they are now and answers each with one `Do:` line.

1. Before the first line of code: start on an open pull request's branch, and open yours with `--base <that branch>`, only when the work needs what that pull request adds (an API, state, schema or contract); work that only might touch the same files starts from main, like work that does not.
2. After the first push: run `python3 scripts/merge-order.py <number>` (or `--branch <name>` before the pull request exists) and act on its `Do:` line and nothing else; `Stay as you are` is the usual answer, and a stack is only ever joined by merging the layer below, never by rebasing and never by merging main into an upper layer.
3. Before a merge, the lead only, and this includes a merge `/ship` is about to make: run `python3 scripts/merge-order.py` with no argument first and add the green pull requests to the merge queue in the order it prints (`gh pr merge <number> --match-head-commit <head>`); a delegated session never merges.
   [`.claude/skills/merge-green/SKILL.md`](.claude/skills/merge-green/SKILL.md) is that procedure step by step, for any agent runtime: the queue checks each one on main with the ones ahead of it and merges it, without asking the operator again, and the merged branch's worktree is removed.

A documents-only overlap (`*.md`, `*.pen`, `site/`) never stacks; it is resolved once, by merging main right before the merge.

## Issues

Every issue about Hide's code lives in the public with-hide/hide, so a contributor reads the same issues a maintainer does: user bug reports and feature requests through their forms, and development issues (flaky tests, nightly failures, the agent canary, follow-ups) beside them.
CI files its own under the `quarantine`, `nightly-failure` and `agent-canary` labels ([docs/TESTING.md](docs/TESTING.md#flaky-tests)); an agent opens one with the Development issue form's headings and the `development` label (`gh issue create --repo with-hide/hide --label development`, or the `issue` skill, which reads that form).
A pull request that ends one names it, `Closes #N`.

## Before Opening A Pull Request

`main` takes pull-request merges only, and the `verify` workflow has to pass; this repository currently uses merge commits, and no one, maintainer included, can push around branch protection.
A green pull request does not need the latest main to merge: the merge queue checks it on main as it is then, with the pull requests queued ahead of it.
When main's push run fails, follow `CONTRIBUTING.md`, When main's push run fails: it owns the merge freeze, the rule that a failure only in macOS jobs or only in Windows jobs does not freeze merges, and the full verification required before release.
`CONTRIBUTING.md` lists every gate with its local command, in the pieces its table names under `docs/contributing/` (read the table, then `ci-gates.md` for a gate); run the lanes the diff touches before opening the pull request, and change a gate that is wrong in the same pull request with the reason in the description.
While you wait for CI, keep a background watch on the run and act when it ends; `CONTRIBUTING.md`, Waiting for CI, owns the commands.
Commit subjects and pull request titles take the form `<type>: <imperative sentence>` in English, such as `fix: keep a named tab when its last agent closes`, even when the operator writes in Korean; `CONTRIBUTING.md`, Commit messages and attribution, owns the types and the rule.
Write the template in English, in the order a reviewer reads it: above the fold `Summary` (`Problem`, then a `Before → After` table of what the user gets, the screen and the flow), `Decide`, `Hard to undo` and `Not verified`, plus `Accountability` from a contributor outside the maintainers; below it the folded `Evidence`, `Tests` (`Layer`, `Catches`, `Repeat`, `Waits`, only when the diff adds or changes a test), `Risky files` and `Verification record` blocks; answer from the diff, not from intent, and delete the lines that do not apply rather than filling them with "N/A".
A pull request whose diff touches a screen (`web/src`, `site/`, `design/`) shows it: crop the candidate's panel, upload it with `node ~/.claude/skills/ship/scripts/prd_ship.js screenshots --no-run --file <png> --caption "<one line>"` (a PRD run drops `--no-run`), and put the image it prints in the `Screen` row of the `Before → After` table; when there is a reason to show nothing, write it as one line `No screenshot: <reason>` for the reviewer to judge.
`scripts/check-pr-screenshots.py` runs in `verify` and refuses the silent omission, and a body edit reruns it; `CONTRIBUTING.md`, CI gates, owns the rule.
A pull request that adds a main feature, one a release will show in What's new, brings that feature's What's new scene, its practice chapter and its measure, the usage-statistics event that counts its use, so the release can show it working, let the user try it and see whether it is used; `CONTRIBUTING.md`, A main feature brings its practice, its scene and its measure, owns the rule.
The reasons this repository has been burned by stay behind the folded `Risky files` list (runtime mutex, snapshot wire, ownership, engine contract, failure path, high-frequency path); machine facts such as SHAs, suite output and evidence hashes go in the folded `Verification record` block at the end, which `/ship` fills.

## Evidence Belongs Outside The Repository

Screenshots, traces, sample output, run logs, browser profiles, and verification transcripts are run artifacts, not source, and they do not belong in a commit.
They once did: an evidence tree reached 123 MB and carried a browser profile with cookies and screenshots showing the workstation's home directory, and it is still reachable from `origin/main`, so treat everything that was in it as public.

- Write run artifacts under `agents/runs/<slug>/`, which is local-only, so nothing there can reach a commit by accident.
- Never add a path under `docs/verification/` or `docs/screenshots/`; `check-no-workstation-identity.sh` refuses them even past a `git add -f`, and refuses a browser profile file by shape.
- When a document needs to cite evidence, state the finding and how it was measured; do not commit the artifact so a path can be linked.
  A verification claim is proven to the person reading the run, in the receipt and the run directory, not to the repository.

## Build Output Belongs To Its Worktree

`docs/BUILD.md` owns the reasons, in the pieces under `docs/build/` whose Code paths cover what you change (read the table first); these are the rules.

- No build directory is ever shared between worktrees: cargo names artifacts by workspace-relative path, so two checkouts sharing one read each other's build as fresh, and its lock serializes the parallel builds worktrees exist for.
- The release binaries are `target/release/{hided,hide,hide-agent-hooks}` inside the worktree that built them; `desktop/scripts/package.mjs` reads that fixed path, so never redirect a release build with `CARGO_TARGET_DIR` or `--target-dir`.
- Every build lands inside the worktree, cargo in `target/`, the web shell in `web/dist/`, the desktop host in `desktop/dist/` and the packaged app in `desktop/out/`, all ignored; removing the worktree is the whole cleanup, and nothing under `/tmp` belongs to a checkout.
- `scripts/verify-cargo.sh` and `scripts/verify-web.sh` are the only Rust and web verification entrypoints; a check script calls them rather than cargo or pnpm directly.
- Every script that calls cargo sources `scripts/toolchain-env.sh`, so an isolated HOME reuses the machine's toolchain; without it rustup installs a private 1.4 GB copy and exits 0.
- The PRD harness binds `scripts/verify-cargo.sh`, because a verify command runs with no shell and an `ENV=value cargo ...` binding fails with ENOENT at verify time.
- `[profile.dev] incremental = false` is deliberate: an agent worktree is built a few times and discarded, which never repays an incremental cache.
- A debug build stays small (`docs/BUILD.md`, A debug build is kept small): the dev profile carries no debug info, a dependency or feature change is followed by `cargo hakari generate` and `cargo hakari manage-deps --yes`, no member feature exists only for tests, and a crate's integration tests are modules of its one `tests/it` binary.
- Removing the worktree takes the cache with the work; a worktree kept alive after its branch lands keeps its cache alive too.
  Remove a checkout Hide shows with `hide checkout remove <path>`, which closes its workspace and panes first; a raw `git worktree remove` leaves them open on a folder that is gone (`docs/delivery.md`, Removing a worktree).
- The root checkout stays on `main`; every branch is worked on in its own sibling worktree directory.
  `scripts/hooks/root-worktree-main-only.sh` is a `PreToolUse` hook (registered for Claude Code in `.claude/settings.json`, for Codex in `~/.codex/hooks.json`) that refuses a `git checkout`/`git switch` off `main` in the root worktree and answers with the `git worktree add` form to use instead.

## The Installed App Is The Operator's

`/Applications/hide.app` is the copy the operator works in, and a live check against it is only as good as knowing which build it is.
On 2026-09-27 one session replaced it with a build that predated a merged fix, deleted the backup bundles beside it, and a second session spent an hour proving the fix was gone.

- Replace `/Applications/hide.app` only when the operator asked for it in the session doing the replacing; another session's approval, a PRD, or a verification plan is not that authority.
- Keep the bundle you replace as `/Applications/hide-previous-<version>.app.bak`, and never delete a `.bak` another session left; the version is `CFBundleShortVersionString` in its `Contents/Info.plist`.
- Before a live check, read the installed `Contents/Info.plist` version and `hide version` (its version and commit) from its `Contents/Resources`, and say in the run record which build answered.
- Launch it with the `HIDE_*` variables stripped from the launching shell (`env -u HIDE_STATE_DIR … open /Applications/hide.app`): a shell that set one, such as `HIDE_STATE_DIR` for an isolated run, points the app at that state folder rather than the one a Dock launch finds.
- Package without `HIDE_VERSION`: the script names a local build `<newest release>-main.<commit>`, such as `0.4.0-main.f77c2a43`, and only a release sets `HIDE_VERSION` (`docs/BUILD.md`).

## Runtime Architecture

Before changing anything under `hide-core/`, `hided/` or `desktop/`, read the table in `docs/ARCHITECTURE.md` and then the records under `docs/adr/` whose Code paths cover the files you change (in a split record, its table and then the pieces whose Code paths cover them); together they own the reasons behind these boundaries, and `docs/adr/0001-record-architecture-decisions.md` says how a record is written and replaced.
A change to behavior a record covers edits that record in place in the same pull request; a change that reverses its decision adds a new record and marks the old one `Superseded by NNNN`, as 0001 says.

- The core owns all state behind one `Mutex<Runtime>`; the shell dispatches typed events in and pulls one snapshot out when the notifier announces, and holds no authority of its own.
- The engine (the core's own, `hide-core/src/engine/own/`, over each pane's holder) owns pane existence, split geometry, zoom, cwd, agent lifecycle and the PTY; the core owns each checkout's visible tab, the keyboard focus pane, panel visibility and text scale, and changes those on the event that asked for it, telling the engine afterwards.
  While that notification is pending, the engine's move is read as confirmation; a refusal or a timeout keeps the core's value and records a diagnostic.
  The core is the one owner of the keyboard pane: a pane focus the engine makes on its own (a split's, a close's or a zoom's side effect, a pane whose program ended, a frame from before the core's last move) is never followed while the core's pane is still in that tab; the core keeps its pane and tells the engine again (`pane.focus.corrected`), and takes the engine's pane only where its own has left the tab (operator decision 2026-12-01).
  A zoom, split, resize, pane close or new tab Hide asked for is drawn before the engine's layout confirms it, and the engine's layout replaces the drawing; each terminal's grid follows the rectangle drawn for it at once, because the PTY size is the controller client's and never the engine layout's (`docs/ARCHITECTURE.md`, Drawn ahead of the engine).
  Each tab runs one geometry operation at a time with at most eight waiting, and a refusal drops the line behind it; keys typed before a new pane exists are held by the node that holds the pane up to 64 KiB per holder and 3 s per key; fork input waits until the fork ends for up to 30 s and reported cap failures.
- The notifier announces once per burst, and `Core::snapshot_delta_payload` (`hide-core/src/handle.rs`) clears its latch **before** it takes the lock; clearing it after the read would swallow a change that landed during the read.
  Launch creates the core once, after the runtime resolution has finished, and never replaces it.
- A user action is one event, not a sequence: dispatch is fire-and-forget, so four events would arrive as four frames and a refusal partway would leave the screen half moved.
- A path outside every registered checkout never reaches the core; the shell hands it to macOS and reveals rather than opens anything executable.
- A delegated child pane is moved to its own tab, never split into the operator's pane, and a Hide Bot thread's session is split into its thread's tab in its bot's group by that same step (ADR 0066, A thread's tab); an agent spawned beside its caller (`hide agent spawn --beside`, `docs/delivery.md`) is the operator's root, never a delegated child, and an ordinary delegated row can only be Working or Seen, with the six core-owned escalation causes in `docs/task-identity.md` in with-hide/hide-private as the explicit exception; a descendant's demand or completion turns its ancestors unread and nothing else on the parent moves; `docs/status-model.md` owns the ownership axis, the descendant badge and that rule.
- An attach lives only while its tab is among the last five shown (`ATTACHED_TAB_LIMIT`); a released pane keeps its projection entry as `released`, because a missing entry reads as a failure.
- Design principle #13 governs what reaches the screen: a failure the operator cannot act on goes to the diagnostic log, and an alert, a banner, or a sheet is a PRD decision, not a default.

## Herdr Source

Hide no longer runs Herdr: the core's own engine (`hide-core/src/engine/own/`, over each pane's holder) runs every pane.
When the own engine is stuck, or behaves differently from what Herdr did, read Herdr's source at its last pinned release ([herdrdev/herdr](https://github.com/herdrdev/herdr), tag `v0.9.5`) before designing a fix, and follow it where it fits; a pull request that goes another way asks for that call in `Decide`.
Read it with `gh api` or a shallow clone under your own `agents/runs/`, and delete the clone when done.

## Performance Guide

Before diagnosing, changing, reviewing, or verifying terminal responsiveness, rendering, scrolling, selection, resize, tab switching, CPU, memory, snapshots, or attach behavior, read the table in [docs/PERFORMANCE_TESTING.md](docs/PERFORMANCE_TESTING.md), then the pieces under `docs/performance/` whose Code paths cover what you change, and [docs/performance/procedure.md](docs/performance/procedure.md) in full before any measurement.
Together they own the reproduction procedure, the isolation checklist, the measurement boundaries, the invariants a fix has to preserve, and the regression ownership table; historical run measurements are not acceptance thresholds.

- Explain the added work per input, the notification fan-out, and the pending-work bound before adding anything to a high-frequency path; publish only actual state transitions, and never drop input to do so.
- The session-sync thread that applies the engine's events never blocks: a socket read that opens its own connection, a subprocess, an HTTP request or an fsync runs on a worker or a save thread, and a publish whose catalog inputs did not move repeats no catalog build, purpose sync or path resolution.
- No subprocesses, blocking I/O, or large serialization under `Mutex<Runtime>`: `snapshot_delta_payload` takes owned data under the lock and `serialize_snapshot_delta` serializes outside it, and `ChangeNotifier` announces once per burst.
  No per-tick or per-tab git forks: the catalog reads repository facts from what the core's own node answers about its paths (`Call::PathFacts`, read from the repository's own files there, never from a `git` process), asked off the lock.
- Report idle and driven measurements separately, with the load and workload recorded for each.
- Native verification targets one precisely identified candidate PID/window and an isolated state folder (`HIDE_STATE_DIR`); the operator app may remain running. Never quit, restart, focus, or manipulate the operator's app, panes, or server for QA without explicit coordination. Prefer background exact-window capture; see `docs/performance/procedure.md` for isolation and foreground-interaction boundaries.

<!-- harness:agents-namespace:start -->
## Harness Namespace (`agents/`)

This project uses the engineering-harness PRD pipeline. Agent-facing assets live in one visible namespace.

**The entire root `agents/` namespace is local-only, including approved PRDs and configuration.**
`.gitignore` carries one anchored line, `/agents/`, which ignores the top-level harness namespace and nothing else.
The anchor matters: the unanchored form also matched `.claude/agents/`, which silently made a committed subagent definition uncommittable.
Nothing under root `agents/` may be force-added.
`scripts/check-harness-ignore-anchor.sh` requires zero indexed paths there, including newly staged files, and keeps `.claude/agents/` outside the ignore rule.
Preserve local originals when removing existing paths from Git tracking; do not delete the namespace or rewrite history as part of that operation.
Ignoring and untracking current files do not remove older public commits or release assets.

Approved PRDs remain local implementation contracts.
A public pull request states the reviewable behavior, scope, decisions and acceptance evidence in its body and owning guides, without copying private interview logs, configuration or run artifacts.
Never force-add evidence to make a local path linkable; see `Evidence Belongs Outside The Repository`.

- `agents/prd/` - PRD contracts, human-approved before implementation, retained locally.
- `agents/interview/` - interview sources (`qa-log.md`), the canonical record behind a PRD.
- `agents/rules/` - learned rules: `INDEX.md` is the ledger, `invariants/` hold machine-checked rules (trigger globs + executable check) that gate delivery, `pending/` holds lessons that have not landed yet.
- `agents/runs/` - per-run state and evidence (gate verdicts + implement state under one `agents/runs/<slug>/`), never hand-edited. This is also where run artifacts go; see `Evidence Belongs Outside The Repository`.
- `agents/quick/` - quick lane state and evidence (generated contract, receipt, verify verdict, evidence blobs), never hand-edited.
- `agents/config.json` - pipeline configuration.

Conventions:

- AGENTS.md is the main agent context file; CLAUDE.md is always a symlink to it.
- Before planning work that touches files matched by a rule trigger, consult `node ~/projects/sasu/cli/dist/cli.js rules relevant --paths <files>` or read `agents/rules/INDEX.md`.
- Rules are added through `rules add` (never hand-edit the ledger); every rule cites evidence from a real run or incident.
<!-- harness:agents-namespace:end -->

## Design Reference

Before changing any surface a user looks at, read the table in [docs/UI_BEHAVIOR.md](docs/UI_BEHAVIOR.md), then the pieces under `docs/ui-behavior/` whose Code paths cover what you change; together they own what the UI does.
Read [docs/DESIGN_GUIDE.md](docs/DESIGN_GUIDE.md) before changing a screen or a token; it says which part to build from and the rules that keep screens alike, and a `PreToolUse` hook (`scripts/hooks/design-guide-first.sh`, registered for Claude Code in `.claude/settings.json` and for Codex in `~/.codex/hooks.json`) refuses the first such edit of a session until it has been read.
Read [docs/DESIGN_WORKFLOW.md](docs/DESIGN_WORKFLOW.md) before making a design change; it owns how a change moves from proposal to a shipped PR and how it is visually reviewed.
Numeric authority is `design/tokens.json`, and code authority is `web/src/components/ui` and `web/src/components`.
`scripts/gen-tokens.mjs` writes `web/src/tokens.css` and `web/src/generated/accents.ts` from the tokens.
Run `node scripts/check-design-contract.mjs` before delivery; it is the entrypoint `design-contract.yml` runs.

The public checkout builds and passes its gates without any design tool or private repository.
The production gallery and isolated app captures are the visual reference and the review evidence, following [DESIGN_WORKFLOW.md](docs/DESIGN_WORKFLOW.md).
