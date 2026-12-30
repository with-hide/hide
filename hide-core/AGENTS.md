# Rust core working conventions

This file covers conventions already established under `hide-core/`.
Runtime Architecture and Performance Guide below hold the architecture, ownership, the runtime mutex, the snapshot wire, and performance invariants for every change under `hide-core/`, `hided/` or `desktop/`; the repository `AGENTS.md` keeps the three of them that hold everywhere and sends those changes here.
Read `CONTRIBUTING.md` for required gates.
Do not copy the gates here.

## Runtime Architecture

Before changing anything under `hide-core/`, `hided/` or `desktop/`, read the table in `docs/ARCHITECTURE.md` and then the records under `docs/adr/` whose Code paths cover the files you change (in a split record, its table and then the pieces whose Code paths cover them); together they own the reasons behind these boundaries, and `docs/adr/0001-record-architecture-decisions.md` says how a record is written and replaced.
A change to behavior a record covers edits that record in place in the same pull request; a change that reverses its decision adds a new record and marks the old one `Superseded by NNNN`, as 0001 says.
`scripts/check-shell-structure.py` fails when this section or the Performance Guide below stops saying the phrases it holds.

- The engine (the core's own, `hide-core/src/engine/own/`, over each pane's holder) owns pane existence, split geometry, zoom, cwd, agent lifecycle and the PTY; the core owns each checkout's visible tab, the keyboard focus pane, panel visibility and text scale, and changes those on the event that asked for it, telling the engine afterwards.
  While that notification is pending, the engine's move is read as confirmation; a refusal or a timeout keeps the core's value and records a diagnostic.
  The core is the one owner of the keyboard pane: a pane focus the engine makes on its own (a split's, a close's or a zoom's side effect, a pane whose program ended, a frame from before the core's last move) is never followed while the core's pane is still in that tab; the core keeps its pane and tells the engine again (`pane.focus.corrected`), and takes the engine's pane only where its own has left the tab (operator decision 2026-12-01).
  A zoom, split, resize, pane close or new tab Hide asked for is drawn before the engine's layout confirms it, and the engine's layout replaces the drawing; each terminal's grid follows the rectangle drawn for it at once, because the PTY size is the controller client's and never the engine layout's (`docs/ARCHITECTURE.md`, Drawn ahead of the engine).
  Each tab runs one geometry operation at a time with at most eight waiting, and a refusal drops the line behind it; keys typed before a new pane exists are held by the node that holds the pane up to 64 KiB per holder and 3 s per key; fork input waits until the fork ends for up to 30 s and reported cap failures.
- The notifier announces once per burst, and `Core::snapshot_delta_payload` (`hide-core/src/handle.rs`) clears its latch **before** it takes the lock; clearing it after the read would swallow a change that landed during the read.
  Launch creates the core once, after the runtime resolution has finished, and never replaces it.
- A delegated child pane is moved to its own tab, never split into the operator's pane, and a Hide Bot thread's session is split into its thread's tab in its bot's group by that same step (ADR 0066, A thread's tab), which also files the tab of a spawn that names a group (`hide agent spawn --group`, `docs/ui-behavior/areas.md`, Agent areas); an agent spawned beside its caller (`hide agent spawn --beside`, `docs/delivery.md`) is the operator's root, never a delegated child, and an ordinary delegated row can only be Working or Seen, with the six core-owned escalation causes in `docs/task-identity.md` in with-hide/hide-private as the explicit exception; a descendant's demand or completion turns its ancestors unread and nothing else on the parent moves; `docs/status-model.md` owns the ownership axis, the descendant badge and that rule.
- An attach lives only while its tab is among the last five shown (`ATTACHED_TAB_LIMIT`); a released pane keeps its projection entry as `released`, because a missing entry reads as a failure.
- Design principle #13 governs what reaches the screen: a failure the operator cannot act on goes to the diagnostic log, and an alert, a banner, or a sheet is a PRD decision, not a default.

## Performance Guide

Before diagnosing, changing, reviewing, or verifying terminal responsiveness, rendering, scrolling, selection, resize, tab switching, CPU, memory, snapshots, or attach behavior, read the table in [docs/PERFORMANCE_TESTING.md](../docs/PERFORMANCE_TESTING.md), then the pieces under `docs/performance/` whose Code paths cover what you change, and [docs/performance/procedure.md](../docs/performance/procedure.md) in full before any measurement.
Together they own the reproduction procedure, the isolation checklist, the measurement boundaries, the invariants a fix has to preserve, and the regression ownership table; historical run measurements are not acceptance thresholds.

- Explain the added work per input, the notification fan-out, and the pending-work bound before adding anything to a high-frequency path; publish only actual state transitions, and never drop input to do so.
- The session-sync thread that applies the engine's events never blocks: a socket read that opens its own connection, a subprocess, an HTTP request or an fsync runs on a worker or a save thread, and a publish whose catalog inputs did not move repeats no catalog build, purpose sync or path resolution.
- No subprocesses, blocking I/O, or large serialization under `Mutex<Runtime>`: `snapshot_delta_payload` takes owned data under the lock and `serialize_snapshot_delta` serializes outside it, and `ChangeNotifier` announces once per burst.
  No per-tick or per-tab git forks: the catalog reads repository facts from what the core's own node answers about its paths (`Call::PathFacts`, read from the repository's own files there, never from a `git` process), asked off the lock.
- Report idle and driven measurements separately, with the load and workload recorded for each.
- Native verification targets one precisely identified candidate PID/window and an isolated state folder (`HIDE_STATE_DIR`); the operator app may remain running.
  Never quit, restart, focus, or manipulate the operator's app, panes, or server for QA without explicit coordination.
  Prefer background exact-window capture; see `docs/performance/procedure.md` for isolation and foreground-interaction boundaries.

## Placement and visibility

- Give a source file one named responsibility and register its module in `src/lib.rs`.
- Keep `lib.rs` as the module and export map; behavior belongs in the owning module.
- Default modules and helpers to private or `pub(crate)`.
- Add a public module or item only when a crate consumer needs that surface.
- Keep the owner-thread handle hided drives in `handle.rs` and re-export only `Core` from `lib.rs`; the crate has no C ABI.
- Reach the panes only through the `Engine` trait in `src/engine/`, whose one implementation is the core's own engine (`src/engine/own/`).
- Extend the existing feature owner instead of adding a second module for the same decision.

## Results and failures

- Return `Result` from work that can fail and add action-specific context where the error crosses a boundary.
- Reuse the owning module's error family.
- Feature-local action pipelines commonly use `Result<T, String>`; transport and service boundaries use their existing typed errors.
- Preserve distinct failure categories when a caller branches on them.
- Reject missing, malformed, or refused state explicitly rather than converting it to an empty success.
- Use `?`, `ok_or_else`, and `map_err` to keep the failing operation visible in the returned message.
- Take a lock with `recover::lock` and start a worker that lives as long as the core with `recover::Resident`: the daemon goes on after a panic, so neither may stop at one (`docs/adr/0006-resident-process-ownership.md`, A panic in the daemon).
- Emit operational diagnostics with `diagnostic!(json!(...))` and a stable `kind` field.
- Include the relevant workspace, tab, pane, checkout, request, or generation identifier when it is already available.
- Keep diagnostic sink and rotation behavior in `diagnostics.rs`.
- Do not add direct printing inside library behavior; stderr writes belong to the diagnostic fallback or an explicit process boundary.

## Tests

[docs/TESTING.md](../docs/TESTING.md) owns what a test asserts, which layer it belongs to, and the flaky policy; this section only places tests inside this crate.

- Put focused unit tests at the end of the owning module in `#[cfg(test)] mod tests`.
- Use a separate `*_tests.rs` file only for a large regression suite that the owning module explicitly includes.
- Put crate-boundary coverage in `hide-core/tests/it/`, as a module of the crate's one integration test binary, and stable input data in `hide-core/tests/fixtures/`.
- Name tests as snake_case statements of the observable result or rejected transition.
- Keep test doubles inside the test module.

## Change discipline

- Do not add style rules that `rustfmt` or Clippy can enforce.
- Keep comments for ownership, safety, protocol gaps, or non-obvious failure behavior.
- When behavior changes, update the current owning guide named by `docs/README.md` in the same change.

`CLAUDE.md` beside this file is a symlink to this file so both supported runtimes load the same nested instructions.
