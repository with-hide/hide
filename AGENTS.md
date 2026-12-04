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
Before changing code under `hide-core/`, `web/` or `desktop/`, read that folder's `AGENTS.md` for its working conventions.
Before writing or changing a test, read the table in `docs/TESTING.md`, then the pieces under `docs/testing/` whose Code paths cover the test you write, for which layer to test at, how to build its fixture, the writing rules that keep it deterministic, the flaky policy, and, for the kind of test you write, its [Playwright e2e](docs/TESTING.md#writing-a-playwright-e2e-test) or [Rust](docs/TESTING.md#writing-a-rust-test) section.
Before changing any surface a user looks at, read the table in [docs/UI_BEHAVIOR.md](docs/UI_BEHAVIOR.md), then the pieces under `docs/ui-behavior/` whose Code paths cover what you change; together they own what the UI does.
Read [docs/DESIGN_GUIDE.md](docs/DESIGN_GUIDE.md) before changing a screen or a token, for which part to build from and the rules that keep screens alike; a `PreToolUse` hook (`scripts/hooks/design-guide-first.sh`, registered for Claude Code in `.claude/settings.json` and for Codex in `~/.codex/hooks.json`) refuses the first such edit of a session until it has been read.
Read [docs/DESIGN_WORKFLOW.md](docs/DESIGN_WORKFLOW.md) before making a design change, for how it moves from proposal to a shipped pull request, how it is visually reviewed, the token and code authorities, and `node scripts/check-design-contract.mjs`, run before delivery.
The core design of missions and of the main services is owned by documents in with-hide/hide-private's `docs/` folder, listed in [docs/README.md](docs/README.md), Current sources of truth; a public pull request that changes behavior one of them owns comes with a paired with-hide/hide-private pull request, and a public file may name a private path and section, never restate its content.
Every issue about Hide's code lives in the public with-hide/hide; [docs/contributing/pull-requests.md](docs/contributing/pull-requests.md#how-to-help), How to help, owns the issue forms and their labels, and an agent opens one with the Development issue form and the `development` label.

## Repository Layout

Each entry says what a folder is and where its detail lives; the detail belongs there, not here.

- `hided/` - the product daemon and the `hide` CLI, which serve the core to the shells over loopback HTTP and a token-gated WebSocket; `hided/AGENTS.md`, and `docs/ARCHITECTURE.md`, hided and the WebSocket boundary.
- `web/` - the React web shell (Vite, zustand, xterm.js); `web/AGENTS.md`.
- `desktop/` - the Electron desktop host and the only shipped app: the web shell hided serves, in its own window, attached through `hide connect`; `desktop/AGENTS.md`, and `docs/ARCHITECTURE.md`, The desktop host.
- `mobile/` - the Capacitor host of the iOS and the Android app around the phone web app (`web/src/mobile/`); `docs/ARCHITECTURE.md`, The iOS app host and The Android app host, and `docs/BUILD.md`, The iOS app and The Android app.
- `hide-core/` - the platform-neutral Rust runtime, an rlib whose owner-thread handle (`hide-core/src/handle.rs`) `hided` drives; `hide-core/AGENTS.md`, and Runtime Architecture below.
- `hide-kit/` - the install kit and `hide_kit::layout`, the one place every hide-owned path under `~/.hide` is named; `docs/INSTALL.md`, Where Hide keeps its files.
- `hide-agent-hooks/` - the only code that writes a configuration file the operator owns (each agent runtime's hook file); the table in `docs/agent-hooks.md`, then its pieces under `docs/agent-hooks/` whose Code paths cover what you change.
- `hide-platform/` - the operating-system layer under every other crate, with no hide dependencies: what differs between macOS, Linux and Windows is written here once and checked by contract tests on all three; `docs/ARCHITECTURE.md`, The platform layer.
- `hide-ai/` - the provider boundary for background AI features, backed by the user's own logged-in CLIs; the table in `docs/AI_PROVIDERS.md`, then its pieces under `docs/ai-providers/` whose Code paths cover what you change.
- `workspace-hack/` - no code: kept by `cargo hakari` so every cargo command builds a dependency once; `docs/BUILD.md`, One feature set per dependency.
- `hide-shell/` - how a POSIX shell or PowerShell reads one command line, text only, for the hooks and `hide-session`, with the `hide` command line's retired-words table (`retired`); its `src/lib.rs`, and `hided/AGENTS.md`, Renaming.
- `hide-screen-rules/` - Herdr's agent detection rule grammar and evaluator, which read an agent's state from its screen by the rules an agent definition's `[screen]` hands in; `docs/ARCHITECTURE.md`, Agent definition files.
- `hide-vt/` - the terminal parser the pane holder links, Herdr's libghostty-vt binding built by Zig; `docs/BUILD.md`, The terminal parser and Zig, and `hide-vt/PATCHES.md`.
- `hide-holder/` - a pane's holder, one resident program per pane that keeps its PTY (`vendor/portable-pty`, Herdr's patched copy) and parsed terminal, with `hide-holder-protocol/` the only holder crate a node links; `docs/ARCHITECTURE.md`, The pane holder and The core's own engine.
- `hide-relay-protocol/` - the shared mobile relay routing, device admission, Noise NK sessions and QR v2 contract, linked by native Rust and compiled to WASM for the phone; `docs/RELAY_PROTOCOL.md`.
- `hide-peer-protocol/`, `hide-peer/`, `hide-peer-iroh/` - what two machines that each run Hide say to each other (`contracts/peer-link.json` is written from it, and a test holds the two equal), that connection above any transport, and the only crate that links iroh and noq (`scripts/check-iroh-stays-behind-the-seam.py`); `docs/ARCHITECTURE.md`, The peer connection.
- `hide-session/` - reads every supported agent's local session files, incrementally and backwards, as conversations and as ACP session updates (`thread`), with `tests/it/adapters.rs` and `tests/it/thread.rs` as its readers' contracts; its `src/lib.rs`, and `docs/adr/0021-agent-labels.md`.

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

## Working Beside Open Pull Requests

Other agents' pull requests are open while you work: start from main unless the work needs what an open pull request adds, then run `python3 scripts/merge-order.py` after the first push and, the lead only, before a merge, and act on its `Do:` line; a delegated session never merges.
A documents-only overlap (`*.md`, `*.pen`, `site/`) never stacks; it is resolved once, by merging main right before the merge.
`CONTRIBUTING.md`, Starting work beside open pull requests and Which green pull request merges first, owns the three steps, when work stacks, the measurements and the merge procedure (`.claude/skills/merge-green/SKILL.md`).

## Before Opening A Pull Request

`main` takes pull-request merges only, and the `verify` workflow has to pass; this repository currently uses merge commits, and no one, maintainer included, can push around branch protection.
`CONTRIBUTING.md` owns the rest, in the pieces its table names under `docs/contributing/`: the lanes to run first, the template and the order a reviewer reads it in, the `<type>: <imperative sentence>` title in English, waiting for CI, the merge queue, and what to do when main's push run fails.
A pull request whose diff touches a screen (`web/src`, `site/`, `design/`) shows it, uploaded with the `ship` skill's `screenshots` command, or says `No screenshot: <reason>`, and `verify` refuses one that does neither; `docs/contributing/pull-requests.md`, Before you open a pull request, owns the steps.

## Leave The Machine And The Repository As You Found Them

- **Build Output Belongs To Its Worktree**: every build lands inside the worktree that made it and is never shared or redirected, and `scripts/verify-cargo.sh` and `scripts/verify-web.sh` are the only Rust and web verification entrypoints; read the table in `docs/BUILD.md`, then the pieces under `docs/build/` whose Code paths cover what you change.
- The root checkout stays on `main`, and every branch is worked on in its own sibling worktree; remove a checkout Hide shows with `hide checkout remove <path>`, never a raw `git worktree remove` (`docs/delivery.md`, Removing a worktree).
- **The Installed App Is The Operator's**: replace `/Applications/hide.app` only when the operator asked for it in the session doing the replacing, keep what you replace, and say which build answered a live check; `docs/dev-runtime.md`, The installed app is the operator's, owns the steps and the incident behind them.
- **Evidence Belongs Outside The Repository**: screenshots, traces, sample output, run logs, browser profiles and verification transcripts go under local-only `agents/runs/<slug>/`, never into a commit; `docs/contributing/pull-requests.md`, Evidence, owns why and how a document cites a finding instead.

## Runtime Architecture

Before changing anything under `hide-core/`, `hided/` or `desktop/`, read the table in `docs/ARCHITECTURE.md` and then the records under `docs/adr/` whose Code paths cover the files you change (in a split record, its table and then the pieces whose Code paths cover them); together they own the reasons behind these boundaries, and `docs/adr/0001-record-architecture-decisions.md` says how a record is written and replaced.
A change to behavior a record covers edits that record in place in the same pull request; a change that reverses its decision adds a new record and marks the old one `Superseded by NNNN`, as 0001 says.
`scripts/check-shell-structure.py` fails when this section or the Performance Guide below stops saying the phrases it holds.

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
- A delegated child pane is moved to its own tab, never split into the operator's pane; an agent spawned beside its caller (`hide agent spawn --beside`, `docs/delivery.md`) is the operator's root, never a delegated child, and an ordinary delegated row can only be Working or Seen, with the six core-owned escalation causes in `docs/task-identity.md` in with-hide/hide-private as the explicit exception; a descendant's demand or completion turns its ancestors unread and nothing else on the parent moves; `docs/status-model.md` owns the ownership axis, the descendant badge and that rule.
- An attach lives only while its tab is among the last five shown (`ATTACHED_TAB_LIMIT`); a released pane keeps its projection entry as `released`, because a missing entry reads as a failure.
- Design principle #13 governs what reaches the screen: a failure the operator cannot act on goes to the diagnostic log, and an alert, a banner, or a sheet is a PRD decision, not a default.

## Performance Guide

Before diagnosing, changing, reviewing, or verifying terminal responsiveness, rendering, scrolling, selection, resize, tab switching, CPU, memory, snapshots, or attach behavior, read the table in [docs/PERFORMANCE_TESTING.md](docs/PERFORMANCE_TESTING.md), then the pieces under `docs/performance/` whose Code paths cover what you change, and [docs/performance/procedure.md](docs/performance/procedure.md) in full before any measurement.
Together they own the reproduction procedure, the isolation checklist, the measurement boundaries, the invariants a fix has to preserve, and the regression ownership table; historical run measurements are not acceptance thresholds.

- Explain the added work per input, the notification fan-out, and the pending-work bound before adding anything to a high-frequency path; publish only actual state transitions, and never drop input to do so.
- The session-sync thread that applies the engine's events never blocks: a socket read that opens its own connection, a subprocess, an HTTP request or an fsync runs on a worker or a save thread, and a publish whose catalog inputs did not move repeats no catalog build, purpose sync or path resolution.
- No subprocesses, blocking I/O, or large serialization under `Mutex<Runtime>`: `snapshot_delta_payload` takes owned data under the lock and `serialize_snapshot_delta` serializes outside it, and `ChangeNotifier` announces once per burst.
  No per-tick or per-tab git forks: the catalog reads repository facts from what the core's own node answers about its paths (`Call::PathFacts`, read from the repository's own files there, never from a `git` process), asked off the lock.
- Report idle and driven measurements separately, with the load and workload recorded for each.
- Native verification targets one precisely identified candidate PID/window and an isolated state folder (`HIDE_STATE_DIR`); the operator app may remain running.
  Never quit, restart, focus, or manipulate the operator's app, panes, or server for QA without explicit coordination.
  Prefer background exact-window capture; see `docs/performance/procedure.md` for isolation and foreground-interaction boundaries.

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
- Before planning work that touches files matched by a rule trigger, consult the harness CLI's `rules relevant --paths <files>` or read `agents/rules/INDEX.md`.
- Rules are added through `rules add` (never hand-edit the ledger); every rule cites evidence from a real run or incident.
<!-- harness:agents-namespace:end -->
