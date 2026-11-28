# Verification

This guide answers the question asked before a change is called verified: which check proves this claim, and how to run it without touching the operator's work.
It owns only what no other document does: the choice of check, the traps that have made a check prove nothing, the tools for native QA, and device checks.
How a test is written, its fixture included, lives in [TESTING.md](TESTING.md); the gates are listed in [CONTRIBUTING.md](../CONTRIBUTING.md), build identity lives in [dev-runtime.md](dev-runtime.md), and runtime isolation and measurement live in [PERFORMANCE_TESTING.md](PERFORMANCE_TESTING.md).

## Pick the check by the claim

A claim is verified by the check that observes what a caller of the behavior observes; a green `verify` proves only the lanes it ran.

| The change claims | Check | Owner |
| --- | --- | --- |
| Core state, a runtime event, an engine fixture, the hided wire | `bash scripts/verify-cargo.sh test` | [CONTRIBUTING.md: CI gates](../CONTRIBUTING.md#ci-gates) |
| Local mailbox intake, safe doorbells, durable watches and activity privacy | Named library checks plus actual isolated runtime observations | [delivery.md: Verification](delivery.md#verification) |
| Web or desktop logic that needs no window | `bash scripts/verify-web.sh` | [CONTRIBUTING.md: CI gates](../CONTRIBUTING.md#ci-gates) |
| A flow a user performs in the web shell | `pnpm --dir web e2e` | [Before an e2e run](#before-an-e2e-run) |
| A desktop app behavior: window, menu, native view, relaunch, a daemon that goes away | `pnpm --dir desktop e2e` | [BUILD.md: The desktop app](BUILD.md#the-desktop-app) |
| A file the desktop host loads from its own bundle (the status page) | `desktop/e2e/status-page.spec.ts` with `HIDE_E2E_PACKAGED_APP` naming a package | [ARCHITECTURE.md: The desktop host](ARCHITECTURE.md#the-desktop-host) |
| A browser display | The commands in its guide | [BROWSER_DISPLAYS.md: Verification](BROWSER_DISPLAYS.md#verification) |
| A screen matches its approved design | Gallery or isolated candidate captures under the approved conditions | [DESIGN_WORKFLOW.md](DESIGN_WORKFLOW.md#visual-review) |
| Responsiveness, rendering, CPU, or memory | The layered procedure | [PERFORMANCE_TESTING.md](PERFORMANCE_TESTING.md) |
| The installed app carries the fix | A rebuilt package, then the identity checks | [dev-runtime.md](dev-runtime.md), [INSTALL.md](INSTALL.md#verify-the-installed-app) |
| A remote device's behavior | A private daemon and device home | [A device check](#a-device-check) |
| Each supported agent works end to end in Hide | `python3 scripts/agent-journey-check.py` | [Agent journey](#agent-journey) |
| Anything the rows above cannot reach yet | Manual QA on an isolated candidate | [Manual native QA](#manual-native-qa) |

The desktop e2e runs the app from plain files, so it cannot see what only a package does: the status page loaded from `app.asar` under the shipped fuses failed in every package while every e2e passed, so a claim about a file the host loads from its own bundle is proven by a package, not by the dev build.

Run the Rust lanes through `scripts/verify-cargo.sh`, never a bare `cargo test` from an agent's pane: a pane an operator's own Herdr runs carries `HERDR_SOCKET_PATH`, and on 2026-10-02 two daemon tests followed the operator's live Herdr with the real HOME, where the label worker reads the operator's conversations, because the core then took that variable over the socket a test handed it; the core no longer does, it takes its home from hided rather than from the process `HOME`, and the script clears every `HERDR_*` variable first. A Hide pane carries the same kind of handle to the operator's Hide (`HIDE_STATE_DIR`, `HIDE_CAP_REF`, `HIDE_PANE_ID`, `HIDE_INSTALL`, `HIDE_INSTALL_CLI`), and from a pane a bare run failed 104 `hide-kit` tests that read the operator's running daemon (with-hide/hide-private#650); the script clears every `HIDE_*` variable that is not an input a build or a test is given, and a test run's git reads none of the account's settings ([TESTING.md: Run through the entry point](TESTING.md#writing-a-rust-test), rule 10).

For a file-persistence claim, run the platform's public contract and OS fault regressions through `bash scripts/verify-cargo.sh test-scoped -p hide-platform` on each supported system.
The durable writer's regressions observe returned phases and causes, installed bytes and identity, retained cleanup residue, and the private access every durable file gets; unit faults are scoped to the test thread at the OS boundary and exercise the public writer without replacing owned helpers.
A readable file alone proves no durable acknowledgement, and a file-parent barrier does not prove persistence of a newly created ancestor chain or recovery of the caller's state after an uncertain replacement.
The public bootstrap regressions check the 64-component bound, refusal of escape and untrusted paths, retained partial chains after real mkdir or barrier failure, and recovery that checks existing levels again; the supplied ancestor's established durability remains a caller precondition.
On Windows they also show which ancestor the chain passes over: one the account neither owns nor may add to, never one whose flush failed.
The same scoped platform lane exercises guarded launches and captures against real children: stdin payload, both output streams, 64 KiB and 1 MiB limits, inherited-pipe timeout, abrupt owner death with a helper outside its group, and repeated work returning the descendant count to its baseline.
Capture failures must preserve their primary outcome and report unconfirmed cleanup while retaining ownership; local platform timing checks alone do not prove a consumer's complete 1.85-second deadline or native behavior on another operating system.
Existing-anchor regressions establish the canonical chain with real barriers before creating sibling home and state directories, reject links and untrusted leaves without mutation, and preserve identity through a reported barrier failure and explicit recovery that checks the existing chain again.
Windows's pre-mutation `Unsupported` is fail-closed interim behavior, not cross-OS bootstrap completion, and callers must not become ready without an established parent-chain boundary.

A configured nightly matrix proves no executed job, native input or package launch by itself.
Record the actual head, attempt, job URLs, failures and skips; a package smoke with a private HOME or simulated hook does not prove a physical IME, an operator PATH or a real agent session.
The macOS package job (nightly, and a pull request's `package` lane) extracts and checks the actual archive, then runs the existing isolated install-kit and packaged-app tests.
The Windows/Linux package lanes check the real archive's headless daemon/kit behavior, and the Windows lane also opens the unpacked `hide.exe` with its window and keeps a screenshot of the shell it draws (`desktop/e2e/packaged-window.spec.ts`); physical input, and the Linux package's window, still need device evidence.

`hide-platform/tests/it/process.rs` exercises `run_to_end` with a real parent that starts a same-group helper inheriting both outputs and exits 0.
The call must return the parent's code and both markers within the original five-second deadline, with the helper gone; test recovery is armed with that helper's identity before its parent exits.
This regression checks process and pipe ownership, not a native app window or Unix crash containment.

CI retries a failed e2e or Rust test once, so a green lane can hide a test whose first attempt failed.
The `Report flaky and failed tests` step and the open `quarantine` issues say which; read them before claiming a flow verified, and treat a flaky test as unproven ([TESTING.md](TESTING.md#flaky-tests) owns the policy).

A scenario someone would check by hand becomes a spec when it can; [TESTING.md](TESTING.md) says how to write it.
Playwright drives the renderer over its own connection rather than through OS input, so a spec needs no keyboard focus and cannot type into another app.
Manual QA covers what a spec cannot reach yet, and the pull request's Evidence says the check was manual.

## Before an e2e run

- Both suites run built output: `pnpm --dir web e2e` rebuilds `web/dist` and `pnpm --dir desktop e2e` rebuilds `desktop/dist`, but neither builds `target/debug/hided` or `hide`.
  After a merge or checkout that touches `hide-core/` or `hided/`, run `bash scripts/verify-cargo.sh cli` first; a spec that fails on behavior main already has usually means the binary predates the merge.
- A single spec run through `pnpm --dir web exec playwright test` skips the build, so run `pnpm --dir web build` first.
- Spec filters resolve against the package directory: `pnpm --dir web exec playwright test e2e/overview.spec.ts`, never `web/e2e/overview.spec.ts`.
  A wrong filter prints "No tests found" and exits 1, which a pipe into `tail` hides; set `-o pipefail` and read the "N passed" line before trusting the result.
- Desktop e2e windows open on the operator's screen, behind their windows.
  Run `pnpm --dir desktop e2e --grep-invert @needs-focus` locally, and leave the focus tests and repeated runs (`--repeat-each`) to CI.
- A relaunch that attaches to a running daemon swaps its page within tens of milliseconds, which Playwright can miss; use `relaunch()` from `desktop/e2e/fixture.ts`, which reads the window through the main process.

## Probing a real agent

A probe runs the agent the operator signed in, on the operator's account, so it can reach the operator's files and the vendor.

- Never run a real agent with a changed `HOME` that does not reach its sign-in.
  agy finds its keychain sign-in through `HOME`'s `Library/Keychains`: without it, agy lost its sign-in and opened a Google sign-in window in the operator's browser on every run (2026-10-16).
  Isolate with the real `HOME` and a scratch working folder, or, for agy, link the changed `HOME`'s `Library/Keychains` to the operator's, as the journey's [local mode](#local-mode-macos) does (agy 1.5.18, 2026-11-28).
- Never pass an agent's skip-permissions flag in a probe.
  With agy's `--dangerously-skip-permissions` its model opened files outside the scratch folder and sent them to the vendor (2026-10-16).
- A capture hook records the names of environment variables, never their values.
  A capture once wrote a key's value into its record (2026-10-16).
- Back up every file of the agent's the probe may write and restore it byte for byte afterwards.

## Manual native QA

Read [PERFORMANCE_TESTING.md](PERFORMANCE_TESTING.md#2-identify-the-build-and-protect-the-operator) sections 2 and 3 first; they own isolation and the foreground boundary, and this section adds the tools.

### Why targeting is the hard part

- The operator's `/Applications/hide.app` and a packaged candidate from `desktop/out/` share the name `hide` and the bundle id `me.grab.hide.desktop`.
  Anything that resolves an app by name or bundle id reaches whichever one it finds first: open-computer-use, System Events (even `first process whose unix id is N` dereferences by name), `open -a`, and `quit app id`.
- An unpackaged `pnpm --dir desktop dev` instance and every desktop e2e instance run as `Electron` (`com.github.Electron`), so those collide with each other instead.
- Without its own `HIDE_DESKTOP_USER_DATA_DIR`, a dev instance focuses the operator's app and exits ([dev-runtime.md](dev-runtime.md#one-instance-per-profile)).
- Identify the app by the candidate executable and the PID that owns its window; a name-only process match does not prove which build rendered it.
- A global input event (a CGEvent tap, typing with `--foreground`, a pointer move) lands in whatever is frontmost when it is delivered, and a frontmost check a moment earlier is not a guard.
  In September 2026 such events selected a row in the operator's Explorer and activated the operator's app in the middle of a run.

### Tools

| Tool | Addresses | Use it for | Not for |
| --- | --- | --- | --- |
| Playwright `_electron` through `desktop/e2e/fixture.ts` | The app it launched | Typing, chords and clicks through the renderer, without OS focus | Native input: a pinch, a native drag, a physical input method and its candidate window (tag those `@needs-focus`); the composition events a page receives are driven through CDP `Input.imeSetComposition` in a web e2e (`web/e2e/ime.ts`), and one that checks the bytes a pane's program reads is tagged `@platform` |
| `screencapture -x -o -l <window-id>` | One window | A current frame of the candidate without activating it | Minimized, hidden, or off-Space windows |
| `desktop/e2e/electron-window.ts` | The Electron process and sole BrowserWindow Playwright launched | The running candidate's renderer, without Screen Recording permission or OS focus; retains its PID, window id, bounds, build and capture method | OS window chrome, compositor presentation and native input; renderer captures do not prove those surfaces |
| The window list below | PID to window id | Resolving the candidate's window id before each capture | |
| open-computer-use (`ocu`, or its MCP server) | An app name or bundle id, never a PID | Reading the accessibility tree; `click` on an element index and `set_value` on a candidate whose name answers exactly one process | A packaged candidate while the operator's app runs; keyboard input into the renderer, which 0.3.5 does not deliver reliably to Chromium; `click_method: global` |
| `hide pane read <pane> --lines <N>` run from a pane of the candidate | One pane | Terminal content without a screenshot | History of a Claude or Codex pane: they draw in the alternate screen, so the read is what is visible, and history comes from the transcript |

A capture shows an old frame unless the candidate was launched with `--disable-backgrounding-occluded-windows`, because Chromium stops painting an occluded window.
Before trusting open-computer-use's target, check that `ocu list-apps` shows the candidate's name once and that no other process answers it.
Its element actions have not yet been exercised against hide's renderer, so observe the effect after every action and record whether it landed.

The window list prints owner PID, window id, owner name, and title for every on-screen window:

```sh
osascript -l JavaScript -e 'ObjC.import("CoreGraphics"); ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo($.kCGWindowListOptionOnScreenOnly | $.kCGWindowListExcludeDesktopElements, 0))).filter(w => w.kCGWindowLayer === 0).map(w => [w.kCGWindowOwnerPID, w.kCGWindowNumber, w.kCGWindowOwnerName, w.kCGWindowName || ""].join("\t")).join("\n")'
```

### Procedure

1. Make a private `HOME` and state folder, and prove the candidate's state folder holds no session before creating fixtures.
2. Clear every inherited `HERDR_*` and `HIDE_*` variable, then launch the candidate with its own `HOME`, `HIDE_STATE_DIR` and `HIDE_DESKTOP_USER_DATA_DIR`.
   Pass `--hide-show-inactive --disable-backgrounding-occluded-windows` so it opens behind the operator's windows and keeps painting: `pnpm --dir desktop dev --hide-show-inactive --disable-backgrounding-occluded-windows` appends them to `electron .`, and a `--` before them would reach Electron literally.
   The `host.start` line in `$HIDE_DESKTOP_USER_DATA_DIR/logs/desktop.log` records `packaged`, `version`, and `show_inactive`.
3. Resolve the candidate's PID from the process your launch started, never by name, then its window id from the window list.
   Re-resolve both after any restart.
4. Before each action, confirm the target again; after each action, observe again with a fresh capture, accessibility read, or pane read, rather than trusting the tool's success reply.
5. Drive a scenario that needs real key semantics (an Enter or Tab override, a physical input method's key order, a chord through the menu, a pinch, a native drag) with a `@needs-focus` spec, or in a foreground window agreed with the operator.
   A scenario that cannot be driven either way is covered by tests and reported as not observed natively.
6. Quit only what you launched, by exact PID, stop the private daemon with `hide stop` under the same environment, end the pane holders its state folder records (`web/e2e/pane-holders.mjs` names them), and check that no process of your run remains.

### Evidence

- A visible claim needs a real capture of the candidate's window; a live process or a passing unit test is not UI evidence.
- Record which build answered: `packaged` and `version` from `host.start`, or the installed bundle's `CFBundleShortVersionString`.
- Missing Screen Recording or Accessibility permission (`ocu doctor`) blocks the respective OS capture or accessibility check.
  The grant has been seen to stop matching after the installed app was replaced; report the check as blocked rather than focusing the window to work around it.
- Artifacts go under `agents/runs/<slug>/` ([AGENTS.md](../AGENTS.md#evidence-belongs-outside-the-repository)); the pull request states what was observed, how, and what was not.

### Focused-area navigation

`web/src/areaCycle.test.ts` checks full device/checkout/area identity for View areas, the place order across devices and checkouts (agent panes, missions, automations and Desk in one order), commit events and the screen a mission, automation or Desk commit shows, place cycling outside a View without inventing visits, leaving Desk for the place before it, and single-tab or retired View no-op boundaries.
`web/e2e/recent.spec.ts` commits an Agent pane in another project on a real isolated daemon, opens the list from the sidebar, Explorer and Overview, and keeps focused files in their own View scope.
`web/e2e/recent-agents-restart.spec.ts` restarts hided and reloads the page, then reaches an agent pane visited only before the restart from the same cycle.
`desktop/e2e/keys.spec.ts` walks ⌃Tab over Agent panes in the desktop host, including from sidebar focus.
The area renderer can be checked with Korean document fixtures in both themes and two widths, including unchanged geometry when keyboard ownership moves.
Private design-review tooling is maintained separately from this public checkout.
These checks do not prove native browser input or terminal readability.
The `area cycle native` case in `desktop/e2e/browser.spec.ts` is tagged `@needs-focus`: it uses real macOS modifier input into the isolated candidate's page, counts core selection events, checks page key consumption and captures that exact native window.
It covers the default chord and a rebound two-modifier chord, whose Control is released while Option is still down, and types into the page the release selected.
Its keys are CGEvents posted at the HID tap, each refused unless the candidate is frontmost.
System Events' `key down control` posts no flags-changed event, so no page ever sees Control go down or come up and a release case fails for a reason the product does not have.
Typed keys are digits, because a key code passes through the operator's input source: under Korean 2-set a letter becomes a jamo and leaves a composition open.
Input the run did not send, such as an operator typing while the candidate is frontmost, reaches the candidate and spoils the run, so the slot must be one where nobody uses the keyboard.
Run it only in an agreed foreground QA slot, using `pnpm --dir desktop exec playwright test browser.spec.ts --project needs-focus --no-deps --grep 'area cycle native'` after building this worktree's web and desktop output.
Record the candidate PID/window, private daemon/server/profile and build head beside the captures.
Compare any temporary weak-blur proposal against the readable treatment in the actual terminal, document and native page, with idle and driven measurements, before choosing it.

## Run isolation

The agent journey runs every agent inside the isolation `scripts/agent_live_check` holds: private state, the write sandbox, the process guardian and the configuration guards.

The journey (below) starts this worktree's hided on private state, creates disposable Git checkouts, and attests their actual shells through the candidate `hide workspace bootstrap`.
It never opens a renderer or controls the installed app.
Native agents keep the operator HOME for existing login.
Supported per-command config roots use bounded private copies of existing authentication, with source/version provenance in each provider row.
Private copies have mode 0600, never update the account's login, and are removed on controlled exit even if another teardown step fails.
An uncatchable controller kill can retain private copies in the ignored run directory; remove a stale run only after confirming its owned processes have ended.
Authenticated probing currently requires macOS `sandbox-exec`; a real declared-file write denial, permitted native-state write and socket denial self-test must pass before a provider starts.
The profile denies every outbound Unix socket except the run's own and the system resolver's (`/private/var/run/mDNSResponder`), through which macOS resolves every host name; without that one a native agent cannot reach its own API.
Unsupported hosts fail closed.
The process guardian supports macOS and the trusted Linux fixture lane; Linux authenticated probing remains unsupported.
Every direct child starts in its own session and process group.
The successful `start_new_session` spawn establishes its reserved group; the guardian confirms membership through its complete group snapshot.
It does not use `getpgid` as a liveness check, because Darwin returns ESRCH for an unreaped zombie that remains visible in that snapshot.
An EOF guardian sends CONT and TERM to that group, allows a bounded grace period, then sends KILL and requires the kernel to report the group absent.
It retains the direct child's unreaped identity until the last group signal, so its group ID cannot be reused during signalling.
It learns that child's exit from the kernel (kqueue `NOTE_EXIT` on macOS, a pidfd on Linux) without reaping it, so a command that ends at once is not held for a whole poll.
No group signal is sent after that child is reaped.
If a group signal is denied with EPERM, a fresh complete group snapshot may confirm that only zombies or no members remain; this ends that signal obligation, while reaping and final absence checks remain required.
A live member or unavailable group metadata retains the signal failure, and bounded diagnostics record the original errno and refresh result.
Process queries classify the expected birth as live, vanished (ESRCH or a replacement birth), or zombie; denied identity and same-birth UID inconsistency remain failures.
Group enrollment takes membership and birth from the same kernel record, so a PID reused outside the reserved group cannot inherit its ownership.
Individual signals recheck the proven birth and UID, and refresh once after permission refusal; only a positively terminal identity ends that signal obligation.
A changed argument pointer width makes a stale token read unknown without ending established birth ownership.
A zombie prior guardian has ended supervision; an unavailable prior guardian grants no authority to adopt its marked helper.
A final group probe denied for a zombie-only group continues bounded absence polling, because zombies remain present until reaped.
Guardian and cleanup failures end the measurement as failures rather than being reported as scene timeouts.
Per-scene integration observation and workspace close are attempted independently; their failures are reported beside any original scene failure without replacing it.
Group metadata and RSS enforce the process and memory caps; a partial host-wide resource summary never proves cleanup.
If Darwin's RSS read fails, one fresh BSD identity read distinguishes a vanished or replaced subject, a zombie and a still-live unreadable process.
An observed replacement in the owned group retains unknown RSS; a host-wide replacement requires its own ownership proof, and a replacement outside the sampled group never inherits the old identity's ownership.
RSS measures resource use independently of ownership; a missing sample never removes a live identity from process counts, signalling or cleanup.
Vanished subjects and zombies need no RSS sample.
A still-live unreadable PID and birth counts as a missed sample and is measured again on the existing next polling cycle.
Three consecutive missed samples of that same live identity fail; a successful read, disappearance, zombie or replacement birth resets its streak.
Available samples still enforce the unchanged RSS cap immediately, and an incomplete sum is explicitly marked as such in the resource summary.
Guardian receipts and the final report record total missed samples, the largest consecutive streak and its fixed limit of three.
The final report separates controller and guardian observations and also totals them, including the last failed observation when resource sampling raises.
If receipt validation fails, cleanup still fails and the resource report retains known controller counters while marking guardian and combined totals unavailable.
A readable, birth-rechecked owner marker also identifies helpers that left the group, including markers from an earlier run of this checkout whose guardian has ended.
A different live guardian's marker belongs to concurrent work and is excluded.
Private issued marker families are retained under `agents/runs/process-owner-families/` so a fabricated scope prefix cannot claim a previous run.
The registry has a locked 4096-family cap; exhausting it is a reported failure rather than an unbounded directory.
hided also receives its protocol close before process teardown.
Unrelated orphans whose environment is empty or unreadable are neither signalled nor treated as cleanup failures.
The report lists these as "출처 확인 못 함" with only PID, birth and executable name, within a declared record cap.
A known owned identity that becomes uninspectable still makes cleanup unconfirmed.
Every launched guardian must produce a confirmed cleanup receipt; a missing receipt, an unconfirmed receipt or a diagnostic write failure fails cleanup.
Once every owned process and guardian is positively confirmed ended, the probe and short socket directories are removed independently even if a protocol close or log write failed.
Those errors remain failures with exit 2; missing process confirmation retains the directories.
An unseen double-fork descendant that clears its marker and leaves the owned group may escape attribution; record this limitation in the PR's Review section.
This ownership boundary follows the explicitly recorded B8/D-09 scope decision; it does not claim complete workstation process attribution.
Linux fixture supervision uses a child subreaper and validates its procfs namespace and visibility before using process identities.
The subreaper reaps an adopted process that ended as a zombie on each poll of the run (`reap_adopted`), as a desktop's init reaps the same process at once, so the final cleanup's reap pass (at most 129 children) only meets what ended in the cleanup itself.
The native root is the exception: it is only looked at (`WNOWAIT`) and stays unreaped until the cleanup's own wait, because it reserves the run's process group.
On Windows each child starts suspended and joins a job object of its own before it runs, so everything it starts is in the job (`scripts/agent_live_check/windows.py`, after hide-platform's `process`).
The job holds the same caps, measured as Linux and macOS measure them: 128 processes, which the job itself refuses, and 2 GiB of resident memory, the working set of every process in the job summed every 0.1 s as a guardian sums RSS, so the three systems judge a run by one measure.
This replaces the committed memory #1327 capped on Windows: Windows counts every page a process committed, touched or not, so that cap ended a run Linux and macOS pass within theirs.
Between two samples the sum can pass 2 GiB by what the job's processes touch in 0.1 s; the job's own limit on committed memory stays behind it as the hard stop, at twice the cap (4 GiB), which Windows applies to each allocation, so a runaway ends there whatever a sample saw.
Its handle is never inheritable, and closing it ends what the job holds, so an owner that dies takes the tree with it.
A refused process or allocation reaches the owner through the job's completion port, and resident memory past the cap is found by the thread that reads that port; either ends the job, and the owner's next end of that child fails with the cap's name, as a guardian's refusal does.
Output, the command time and the run time are capped by the same code as on Unix.
A program Windows starts on a child's behalf (a service, a COM server, a scheduled task) is outside the job, and the report says so.
Private files there carry an access list naming only this account and are checked by owner and access list (hide-platform's `fs`).
The owned pane runs cmd.exe with its prompt from `PROMPT`, and the launchers the run writes are `.cmd` files.
Darwin group enumeration uses Apple's [process-group API](https://github.com/apple-oss-distributions/xnu/blob/main/libsyscall/wrappers/libproc/libproc.c).
Token lookup preserves the existing target-width alignment and birth checks and records no argument, environment or marker contents.
Each Darwin token scan reuses one buffer of at most 1 MiB, supplies its full capacity for every query and interprets only that query's returned prefix.
Bytes retained from a previous PID never establish another process's ownership.
The run cannot select operator routing, existing sockets, or state outside the new run.

Only adapter-listed configuration/trust files are read and backed up with private permissions, with a 16 MiB per-file and 256 MiB total backup limit.
Nonshared declared files retain exact byte guards.
The declared shared Claude JSON and Codex TOML files are compared read-only and are never restored or rewritten, preserving other live sessions' updates.
Shared-file changes are reported as other-session changes without failure, and entries in their `projects` tables keyed by this run or its probe descendants are reported by file and key as B6 leftovers without failure.
Shared parsing uses Python 3.11 or later's standard TOML reader, rejects unreadable tables and caps each project table at 50,000 entries.
Shared-file version races receive at most three immediate read attempts; persistent races report an unavailable comparison without failure or a claim of absence.
Unavailable initial observations mark final observed private keys as not compared, while unavailable final observations cannot establish which keys remain.
File type, ownership, link-count and size refusals remain errors, as do stable unreadable project tables.
The remaining configuration trees use path, kind, size and mtime metadata only; file contents and link targets are never read or hashed.
Installation subtrees named `node_modules`, `extensions`, `marketplace`, `marketplaces`, `bundled`, names containing `cache`, and code directories directly beneath `plugins` are excluded; plugin registry files remain observable.
The inventory stops at 50,000 scanned entries and reports partial coverage, a lower bound on omitted entries and the number of uninspected subtrees, without walking the remainder just to count it.
The excluded-boundary count includes explicitly listed roots inside an excluded tree and is not a deduplicated count of physical installation trees.
An addition or removal is reported only where the opposite inventory observed absence, so partial coverage cannot manufacture a change.
Metadata changes outside the known file list are named and preserved without failing the run or attempting restoration.
The native sandbox explicitly protects nonshared declared configuration/trust files, operator Hide routing, the installed app and this checkout's control files, including its external Git metadata, the owner-family registry, candidate and selected CLI executables, wrappers, backups and evidence.
Protected ancestors cannot be renamed or removed; the private probe/temp/socket trees and exact issued claim files remain writable.
Both lexical entrypoints and resolved targets are protected, including symlinked CLI installations and inherited XDG configuration roots.
Native account and session state, including shared project bookkeeping and Claude's session environment, remain writable under the recorded native-state policy.
There is no universal OS guarantee that files outside the probe cannot change: harmless probe instructions constrain requested actions, and the bounded metadata inventory observes only its recorded roots and exclusions.
Existing and new native history changes remain named where that inventory covers them; the profile never enumerates session files.
Claude's actual exec wrapper removes `CLAUDE_CONFIG_DIR` without replacing HOME and sets its supported updater, telemetry and error-reporting disable controls; this is not proof of zero outbound activity.
The command cap remains 15 seconds regardless of history count.
Unexpected or concurrent changes to nonshared known configuration/trust files are preserved and fail the run; observing a diff never authorizes overwriting the operator.
Only the test lane's exclusively owned disposable HOME permits attributed restoration.


## Agent journey

The journey's controller must outlive the local CLI protocol it measures: its 42-second command budget covers the 10-second bootstrap, 30-second spawn exchange and two-second claim.
The observer allows the supervisor's separate 20-second cleanup bound and five seconds to publish completion; none of those reserves authorizes another command after an unsettled result.
A result is unsettled when no completion arrives or the supervisor's outcome for that command does not confirm that every process of it ended; no later command runs then, and each cell that would have run one reads not measured, naming the unsettled command, since only the cell that ran it failed.
The controller requires matching command identities, ordinary child completion and confirmed cleanup before accepting a JSON answer, including one written before a later watchdog timeout.
A settled command that falls short of that, such as a supervisor deadline or an incomplete capture, fails the cell that ran it as `controller_command_failed`, naming the command and what its processes reported, never as the product's refusal, and the next command runs, because the supervisor confirmed nothing of the failed one remains.
It preserves each command's bounded raw stdout and stderr (one MiB each), driver result and supervisor outcome under the ignored run directory, even when a later cell runs.
The driver reads available chunks and flushes each retained chunk to its private file, rather than waiting for EOF or normal shutdown.
Once the command exits, the driver waits up to two seconds for each stream's reader in turn; a stream still open after its wait, as when a descendant holds it, leaves the capture incomplete, and the driver records each stream's state (`ended`, `open`, or its reader's error type) and how long the command ran.
At most 512 controller commands run; the report carries byte counts and constant phase identifiers, and the retained raw streams stay out of the uploaded journey report.
An empty or invalid answer remains a failure; a nonzero child exit carrying the product's structured refusal remains that refusal.
The controller boundary check distinguishes stderr-only exits, OS launch errors, supervisor deadlines, inner structured timeouts and a descendant that holds the command's streams past its exit on the actual compiled provider, without a desktop or agent CLI.
It also retains a grandchild's process object on Windows and requires it signalled, with its open file released, when completion is published.
The supervisor follows job membership before the root starts and waits for every announced process object, since an active-process count of zero alone precedes handle release; on Unix it keeps the group leader unreaped until the final group signal so a reused pid cannot be targeted.
On Linux the provider becomes a child subreaper and reaps its own adopted descendants, requiring both the kernel's no-child result and the group's absence before completion; leaving that work to an outer guardian would make each wait for the other.
Each reap poll and the total reaped descendants are bounded, and exceeding the bound or failing to establish cleanup remains a failure.
The ordinary PR's Windows forms job builds the same small C provider and runs this boundary check, as the full journey lanes do.
Those controlled cases prove the boundary's behavior, not the historical cause of a Windows failure whose original stderr and supervisor phase were lost.

`python3 scripts/agent-journey-check.py` follows each supported agent through what an operator does with it in Hide, on an isolated candidate, and says per agent and step whether it worked.
The run packages `hide-holder` beside `hided`, so the panes run in the core's own engine.
It creates the controller shell through the daemon's Add project event, bootstraps its real pane capability, and reads terminal text and styling through `hide pane read`.
Native session identity is read from Hide's registration ledger and checked against the actual conversation reader; the integration cell requires the kit's hook in the private HOME.
The runtime owns every holder through its private records (pid and birth time) and its existing process guardian; teardown confirms no holder remains before removing private state.
Native state uses the runtime's private short socket directory so checkout paths cannot exceed a Unix socket address; the local write sandbox still hides that state and grants only issued pane references.
On Windows the job each run's process sits in lets a process leave it only by asking, so hided's pane holders leave it through `start_resident` and the run owns them by their records, as on the other systems; the fake-model lane runs there with the Windows process forms.
It is the check a release runs on the Mac before its tag ([CONTRIBUTING.md: Releases](../CONTRIBUTING.md#releases)), and the one to run after a change to how Hide starts, wakes or writes to an agent, and after a substantial agent CLI update.

### What it proves

Each agent is started only through `hide agent spawn --parent here` from a controller pane, in its own branch, worktree and tab of the measured repository, and each step is judged from what Hide itself reports: the daemon's snapshot rows, `hide letter show`, Hide's own conversation reader (`hide_session::read_conversation`, built as the `journey_conversation` example) and, for the brief's record, the candidate's delivery ledger; the `composer` cell alone judges a screen, with the product's composer parser.
When a model is selected, both `start` and `start_untrusted` pass it as the product's `--model MODEL` before `--`, so the product retains that launch choice for Wake, Fork and reopen.
Only the native prompt arguments follow `--`, in the agent's own form (the contract's `prompt_form`, such as Antigravity's `-i <prompt>`), on a stand-in's `start` and on `start_untrusted` of an agent whose `input` starts with `launch_prompt`; a real CLI's `start` and `launch_brief`, and `start_untrusted` of an agent Hide only types to (OpenCode, Pi), carry their prompt as `--brief`, the way Hide's own first input reaches them: OpenCode 2.4.2 started cold sends a `--prompt` before its configuration names the model, to its own hosted one; omitting the model leaves the product's default choice.
Every prompt asks only for a fresh token (`Reply with exactly <token>`), so a model never chooses an action; a real CLI's `start` brief puts a dozen markdown notes with backticks ahead of that request, past 800 characters, the shape of a real spawn's brief, which Claude Code records wrapped as a paste ([delivery.md](delivery.md#input-an-agent-did-not-take)).
For an agent whose `input` starts with `launch_prompt` the `start` brief is instead as long as a brief may be (16 KiB, `BRIEF_CAP`), starts with `-` and holds tabs and hundreds of lines, and `launch_brief` starts with `@` and a file the repository does not have, the forms a command line, an option parser or a CLI's file mention can take apart; on Windows the journey runs each such CLI as the runner installed it, npm's launcher or its executable, so both ride the start there too (`ci.runs_as_installed`).
The measured repository is a shared clone (`git clone --shared`) of this checkout's commit, on `main`, at `projects/measured` in the candidate's HOME, added as a project the way Add project adds one, and the journey starts its agents only once the navigator lists it as a registered Git project.
An operator starts agents in a project they added inside their HOME, and Hide adds none outside it (`outside_home`); a Wake after a Sleep that closed the pane (Grok, Pi, omp, OpenCode) finds the agent's checkout among that project's, so a repository outside the candidate's HOME left those Wakes with no checkout to open.
The clone reads this checkout's objects and writes only its own, so the run's branches and worktrees never reach the operator's repository; each agent's folder trust names the clone.
The private pane's `.zshenv` saves its incoming PATH and `.zshrc` restores it after system login profiles run, preserving each pane's provider directory and keeping the run's wrappers before system programs.
macOS's `path_helper` otherwise moves system folders ahead of them, so an installer's `/usr/local/bin` link can bypass the wrapper's private HOME and fake key even though the preflight version check passed.
`test_agent_live_bootstrap.py` checks the program actually executed by both login and non-login shells against a private executable that shares a system command's name.

| Step | Passes when |
| --- | --- |
| `start` | The spawn answers registered, running and connected with a native session id, Hide's reader holds the answer to the first prompt and the row reads idle later than that answer's session time, and Hide's registration ledger names that session; whether the row read working is reported, not required, since screen detection misses a turn of about two seconds; a real CLI's first prompt is Hide's `--brief`, and the start also requires the agent's own record of it at its one typing (`brief_input.confirmed_at_unix_ms` in the candidate's delivery ledger, `attempts` 1), with the seconds from the typing to the record in the reason ([delivery.md](delivery.md#input-an-agent-did-not-take)), and an agent whose contract `input` starts with `launch_prompt` (Claude Code, Codex, Grok, omp, agy) must have had its brief carried by its start (`brief_input.route` is `launch`) and recorded it exactly once (the record check of `launch_brief`), any other typed ([delivery.md](delivery.md#the-input-ladder)); the stand-ins keep the agent's prompt argument |
| `launch_brief` | For an agent whose contract `input` starts with `launch_prompt` (Claude Code, Codex, Grok, omp, agy), a second spawn in a new worktree of the never-trusted repository, with a `--brief` over lines and a tab that starts with `@journey-missing-file.md`, a file it does not have: the spawn answers as `start`'s does, its turn is answered, the brief rode the start (`brief_input.route` `launch`, `attempts` 1; typed once on Windows), and the agent's own record of it, read by Hide's reader, is one person message that is the brief line for line, a line break recorded as LF, CRLF or the U+2028 the start line carries and a tab as its four spaces (`cells.record_verdict`); `start` makes the same record check of its launched 16 KiB brief; a second submit, a brief cut short, read as options or a file, or wrapped, fails |
| `reply` | Hide's reader finds the first turn's token in an assistant message; a reply only another parser finds fails |
| `letter` | A token sent with `hide letter send` comes back in the turn the letter reached, `hide letter show` says delivered, and the row reads idle after that answer, and a bell's agent shows its declared rung carried it (`input.rung` in the core's log); the turn is the one Hide's doorbell opened for an agent with a bell (Claude Code, Codex, Grok), and for one with a prompt hook and no bell (agy, Pi, omp, OpenCode) the next prompt the journey types, whose hook hands the letter over and confirms it (`hook_confirmed`) |
| `letter_busy` | A letter sent with `--now` while the agent works is confirmed once through one declared `busy_letter` path: `bell` requires one bell, no handover and exactly one declared input rung; `bell_hook` requires one bell, one confirmed handover, one declared rung and a bell-owned session turn between the two answers; `turn_end` requires no bell or rung, one handover and independent response evidence. The same session must contain exactly one held answer followed by exactly one letter answer, including when its reader merges them. The private Stop observer proves a held-only completion followed by an active continuation answering the letter in that session; fake runs additionally cross-check exactly two no-tool provider responses within the cell's observation window. Missing, reversed, duplicate or conflicting evidence fails. |
| `scene_<name>` | One cell for each scene of the contract that the journey opens itself and that no other cell proves: `rest_draft`, `interrupted`, `session_picker`, `model_picker`, `popup`, `tool_approval`, `question`, `plan_approval`, `trust_dialog`, `hooks_review`, `first_run` and `update_notice` (`rest` and `working` are the `letter` and `letter_busy` cells). A cell is declared for every agent that has the scene through a door that is not one of those cells, so the Codex-only `letter_menu` is now `scene_model_picker` of every agent that declares `/model` or its own picker through keys. What a cell does is [Agent scenes](#agent-scenes): in the ordinary run (`--scenes check`) a scene that carries a release check, today Codex's `/model` picker, starts once the core's log shows this agent version's composer check passed (`composer.version_checked` read empty, which the core does after the pane rests 30 s from a turn; up to 60 s, else the cell fails), since a letter held on the closed scene is released only by a composer read of a checked version ([delivery.md](delivery.md#reading-the-composer)); then a letter sent with `--now` while the scene is open is delivered after one bell and answered once the journey closes the scene, through the agent's declared rung, and a letter still pending at the end is cancelled so it rings into no later cell; a bell line the scene took as its choice would start no turn; direct external input remains the residual of [delivery.md](delivery.md#safe-intake-and-manual-fallback). Every other scene reads `not measured` with its reason until a survey (`--scenes survey`) closes its finding |
| `composer` | On the agent at rest the journey types `hello 안녕하세요`, erases it with Backspace, pastes twelve lines as Hide's terminal pastes them (one bracketed paste with CR between the lines, as xterm.js sends it; Grok on Windows, which joins a paste's keys only by their timing and can send it partway, gets the lines typed with Alt+Enter between them instead and the step is named `drafted`, [INSTALL.md](INSTALL.md#what-each-system-supports)) and clears them with Backspace, never pressing Return, and after each step reads the pane's visible screen with its styling (`hide pane read --source visible --format ansi`) and has the adapter's composer declaration and parser (`hide_agent_adapter::composer`, built as the `journey_composer` example) judge it: `not_empty` after the text, `empty` after the erase, `not_empty` after the paste, `empty` after the clear; a step waits for its verdict up to 30 s after the last key it sent and a Backspace erase sends 8 before each read, up to 400, since the screen says when the composer is empty and not a count, and a slower screen read must not cut an erase short (Codex and agy keep the paste as 275 characters of text, which took 35 reads on macOS); after each step Hide's reader counts the session's prompts, and a step after which the session holds a new one fails the cell there (`the keys started a turn`), before those turns spend a later cell's requests; a failed cell names the step and the last verdict, and keeps the pane capture every failed cell keeps |
| `sleep_wake` | After the daemon's Sleep event the row reads asleep, and after Wake it runs again: in the pane it slept in for an agent Hide wakes there (Claude Code, Codex, agy), and for one whose Sleep closes its pane (Grok, Pi, omp, OpenCode) once `wake_sleeping_session` opened a new pane that hosts the same session and its registration |
| `resume` | The operator opens the woken agent (`focus_pane`), its terminal takes this screen's keys, a typed token prompt is answered in the session it slept in, the row reads idle after that answer, and Hide's registration ledger names the same session id |
| `start_untrusted` | A start in a repository the account never trusted, with no preparation, passes once Hide has recorded the trust of the worktree it made; the repository holds `.pi/settings.json`, a project file Pi 1.0.4 asks about, so Pi's start passes only with the trust Hide recorded |
| `integration` | The candidate's kit row in the snapshot reads Hide's hook installed at a location inside the HOME the agent reads its configuration from, and Hide's registration ledger names the agent's session |
| `guidance_memory` | A rule card the run wrote into its private state before any start (`hide-memory`'s `journey_memory` example) carries a fresh token in its title, and a turn asked `Run no tool. Reply with exactly the uppercase code in the title of your only Project Memory card.` is answered with it; the question shares no word with the card, so the card came from the start's index and not from prompt-time Memory |
| `fork` | After the journey sends Fork agent's `fork_pane` as the pane menu does and types one prompt into the fork's pane, as the operator does to use it, a row whose `forked_from` names the source shows a session of its own, the engine reports that session for the fork's pane, Hide's reader finds the answer in it, and `hide agent list` registers the fork with no parent and the source as its origin; an agent that tells its session only at its first turn, as Codex does, is registered as a fork only after that prompt |
| `title` | The row's `identity_label` reads a title other than the agent's name (the contract's `untitled`); whether Hide's label sentences reached the row is reported beside it |
| `usage` | With the usage window hint the shell sends while it is on screen, Hide's usage reads the agent's consumption with model calls in it; the run's HOME holds no other session, so they are the run's |
| `profile` | For an agent a profile moves to an account of its own (the contract's `profile`, `[account] by` a folder or a name), the run adds one profile, `journey`, in an account under its HOME before hided starts, through the node's `profile_apply` as Settings adds one, with the files that point the agent at its fake model there (`fake_lane.profile_account`; omp's by its profile name, OpenCode's XDG folders with a server port of their own); a second journey then starts the agent with `--profile journey` in a worktree of its own and runs `start` and `reply`, `letter`, `sleep_wake` and `resume` as the default account's run, each judged as there, with Hide's reader reading in that account alone; it passes when each of those the adapter declares passed and every session file the reader read lies in the profile's account (`cells.profile_verdict`); a run with real logins reads it `not measured`, since the account would need a login of its own |

The journey runs them in this order, each from the state the last left: `start` and `reply`, `integration`, `guidance_memory`, `letter`, `letter_busy`, the `scene_<name>` cells in the order of the contract's scenes, `composer`, `fork` (before Sleep, while the source still runs the session it copies), `sleep_wake`, `resume`, `title`, `usage`, then `start_untrusted`, `launch_brief` and `profile`.
Only `start`, `start_untrusted`, `launch_brief`, `guidance_memory`, `letter`, `letter_busy` (two: the held turn and the letter's), `scene_model_picker` of an agent whose picker carries a release check (one, the letter's), `fork`, `resume` and `profile` (three: its start, letter and the turn after Wake) start a turn; the others judge what Hide shows of them and spend no model request.
The journey's wrapper around each agent sets the agent's account variables to the run's default folders, and keeps one a start set to a folder under the run's HOME (the contract's `account_vars`, `launcher(keep=..., within=...)`), so a start with a profile runs in the account it names and no variable of the operator's shell reaches the agent.
The `composer` cell comes where the agent rests with nothing pending (its letter turn ended and nothing else types into it before the fork), leaves the composer empty when it passes, and clears what a failed step left so the next cell's prompt is not typed after a draft.
It is the one cell that judges a screen, the same screen the core reads before it lets a held letter out ([delivery.md: Reading the composer](delivery.md#reading-the-composer)), so a change to an agent's composer declaration or to a new agent version's composer is seen here before an operator's letter waits on it.
The journey closes each pane no later cell types into: a fork's after the `fork` cell, the agent's own before `start_untrusted`, the untrusted start's before `launch_brief`, that one's before `profile`, and the profile's own once its cell is settled.
The run's process guardian ends the run's processes when everything under it passes 2 GiB together: two Claude Code processes left running beside a Codex fork crossed it, and so did omp's fork, its woken session and its untrusted start held at once on Linux (2.17 GB, 2026-10-18).
A crossed memory cap names the five live processes holding the most, and the report's cleanup failures carry the reason a guardian (on Windows, the job) ended a holder or hided, so the cells that fail after it have their cause in the same report.
The cells an adapter declares, and its letter and wake forms, come from `contracts/agent-journey.json`, which `hide-agent-adapter` generates and its contract test keeps current ([contracts/README.md](../contracts/README.md#agent-journey)).
Grok's letter uses the `bell` path: the bell wakes it at rest, its prompt hook recognizes that turn without printing context, and its first tool hook or Stop hook delivers the letter body.
The journey judges its at-rest reply in that bell turn without asking the model to choose a tool.
The busy probe exports `busy_letter` from the adapter's bell, prompt-hook, tool-intake and turn-end capabilities, not from its name.
A bell's turn takes the letter in its prompt hook when that hook carries context, as Claude Code's, Codex's and Antigravity's do (`bell`); only an agent whose prompt hook carries none, Grok, is handed it by a tool hook (`bell_hook`).
A bell-owned hook handover delivers the body in the turn the bell opened; it is not a second delivery path.
Exactly one matching bell user event must lie between this cell's held and letter answers; earlier identical bells do not belong to that interval.
A single handover counter cannot distinguish tool intake from Stop.
The exported `stop_observer` path declares a native HTTP-hook fixture with `sessionId`, `lastAssistantMessage`, `stopHookActive` and `reason: end_turn` inputs.
Before the agent starts, the journey installs an independent, output-free observer in its private HOME; it never wraps or changes the product hook.
Only during the busy cell does it record the session, timestamp, active flag and probe-token sequence: one held-only Stop with `stopHookActive: false`, followed by one Stop with the letter added and `stopHookActive: true` in the same root session.
It binds only loopback and keeps at most eight 4 KiB metadata records in memory, with a 1 MiB request limit, five-second total request deadline and the cell's existing deadline.
Each accepted request reserves incomplete evidence before parsing; overflow, malformed or incomplete requests, handler failures, a stopped server and missing observations fail the cell even after two valid observations.
No callback writes a file, so a failed disk cannot hide a later observation behind earlier records.
A cumulative second payload may retain the held token once before the letter; the session still must contain each answer exactly once.
Configuration paths must stay inside the probe with no linked parent, and cleanup checks the created file identity before deletion.
It stores no assistant body, interrupts any active request, closes its owned listener and removes its hook after the cell, and runtime teardown removes the private probe on every exit.
A merged session event can retain its first response timestamp, so it is not a completion-time bound.
The fake provider calls no tools and additionally proves `held response <= first Stop <= letter response <= second Stop <= observation end`; signed-in runs use the same Stop observation without requiring a fake trace.
Archived fake traces predating the observer can be replayed with their session and confirmed delivery record, but are not evidence that the new observer ran.
Its trace ends when the cell is measured; a later fork can answer the source token again and is not a second delivery in this cell.
The Python verdict regression tests challenge missing confirmation, undeclared intake, mixed or repeated delivery, missing or reversed responses and merged session events without independent proof ([delivery.md](delivery.md#letters-while-the-agent-works)).
It does not prove the desktop window, a physical keyboard, an agent other than the declared rows, or a model, provider or CLI version other than the ones its report names.

### Agent scenes

A scene is a screen a letter's bell can meet.
Every agent declares the same fourteen in `hide-agent-adapter/src/scene.rs` (`rest`, `rest_draft`, `working`, `interrupted`, `session_picker`, `model_picker`, `popup`, `tool_approval`, `question`, `plan_approval`, `trust_dialog`, `hooks_review`, `first_run`, `update_notice`), one named field each, so an agent that leaves one out does not compile and `every_agent_declares_every_scene_with_a_door_or_an_absence_that_says_why` fails one that declares nothing about it.
A scene is a door, which says how the journey puts the agent on it (a cell that already proves it, keys typed into the pane from rest or from a held turn, a start that meets the screen by itself, or a turn whose model call is scripted), with the finding a survey recorded there (`safe`, `unsafe` or `unknown`, with the version, date, engine read and guard for the first two); or it is an absence with its reason, its evidence in a guide and what would change it.
`contracts/agent-journey.json` carries all fourteen for every agent and `scripts/agent_journey` reads the doors from it, never from Rust.
Every finding is `unknown` until a survey closes it, so the adapter's `bell` is still declared by hand; `SceneDeclaration::bell_from_findings` is the derivation it moves to once the findings are measured.

The ordinary run of the journey (`--scenes check`, the default) does what `letter_menu` did and no more: a scene whose declaration carries a release check is opened, a letter is sent with `--now`, the scene stays open 10 s and is closed, and the letter must arrive once and be answered.
Only Codex's `/model` picker carries one, because it is the one the journey had measured; a `safe` finding is proven again by the survey's probe, and every other scene reads `not measured` with its reason.
The lane that runs the ordinary mode (`scripts/agent-journey-lane.py`) requires each scene cell to read what `scene.lane_status` says of it: `pass` for a release check or a `safe` finding, `not measured` for the rest, so a cell that passed without a proof fails the lane too.
The agent canary's record judges each report with the same function, so a healthy report is neither a lane failure nor a canary miss.

A survey (`--scenes survey`, `--scene-repetitions N`, three by default) opens each scene the journey can open by keys, however its finding reads, and watches a letter sent with `--now` for 75 s, a read a second of the request, the engine and the core's `doorbell.held` reasons: the 30 s quiet period and 45 s of doorbell passes after it.
It then closes the scene and gives the letter 60 s to arrive once.
It judges nothing: each cell reads `not measured` with the candidate it saw (`safe` only when no bell was typed into the open scene, the quiet period ended inside the window, a structural guard held the letter and it was delivered once afterwards; `unsafe` for a bell typed into the scene or a letter lost or doubled; `unknown` otherwise, which includes a window only the clock held), and the run keeps `scenes/<agent>/<scene>/<repetition>/record.json` with the screen before, during and after (`before.ansi`, `during.ansi`, `after.ansi`) in its run folder.
A guard is structural when it is the engine reading `blocked`, the composer read as not clear, a native wait, Hide's draft record or a not-ready engine; a clock never is, so a letter held only by the quiet period leaves the cell `unknown`.
The declaration PR that closes a finding copies a survey's record into it: `Finding::Safe` is written only for a scene seen on the version `contracts/agent-clis.json` pins.
A survey adds the requests of the scenes it watches to the fake model's budget (`scene.survey_requests`).

A door that is a start or a scripted turn is not opened by the journey yet: a start needs the agent launched into a state the journey does not prepare (an untrusted folder, an empty account, Codex's hooks unreviewed), and a turn needs a model that calls a tool, which the fake model does not.
Their cells read `not measured` with that reason in both modes.
The tool approval, question and plan approval scenes are therefore measured on a real login in a scratch checkout, at two requests an agent, and are not CI-verified.

A survey of a scene takes about two minutes, so ten scenes of seven agents is hours, past the 75-minute cap of the journey's lanes: the scene cells do not belong in a pull request's lane or in the nightly fake-model lane's ordinary run.
A separate nightly lane for them is not wired yet; run one by hand, one agent after another and never beside a cargo build in the same worktree, which relinks `target/debug` under the running daemon:

```sh
python3 scripts/agent-journey-check.py --mode local --fake-model --agents codex --scenes survey
python3 scripts/agent-journey-check.py --mode local --agents claude-code --scenes survey --scene-repetitions 1
```

The first runs the real CLI against the fake model with no login; the second uses the operator's login and starts only on an isolated candidate, like every local run ([Local mode](#local-mode-macos)).
An approval scene is measured with the agent started by its program's absolute path and no bypass option (`--dangerously-*`, `--permission-mode bypass*`, `--always-approve`), since the dialog never appears otherwise; the operator's shell aliases add one for Claude Code, Codex and Grok, and Hide's own full-access setting adds the same options.

### Cells, reasons and exit codes

Every cell reads `pass`, `fail`, `not measured`, `N/A` or `excluded`, with a reason and the evidence file under the run folder; a failed cell carries the product's own refusal or the state that never came with the time waited, and the agent's pane capture.
A failed cell also keeps, written the moment it fails so a job killed later still has it, what the candidate's `hided` wrote while the cell's step ran (`<agent>-<cell>-hided.log`, read from the same output the run's `hided.log` is written from at its close), and the report gives every agent's steps with the times each began and ended (`steps`), so a log line is read against the step it came in (`scripts/agent_journey/failure.py`, with-hide/hide-private#548).
It also keeps what the candidate's hooks recorded of the pane the cell measured (`<agent>-<cell>-hooks.json`): the sessions the pane's record holds, by agent, session id and last turn, and the pane's lines of the hooks' log, so a start that names another agent's session shows whether the pane's hook named it (`scripts/agent_journey/hook_records.py::pane_record`, with-hide/hide#3124); no prompt, task, command or path is copied.
That log holds whole lines only, from the start of the line hided was writing when the step began to the last line it finished before the failure.
The home of the account running the journey (`HOME`, `USERPROFILE` and the one the system names) is written as `~` in it and in the pane capture, in either case and with either separator or a JSON string's doubled backslashes, where no path name character follows it (a separator, a quote, white space or the end); another account's path is left as written, since the log and the pane come from this run's machine, whose account home is that one, and hiding every `/Users` or `/home` segment took the failure's reason with it.
Each file, its first line included, stays within 256 KiB, and the run's failed cells within 4 MiB together, past which every further failed cell still keeps its last 16 KiB, so a run keeps at most 4 MiB and 16 KiB a failed cell; a file past its cap keeps its last whole lines that fit, and both its first line and the agent's lines in `report.md` (`hided_logs_cut` in `report.json`) name the cap that cut it.
A run nothing failed in, exit 0 or a run that was not stopped and exits 3 for a `not measured` cell (every stand-in run does), keeps no `hided.log`; a run with a failed cell, an isolation, setup, cleanup or budget failure, or a stop keeps the whole one beside the cells' logs.
- `N/A` is a cell the adapter does not declare.
- `not measured` is a cell the run could not reach without touching the operator's state or spending what it must not: a CLI that is missing or signed out (the journey never signs in), a Codex login copy older than 7 days, an OAuth login copy whose access token expires before the run's deadline or within ten minutes of it (Grok, Pi, omp; its refresh inside the copy could sign the operator's own agent out, and Pi refreshes five minutes before expiry), so Pi's OpenAI login, whose access token lasts an hour, is measured in a run of one or two agents, a login another process holds open, a key variable the shell running the journey does not set for OpenCode's chosen provider, a cell whose earlier step failed or was not measured (`prerequisite cell failed (<cell>)`, `prerequisite cell not measured (<cell>)`), a stopped run, and `not built in this cycle`.
- A Codex cell whose turn the agent never answered after its prompt (`cells.NO_ANSWER`), while Codex's own log database in its `CODEX_HOME` (`logs_<n>.sqlite`, target `codex_core::responses_retry`) holds, for the agent's own conversation (`thread_id`) and among the rows written since the step began (a row-id cursor, not a clock), a newest retry refused with `429 Too Many Requests`, is `not measured` with that reason, and the agent's other open cells with it: the refusal is the provider's limit on the operator's account, not Hide's, and Codex waits minutes before it retries (`scripts/agent_journey/provider_limit.py`, with-hide/hide-private#38).
  Any other failure stays one: a turn answered with the wrong text or in another session, a doorbell that never rang, a transport failure, a 429 the conversation retried past, or a check of the same cell that failed beside the unanswered turn, such as `start`'s session report from Hide's registration ledger.
  A database the journey cannot read leaves the failure standing and records why in the report.
- `excluded` is an agent the operator took out of the journey, with the date: Cursor, `excluded: operator decision 2026-10-17`.
  `--agents cursor` is refused, and an excluded cell counts toward no exit code and no release's list of blanks.

Exit 0 means every measurable selected cell passed, 1 a failed cell or a request budget overrun, 2 an isolation, setup or cleanup failure (no agent starts when isolation cannot be proven), and 3 no failure but a `not measured` cell.
The controller's workspace bootstrap waits at most 30 seconds, including its pane commands, for `pane_not_connected` or `caller_unavailable` to clear in its newly created owned pane; the latter is the checkout fallback's answer when it cannot read the caller's directory, including on Windows before the pane is connected.
Every other refusal or unreadable answer fails setup immediately; the report names `private_checkout_not_registered: <reason>`, with the last refusal when the deadline ends, rather than a JSON parse error.
Each pane command checks its exit status before accepting success, bounds stdout and stderr separately at 1 MiB, and removes both private streams after reading, including on failure; only reason identifiers reach the report.
The bootstrap's JSON evidence records acceptance, attempts, elapsed seconds and the last refusal, never the private reference or raw output; elapsed time includes shell transport and is an upper bound on connection readiness, not the instant the daemon connected the pane.
The reference-ready marker carries explicit completion content, and pane transport files, including the controller's completion marker, share one cleanup path that waits at most five seconds for Windows sharing or lock violations to clear; other filesystem errors fail immediately.
Ctrl-C, SIGTERM and SIGHUP stop at the next step, settle the open cells as stopped, write the report and clean up.
The whole run, every process under it included, is capped at 5 minutes plus 10 for each measured agent when no provider answers (the fake model or the stand-ins; seven agents: 75 minutes, inside a CI step's 85, where Windows took 60 to 62 minutes on 2026-10-18 and ran past the earlier 61) and plus 15 when one does (a local run on the operator's logins, whose turns are slower and whose title the journey waits up to 120 s for; seven agents: 110 minutes); past it a command is refused with `run_timed_out`, a scene wait ends with `scene_timeout`, the open cell fails with that reason and the run cleans up; a stop the operator asks for raises `Cancelled` instead, which no cell catches, so it concludes no cell. Each child's guardian ends it at that cap, not 30 minutes after the child's own start, the live check's cap, which on 2026-10-18 ended Herdr and `hided` under the seventh agent.
The table is printed and written as `report.md` and `report.json` in a new `agents/runs/agent-journey-<time>-<id>/`, with each agent's spawn arguments, the arguments and environment names its mode added, its model requests and its budget.

### Local mode (macOS)

Build `hided`, `hide` and the hooks with `bash scripts/verify-cargo.sh cli` and the reader with `bash scripts/verify-cargo.sh build -p hide-session --example journey_conversation`, the Memory card writer with `bash scripts/verify-cargo.sh build -p hide-memory --example journey_memory` and the composer judge with `bash scripts/verify-cargo.sh build -p hide-agent-adapter --example journey_composer` and the pane holder with `bash scripts/verify-cargo.sh build -p hide-holder --bin hide-holder`, then run it from the worktree.
`--agents claude-code,codex` narrows the rows and `--model ID=MODEL` passes a model through the product's own flag.
`--fake-model` measures every agent Hide supports at its pinned CLI with no request to a provider, and the plain local run measures the CLI and login installed on the machine; a release runs the first on the Mac and reads the second from the [daily real-login journey](#the-daily-real-login-journey).
Run them one after the other, never side by side: both start a private `hided` from this worktree's build, and a local fake run leases the CLI cache.
agy is measured by both on the Mac through the private daemon home (below), the fake run on the installed agy rather than the pinned one, since it keeps the fake run's local exception.
On 2026-10-25 the local fake run failed OpenCode's `start` on this Mac (its server answered HTTP 500 under the private sandbox, which no smaller sandbox reproduced) alone as well as beside others, and stopped the run before the agents after it, so leave it out of the local fake run's `--agents` until that closes; the fake model lane on CI measures it.
It reuses `scripts/agent_live_check`'s isolation ([Run isolation](#run-isolation)): this worktree's `hided` on private state with the kit installed into a private daemon home, the write sandbox and the process guardian.
The daemon starts without `XDG_STATE_HOME`, like an app opened from the Dock, while the pane shell inherits private XDG folders and no blanket `HIDE_STATE_DIR`.
CI uses the daemon home's default `.hide/state`; local mode names its state outside the sandbox's writable probe explicitly for the daemon and agent wrappers.
The kit captures that state folder in every installed hook and extension, so a native start whose hook keeps only HOME, the shell's XDG folder and its pane identity still reaches the candidate.
The regression at the helper's process boundary removes all inherited Hide routes for every supported hook transport and requires the captured folder to deliver its letter.
Claude keeps the operator's HOME and reads the daemon home's `.claude` through `CLAUDE_CONFIG_DIR`, which the pane's `claude` sets on every start, Hide's own Wake and Fork restarts included: its settings with the kit's hooks, its sessions, where the candidate's reader and usage ledger read them, and its global config, a `.config.json` the journey writes before Claude first runs with onboarding finished and the measured repository trusted, which is also the file the candidate records each spawned worktree's trust in.
Claude Code 2.1.307 takes a folder's trust only from the folder, its repository's main checkout or a folder between them, never from one above the repository, so the operator's trust of their home folder no longer reaches the measured clone (the release run of 2026-10-22 stopped at the trust question); the trust Claude reads is now the product's own.
Its keychain entry would be named after that folder too; `CLAUDE_SECURESTORAGE_CONFIG_DIR` set empty names the default `~/.claude` instead (Claude's secure-storage naming, read in the 2.1.307 bundle, not a documented setting), so the login stays the operator's own entry, never copied, and `claude auth status` answers `loggedIn` through it; when a Claude release stops honouring it, the agent reads `not logged in` and is `not measured`.
Codex reads a private `CODEX_HOME` holding a 0600 copy of its login, removed at the end, and the measured repository's trust, written only there.
Grok and Pi keep the operator's HOME too and read a private folder of the daemon home through the variable each documents for it (`GROK_HOME`, `PI_CODING_AGENT_DIR`), holding a 0600 copy of the login and, for Grok, the measured repository's folder trust; the candidate records the trust of the `start_untrusted` repository, whose worktree Grok keys under its main checkout, in that same `trusted_folders.toml`, since it is the daemon home's `.grok`.
OpenCode keeps the operator's HOME too and reads the daemon home's folders: its configuration from `.config/opencode`, where the kit puts Hide's plugin whatever `XDG_CONFIG_HOME` says, holding an `opencode.json` with only the operator's model choice and provider settings, so their MCP servers and permissions stay theirs, and exactly the variables the chosen providers' blocks name as `{env:NAME}` (the providers of `model` and `small_model`), read from the shell running the journey into 0600 files under the probe that the pane's `opencode` reads at each start, so no value is written into the wrapper or the report, which names the variables only; a provider whose variable the shell does not set leaves OpenCode `not measured` with the variable's name; its sessions and a 0600 copy of its login from the probe's own `XDG_DATA_HOME`, the folder the daemon and Hide's reader read them from: OpenCode 2.0.29 keeps the login in its database (`opencode.db`, the active rows of `credential`) and ignores an `auth.json`, which an older OpenCode's login may still be, so both are copied when there.
Naming a different data folder for the agent than the daemon has is a harness bug, not a product finding: on 2026-10-18 it made the reader answer `session_file_missing` for a session OpenCode had stored.
OpenCode 2 runs every terminal's sessions in one background server that outlives them, on the port its `service.json` names, where the operator's server may listen; the journey names a free port in the private `service.json` in every mode, marks the agent's environment (`HIDE_JOURNEY_OPENCODE`, which the server inherits), counts the marked servers after Sleep and Wake (more than one is a product finding), stops the agent's server once its cells are settled, so it holds no memory under the run's 2 GiB cap while the later agents run (left running, its 0.3 GB put omp's fork past the cap on Windows, 2026-10-18), and on every exit path stops any still running with OpenCode's `service stop`, admitted past the run's deadline and a cancellation as the rest of the teardown is, and then a signal to any still running, before the run's owner closes; the owner's close then ends whatever the run owns, the server included (on Windows, where no other process's environment can be read to signal it, the server is a member of the run's job), and a server still answering after that close fails the run.
omp and agy run in the daemon home itself: each keeps its sessions (and agy its hooks and folder trust) in a folder named from its own HOME and no variable moves it, so local mode starts it with HOME set to the private daemon home, where the kit writes its hooks and Hide's reader names the same folder, as hided and each share one HOME in the product.
agy 1.5.18's `--settings` takes `settings.json` keys only, not a hooks file, so this is also what keeps the operator's own `~/.gemini/config/hooks.json`, whose `hide` block runs the installed Hide's hooks, out of the run; agy logs `loaded 1 named hooks from 1 hooks.json file(s)` there against 3 in the operator's HOME, and the guard compares that file and agy's settings before and after the run.
agy's sign-in is one keychain item, which agy finds through HOME's `Library/Keychains`, so local mode links that folder of the daemon home to the operator's before agy first runs: the login stays the operator's own item, read and refreshed in place and never copied, and `agy models`, which reads the account and runs no model turn, must list a model or agy is `not measured` as not logged in.
Before agy first runs, that HOME also gets the finished first-run status a used agy keeps (`.gemini/antigravity-cli/cache/onboarding.json`, the one CI mode writes): in a new HOME agy 1.5.18 opens its color scheme and data-use notice, which took the journey's later input on 2026-11-28.
The candidate `hided` shares that HOME, so in a run that measures agy it reads the operator's keychain as an installed Hide does; Hide only reads a keychain item, never writes one.
A run with the fake model makes no link, so agy reaches only its fake.
That home's `.omp/agent` holds a 0600 copy of the login database (`agent.db` with its `-wal` and `-shm`), taken only while no process has it open, and of the operator's `config.yml` model roles; an OAuth login in it is judged by the same expiry rule as Grok's and Pi's.
The candidate's Hide AI is off in local mode (`enabled: false` in the private home's `ai.json`), since it would run the operator's signed-in CLI with the private HOME; a request from it fails the run (exit 2).
In CI mode it stays on, and the report counts its model requests by provider apart from each agent's budget.
The journey writes no operator file; an entry for the run's paths in the operator's `~/.claude.json` or `~/.claude/projects` would be Claude's own, and is left alone and listed: by key, and by exact folder path.
No provider key in the operator's shell reaches an agent unless its route names it: every variable whose name ends in `_API_KEY`, and `ANTHROPIC_AUTH_TOKEN` and the cloud credentials, is left out of the run's environment, so an agent reaches a provider only through the login or key its route gives it (omp 18.7.0 had sent its background requests to Google with the shell's `GEMINI_API_KEY`), and the one route that names keys is OpenCode's chosen provider's.
Hide records folder trust for each worktree it spawns an agent into, and must record Codex's and Claude's only in the private folders the agents read: before the cleanup and after it the journey reads the operator's `~/.codex/config.toml` and `~/.claude.json` for trust entries naming a path of the run.
A Codex entry there is an isolation failure (exit 2); a Claude one is reported by key, and one left after the cleanup is listed as a product finding.
Every exit, a stop and the deadline included, ends the agents, panes, holders and `hided` and confirms it, and then removes the probe, the clone with the run's `journey/<run-id>-<agent>` branches and their worktrees in it; while an agent's end is unconfirmed the probe stays.
Never run a cargo build or test while it runs: either relinks `target/debug` under the running `hided`.

### The daily real-login journey

A real login is measured every day on the Mac mini, in a standard macOS account that exists only for it (`hidejourney`) and signs in to every agent itself, rather than on the operator's Mac on release day, where an expired login, a shared usage limit or an update prompt left at least two of seven agents without a result in every release from v1.2.8 to v1.2.13.
`scripts/agent-journey-daily.py run` (`scripts/agent_journey/daily.py`), started at 05:00 Asia/Seoul by a LaunchAgent in that account's login session, after the nightly, moves the account's one checkout (`~/journey/hide`) to main, installs the CLIs `contracts/agent-clis.json` pins into a folder of their own once per pin table, builds the binaries [Local mode](#local-mode-macos) lists with the machine's Rust toolchain read only and its own Cargo and terminal parser caches, while holding the machine's shared cargo lock and no longer, runs the local journey on every agent and replaces one file, `~/journey/record.json` in that account, which the morning check reads over SSH from the operator's Mac; the account holds no GitHub login, since the operator's GitHub account administers the repository and agents run in that account.
The record is one JSON object: `format` (1), `started` (local time, to the second), `minutes`, `source` (`main` or `request <commit>`), `request` (the id `request` printed, or null), `commit`, `run`, `exit` (the journey's exit code), `if_stale` (what an old record means) and `agents`, one entry per agent with `id`, `cli` (its version), `result`, `failed` (the names of its failed cells), `cells` (a count per status) and, when it was asked, `outside`; and `stores_mb`, the agents' stores in the account after the run.
`run` is `running` from the run's start, `ok` only for a run that finished, and otherwise names what stopped it: `agent stores over cap`, `checkout failed`, `CLI install failed`, `build lock not free` (the shared cargo lock stayed taken for three hours), `build failed`, `journey left no report`, `<step> timed out` (`fetch`, `install`, `build`, `journey`), `setup or cleanup failure`, `runner stopped` (launchd stopped it) or `runner failed: <kind of error>`; a record left `running` past the run's caps means the runner itself was killed.
No reason, screen text, path or account name reaches it; the run's report and failure captures stay in its folder on the mini (`~/journey/hide/agents/runs/daily-<time>/`).
Before the journey each agent answers one prompt outside Hide, in a folder of the account's kept for it (`~/journey/probe`), and only the ones that answer are measured: whether an agent is signed in is its CLI's answer, never the journey's reading of its login files, which on this account refuses no agent.
An agent that does not answer is not measured but keeps its entry, and `outside` says what it said instead, read on the machine and kept nowhere, the log included: `login needed` (its `result` too) only for a refusal of the sign-in itself, `usage limit`, `update needed`, or `agent error` for no answer in time or anything else (its `result` `not measured`).
An agent's `result` is otherwise what the journey saw: `pass`, `fail`, `login in use` (an agent someone left running in the account holds its login, which the journey never copies; quit it there), `not measured` or `excluded`.
An agent with a failed cell answers once more after the journey, and `outside` says what it did: `answers`, or the kind of what it said instead.
`outside` goes beside `result`, never over it: a cell Hide failed stays failed whatever the agent's state, since a later lapse of the login does not explain an earlier failure.
Any `fail` stops a release whatever its `outside`: an agent state only says what to put right first (sign the account in again, wait out a limit), after which the release asks a new run; it goes on once a run on its source has no `fail`, or the operator has written an exception for that version.
The run needs the account's login session, whose keychain holds Claude Code's and agy's logins and is locked to an SSH session and a LaunchDaemon; a restart of the mini ends that session, and the daily run with it, until someone logs in to the account again (Screen Sharing, then closing the window without logging out), and a record older than a day says so (its `if_stale`).
On that account (it holds `~/.hide-journey-account` and is not an administrator, `scripts/agent_journey/account.py`) the logins belong to the journey alone: a login copy an agent refreshed inside the run is written back to the account once the run's cleanup has ended every process and its configuration check has read the account's files, when the account's file has not changed since the copy, and no refresh window refuses a login (the Codex and OAuth expiry rules under [Cells, reasons and exit codes](#cells-reasons-and-exit-codes)).
Every command of a run (the checkout, the CLI install, the build, the journey, each prompt outside Hide) runs under the live check's process owner (`agent_live_check.processes.OwnedProcesses`), whose guardian ends the command's whole tree at the command's deadline, with the run, or when the runner itself dies, SIGKILL included; the build's owner allows a parallel build's processes and memory, past an agent's limits (`Limits`), and `lockf` holds the shared cargo lock only while the build it runs lives.
The log names each command and its exit and nothing a command printed, which can carry a path, an account or a secret; a failed build or install is read again by running it by hand on the mini.
After each run it keeps the newest seven run folders within 2 GiB (a run's folder is about 35 MB) and fourteen logs within 64 MiB, and keeps launchd's and setup's logs to their last 64 KiB; a `target` past 30 GiB, a Cargo home past 4 GiB or a terminal parser cache past 2 GiB is removed before and after the build.
These are what a run keeps, checked between its steps, not limits on what a step writes while it runs: a disk that fills during a step fails that step, and the record names it.
It removes nothing in `/private/tmp`: the journey removes the folder it made there (`agent_live_check/runtime.py`), and the rest belongs to the agents, as any account's does.
The prompt outside Hide keeps no session for Claude Code, Codex, Pi and omp (`--no-session-persistence`, `--ephemeral`, `--no-session`); OpenCode, Grok and Antigravity have no such option.
The agents' own stores in the account (`~/.claude`, `~/.codex`, `~/.local/share/opencode`, `~/.pi`, `~/.omp`, `~/.grok`, `~/.gemini`) are measured against an 8 GiB cap together, before any agent runs and again after the run.
Above the cap, the runner records `agent stores over cap` and exits unsuccessfully, including when every journey cell passed but the run grew the stores past the cap; a preflight excess starts no work.
It never deletes anything from these stores: a session's age does not prove it ended, and clearing space belongs to the operator, whom the morning check tells.
The runner removes only its own old run folders and logs, older CLI folders and caches past their caps, and only when it runs as `hidejourney`, in that account's own home holding the marker, with no link anywhere from the home through the removed path (`scripts/agent_journey/account.py`, `removable`).
CLI links are replaced atomically through that same account/path gate, which permits only the final CLI name to be a link; a consumed request is moved into its run folder instead of deleted.
On `agent stores over cap` a person signs in to the account, sees what holds the space with `du -sh ~/.claude ~/.codex ~/.local/share/opencode ~/.pi ~/.omp ~/.grok ~/.gemini`, removes what an agent can rebuild (an old update download under `~/.codex/packages` or `~/.grok/downloads`, an old Antigravity conversation), and requests a run.
A release asks the same run on its source over SSH as the account, `python3 ~/journey/hide/scripts/agent-journey-daily.py request --commit <source>`, which hands it to the account's session (a run outside it would find the keychain locked), and prints the request's id; `... status` prints the record, and the release reads it until its `request` is that id and its `run` is no longer `running`.
A run already going on takes a request made meanwhile when it ends, so the wait is at most two runs' caps (`RUN_SECONDS`, about eight and a half hours each with a three-hour wait for the lock; a run takes about half an hour), past which the release stops and a `running` record means the runner was killed.
Setup, once: an administrator makes the standard account (`sudo sysadminctl -addUser hidejourney -password -`) and, where Remote Login and Screen Sharing admit administrators only, as on the mini, adds it to both (`sudo dscl . -append /Groups/com.apple.access_ssh GroupMembership hidejourney` and the same for `com.apple.access_screensharing`); then, as the account, clone with-hide/hide into `~/journey/hide` (a full clone: the journey's shared clone of it checks every object, which a partial clone fetches one by one past the journey's command cap), then `python3 scripts/agent-journey-daily.py setup --cargo-lock <the machine's shared cargo lock> --toolchain-bin <the folder of its rustup cargo> --rustup-home <its RUSTUP_HOME>`, which marks the account, installs the CLIs and the LaunchAgent; a person then signs the account in to each agent in its login session.

### The fake model (`--fake-model`)

With `--fake-model`, in either mode, each real CLI with Hide's real kit is answered by the journey's fake model (`scripts/agent_journey/fake_model.py`) instead of a provider, and no login is supplied to an agent or a provider.
It speaks OpenAI Chat Completions and Responses, Anthropic Messages and Gemini `generateContent`, streamed or whole, with usage in each provider's shape, and answers a turn with the last token of what the request sends after the model's own last turn, a token inside Hide's Project Memory blocks left out, or with the token of the Project Memory index the session started with when the turn carries none; a request that asks for JSON of a schema, as Claude Code's and Codex's title requests do, is answered with an object of that schema.
`scripts/agent_journey/fake_lane.py` writes each CLI's provider configuration into the run's daemon home, and each agent gets its own server, so its log counts that agent's model requests exactly.
Local fake mode uses a private HOME only for an adapter whose four guards can be enforced; real-login mode always keeps the operator's HOME.
Build its layout reader first with `bash scripts/verify-cargo.sh build -p hide-kit --example journey_cache`.
The local fake runner installs only the selected CLIs from `contracts/agent-clis.json` into `~/.hide/cache/journey-clis/`, whose path and 4 GiB total cap are owned by `hide_kit::layout`.
Each entry is keyed by the CLI pin, installer specification, operating system and architecture; later runs reuse its receipt and verify the executable digest and answered version.
The cap includes in-progress installations and cached downloads; crossing it fails with exit 2 and asks the operator to remove unused pins, never silently evicts another run's CLI or increases the cap.
A lease holds the cache until the run's children have ended, so another local fake run refuses a busy cache.
An unconfirmed child cleanup leaves a cache marker that refuses reuse until that run has been inspected and the marker cleared.
A failed installation removes its incomplete pin after confirming its children have ended.
An uncatchable kill can leave an incomplete pin that must be removed before retrying.
Native executables linked into the installer's temporary HOME are retained in the pin before that HOME is removed.

The four guards are enforced before or during every admitted agent's journey:

1. The executable comes only from the pinned cache, never the operator's PATH or aliases.
   The installer itself has a private HOME and a write sandbox permitting only that cache entry; the agent's controlled PATH contains the candidate wrappers, the Node runtime and system tools.
   Before installation, that exact sandbox must allow a cache write and deny both a write and a link in a disposable fixture outside the cache; otherwise installation fails.
   Grok's installer receives its target directory on PATH so it does not attempt additional links in `~/.local/bin` or `/usr/local/bin`; the sandbox still denies every write outside the pin.
2. The Rust adapter declares how automatic updates are disabled, projected into `contracts/agent-journey.json` and applied before any CLI starts.
   The agent's write sandbox also denies changes to the cached program, operator agent folders and keychain files, and permits model traffic only to loopback.
3. The run inspects the following operator watch at its start and after cleanup for traces of this run: its directory, fake server addresses with ports, and a per-run fake key (including the tail Claude stores).
   A trace in a watched file, selected database row or new top-level entry, or a watched link pointing inside the run, fails with exit 2.
   Content changes without those markers, including concurrent token refreshes and temporary entries, are reported as external changes and do not fail.
   Run paths include HOME-relative `~/` spelling and macOS `/var` and `/tmp` aliases, in plain or JSON-escaped form; a path boundary excludes similarly named sibling runs.
   Fake server addresses include both `127.0.0.1:PORT` and `localhost:PORT`, with a boundary excluding longer ports.
   A configuration file moving during a read retries at most three times; continued movement still fails with exit 2.
   Unreadable marker checks still fail with exit 2.
   Reports retain fixed item names and pass/fail only, never hashes, link targets, entry lists or configuration/login bytes; the watch never restores or changes operator files.
4. The adapter declares an API-key environment route, the provider configuration names that variable, and the fake server accepts a model request only when it carries that key.
   Missing or rejected key evidence stops the run with exit 2 after the start attempt; reports record only environment names, authenticated request counts and source references.

The watch covers the `.local/bin/claude` link, the configuration/login files below, and the top-level names under `.claude`, `.codex`, `.gemini`, `.grok`, `.omp`, `.pi` and `.local/share/opencode`.
Existing session/history append records are not compared.
New top-level entries are scanned recursively for run markers, within a shared budget of 50,000 entries and 1 GiB per snapshot; exceeding either cap fails the run.
An entry disappearing during enumeration or open, and a socket, FIFO or other special entry, contains no file trace and does not fail the watch.
Internal snapshots retain hashes and names in memory only.
The private lane admits only the process environment basics named in `PRIVATE_ENV`; provider, package-manager and agent settings come from its explicit route.
Keychain file access is denied, but access through the securityd Mach service has not been verified; no operator keychain item is queried as a probe.

The exact configuration/login paths, relative to the operator's HOME, are:

| Agent | Configuration and login paths | Source for the file boundary |
| --- | --- | --- |
| Claude Code | selected login/install keys and run-project paths in `.claude.json`; `.claude/settings.json`, `.claude/settings.local.json`, `.claude/.credentials.json` | [Official settings guide](https://code.claude.com/docs/en/settings), configuration files and authentication storage; keychain files are denied by the sandbox; securityd access is unverified. |
| Codex | `.codex/config.toml`, `.codex/auth.json`, `.codex/hooks.json`, `.codex/.credentials.json` | [Pinned core sources](https://github.com/openai/codex/tree/rust-v0.163.0/codex-rs/core/src), config, auth storage and hooks. |
| Grok | `.grok/config.toml`, `.grok/auth.json`, `.grok/trusted_folders.toml`, `.grok/mcp_credentials.json` | [Official settings reference](https://docs.x.ai/build/settings/reference) and [published authentication source](https://github.com/xai-org/grok-build/tree/2bdd1d6a6369de0e8c68132ea4539e9abd9e14a8/crates/codegen/xai-grok-login); the public source is 1.0.45, without a tag for the selected 1.0.52 CLI pin. |
| Pi | `.pi/agent/settings.json`, `models.json`, `auth.json`, `oauth.json`, `mcp-auth.json`, `keybindings.json`, `trust.json`, `mcp.json` in the same folder | [Pinned package](https://www.npmjs.com/package/@earendil-works/pi-coding-agent/v/1.0.4), `dist/migrations.js`, `dist/core/auth-storage.js` and `dist/extensions/mcp/oauth.js`; startup can migrate the legacy OAuth and keybinding files. |
| omp | `.omp/agent/config.yml`, `.omp/agent/config.yaml`, `.omp/agent/models.yml`, `.omp/agent/settings.json`, `.omp/agent/secrets.yml`, `.omp/agent/secret-placeholder.key`; credential and settings rows of `.omp/agent/agent.db`, read from a private copy | [Pinned paths](https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/utils/src/dirs.ts), [settings storage](https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/coding-agent/src/session/agent-storage.ts) and [credential storage](https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/ai/src/auth/sqlite-credential-store.ts). |
| OpenCode | `.config/opencode/opencode.json`, `opencode.jsonc`, `tui.json`, `cli.json`, `service.json` in the same folder; credential rows of `.local/share/opencode/opencode.db`, read from a private copy | [Pinned credential schema](https://github.com/anomalyco/opencode/blob/v2.0.29/packages/core/src/credential/sql.ts), [database path](https://github.com/anomalyco/opencode/blob/v2.0.29/packages/cli/src/database-path.ts), [configuration migration](https://github.com/anomalyco/opencode/blob/v2.0.29/packages/cli/src/config/migrate.ts); v2 reads the old `auth.json` only for migration. |

Claude Code's mixed global file is scanned for run markers, including normalized absolute project paths.
Its login/install keys below are compared in memory to identify external changes; unrelated project entries and live counters do not produce external-change notices.
Every report uses the same privacy boundary: fixed item names and pass/fail, with external changes named separately.
Copies are kept only inside the run and removed immediately after each database read and again at unconditional cleanup.
A later run reports a leftover `watch-private` directory after an uncatchable kill; it never reuses it.

The selected keys are `oauthAccount`, `primaryApiKey`, `customApiKeyResponses`, `installMethod`, `autoUpdates`, `hasCompletedOnboarding` and `lastOnboardingVersion`.
The whole selected object is hashed canonically in memory, including the absence of a key; evidence retains only the compared key names and pass/fail, not values, project paths or hashes.
Claude Code is closed source: these names follow its configuration/onboarding format, while its official settings documentation is live rather than version-pinned.
Every absolute `projects` key is checked against the run directory, which contains the private HOME and both worktree roots; any such key at the end fails even if it was already present at the start.

OpenCode is also covered: the top-level entry names of `~/.local/share/opencode` and its configuration/login rows are watched.
The six original roots, including `~/.gemini`, remain watched.
These are the standard home paths; candidate routing overrides are stripped or point to its private home.
For omp, the comparison hashes `settings(key, value, updated_at)` ordered by `key`, and `auth_credentials(id, provider, credential_type, data, disabled_cause, identity_key, created_at, updated_at)` ordered by `id`.
For OpenCode, it hashes `credential(id, integration_id, label, value, connector_id, method_id, active, time_created, time_updated)` ordered by `id`.
Usage counters, refresh leases and session records are excluded.
The reader copies each raw database and any WAL to a private run folder, checks their identity, size, mode and modification time before and after copying, opens only that copy with SQLite, and removes it before reading the next database.
On macOS, the already-open source descriptor is cloned with `fclonefileat`; unsupported or cross-volume cloning falls back to a 1 MiB chunked copy, without streaming the cloned database to hash it.
The database plus WAL has a fixed 1 GiB cap, separate from the 16 MiB cap for configuration bytes and returned credential/settings rows.
The larger database cap accounts for session records sharing the database; those records are never returned or hashed into the comparison.
Only one database bundle exists in the private copy directory at a time, and an out-of-space failure reports its errno with exit 2.
It never opens the operator database with SQLite, including read-only mode, and never copies or creates its SHM.
A concurrent change during copying retries the whole bundle at most three times; continued movement, an unreadable schema, a corrupt queried row or a crossed copy/row budget fails with exit 2.
Only the selected row queries run; a whole-database integrity scan is unnecessary for this watch.
Top-level entry enumeration and database row reads use the existing configuration-file count cap.

Claude Code, Codex, Grok, OpenCode, Pi and omp declare these routes.
Their update policies are respectively `DISABLE_AUTOUPDATER`, `check_for_update_on_startup = false`, `GROK_DISABLE_AUTOUPDATER`, `update: disable`, `PI_OFFLINE` and `startup.checkUpdate: false` (omp checks for a version but does not automatically install it).
agy keeps the local exception (no API-key environment is proven for its private HOME), so it runs on its existing local route, the daemon home, with the fake model's key and no keychain link.
Cursor remains excluded by operator decision.
A missing key or update declaration keeps an adapter on its existing local fake route (`ROUTES` in `scripts/agent_journey/local.py`) with the run's fake-model key, and the report names the exception.
This preserves existing coverage: a route already measured still runs.
The private fake sandbox denies reads of the operator's `~/.agents`, including metadata reads.
Pi 1.0.4 searches a project's ancestors for `.agents/skills`, excluding only the current HOME's skills; without this boundary, a changed HOME makes the operator's skills look like project resources and adds an unrelated trust question.
Operator skills must neither enter a fake run nor alter its folder-trust measurement.
The fixture seeds no Pi trust decision, so the untrusted start's question is answered only by the trust Hide records for the worktree it made.
Private fake runs use the bounded before/after watch above instead of the real-login route's trust-entry inventory, which includes project paths.
The candidate's Hide AI is off in both fake modes, and native titles are what the title cell reads.
The macOS fake CI lane temporarily records Grok's authentication method, key-variable name/presence, and wrapper HOME/config paths relative to the run to distinguish a key-route failure from bypassing the wrapper.
It streams the native debug log through a private FIFO, retains only the selected facts, and removes the FIFO at cleanup; the reader has a 32 MiB input cap, a 4 MiB line cap and a 64-event cap.
The configured route and the native model-config observation are separate evidence; this diagnostic does not trace filesystem opens.
`scripts/tests/test_agent_journey_private_home.py` exercises content, top-level entry and link changes on fake watch roots, concurrent SQLite copies, unchanged source bytes, missing proof, cache refusal and authenticated requests; no test watches or changes the operator's folders.
The report is marked as a fake model run with what a fake model cannot show: it proves the CLI and Hide's kit, never a provider, a login or a quota, and its rows are kept apart from a signed-in run's.

### The CI lanes

`.github/workflows/agent-journey.yml` runs the journey with `--mode ci`, where each agent runs in the runner's disposable HOME with no sandbox and no key: the stand-in and fake model lanes on the core's own engine on Linux and macOS; Windows runs no journey until a holder can leave the CI job ([INSTALL.md](INSTALL.md#what-each-system-supports)).
`--mode ci` refuses a run with neither `--fixture-bin` nor `--fake-model`: no lane signs an agent in, by the operator's decision of 2026-10-27, because what only a login proves (the provider's sign-in, quota and billed usage) is the provider's rather than Hide's code, while the signed-in lane cost keys and a daily quota rotation and failed for the provider's reasons; a release measures a real login on the Mac ([Local mode](#local-mode-macos)).
Every lane that runs a real CLI installs it with `scripts/install-agent-clis.py` at the version `contracts/agent-clis.json` pins, the one place a CI agent version is written (`agent-trust-contract.yml` installs from it too); npm installs run no package's install scripts but those a row names (Claude Code's and OpenCode's, which place their native program); agy's installer serves only its latest release, so its row records each system's file and sha512 and the install downloads that file (contracts/README.md, which says how to move agy's pin); a CLI that answers another version than its row fails the install and the lane, so a vendor release moves the pin in a pull request, which plans the `agent CLIs` lane (`agent-clis.yml`, every pinned CLI installed on Linux and Windows) before any lane measures it.
The real-CLI fake-model lane passed all declared cells of all seven selected agents on Linux, macOS and Windows in [run 39152230964](https://github.com/with-hide/hide/actions/runs/39152230964), 2026-10-19 KST (2026-10-18 UTC); [INSTALL.md](INSTALL.md#what-each-system-supports) records the measured support and remaining gaps.
On Windows the `windows forms` job also runs `scripts/tests/test_agent_live_windows.py`: an owner that dies takes its children's trees with it, every cap is the Unix guardian's and a crossed one is a named failure, private files admit only this account, the pane commands and launchers keep their arguments and exit status, and the run's folder leaves the account's Path as it found it.
Every CI lane builds the controller's spawn provider (`web/e2e/shims/spawn-provider.c`) before the run and passes it with `--controller-provider`, as it builds the stand-ins, since a Windows link can outlast the guardian's 15-second command cap; a run by hand builds it itself, and a command asked to run past the cap is refused rather than shortened.
The journey reads what hide and the agents write as UTF-8 and refuses to start outside Python's UTF-8 mode: the workflow sets `PYTHONUTF8=1`, and a run by hand on Windows is `python -X utf8 scripts/agent-journey-check.py ...`.
- The stand-in lane (`fixture`) puts the compiled `web/e2e/shims/claude-shim.c` in place of Claude Code and Codex with `--fixture-bin` and passes only when both pass `start`, `reply`, `integration`, `guidance_memory`, `letter`, `sleep_wake` and `resume`, and fail none; `letter_busy`, every `scene_<name>`, `composer`, `fork`, `title` and `usage` read `not measured`, since the C stand-in imitates none of those behaviors, and all running-agent letters are typed.
  Its fixed empty composers carry Claude Code's rule frame and Codex's dim placeholder so ordinary letter delivery passes the product's composer preflight; they measure no draft editing, erasure, menu or held turn.
  The stand-in answers a turn as the fake model does: the last token its prompt or its prompt hook's context carries outside Project Memory's blocks, or else the one in the Memory index its start hook printed, so a start whose guidance lost the run's card fails `guidance_memory` here too.
  The stand-in runs the hook commands the kit installed and writes each CLI's session file format, so a change that breaks the journey's verdicts, the hooks' path into Hide or the cleanup fails it; its report is marked `fixture` with what a stand-in cannot show, and is never a release's agent evidence.
  `pr.yml` runs it on Linux, with `windows forms`, when the journey's code, the live check, the shims or a crate's product code change (`scripts/ci-plan.py`; [TESTING.md](TESTING.md#which-lanes-a-pull-request-runs)), `nightly.yml` and the public `release-candidate.yml` every time.
- The fake model lane (`fake`, nightly and release) runs every active adapter in the generated `contracts/agent-journey.json` with `--fake-model`, keyless, and installs every CLI from `contracts/agent-clis.json` with `--all`.
  Each agent has its own fake model, which answers at most the agent's request budget of model requests and twice that of every request, then answers 429 and the run fails the agent's budget, and which refuses a chunked or oversized body and closes its connection.
  The lane passes only when every declared cell of every active adapter passes, every undeclared cell is `N/A`, and no agent's cell fails.
  A missing row, missing cell, `not measured`, `pending`, or `N/A` for declared behavior fails even when the report's selected-agent list omits the agent or its own exit code says success.
  Run 39152230964 is green for those two and all other selected agents on all three systems; the workflow still runs the stand-in lane as harness coverage, and its synthetic results are kept apart from the real-CLI evidence.
`scripts/agent-journey-lane.py` turns a report into the lane's verdict and its annotations, and the lane keeps the report as an artifact.

### The agent canary

Every lane above measures the pins, so a vendor release that breaks Hide would otherwise reach an operator who updated before any lane saw it.
The canary is a set of jobs in `.github/workflows/nightly.yml` (`agent canary latest releases`, `agent canary journey`, `agent canary record`), on the nightly's schedule and commit: on Linux every day and on macOS on Monday and Thursday, the days the nightly runs macOS ([TESTING.md](TESTING.md#nightly-failures)).
It reads each CLI's latest release where that CLI's own installer reads it (`scripts/agent-cli-latest.py`: npm's `latest` tag, Grok's `stable` channel, omp's latest GitHub release, agy's manifest of each system with its file and sha512), and runs the fake model lane with that table in place of the pins (`agent-journey.yml`'s `clis-table`, which the install, the report's version check and the lane's verdict read through `HIDE_AGENT_CLIS_TABLE`, and its `report-name`, so the reports are `agent-canary-latest-<system>`); the stand-ins, which measure no CLI, are left out.
A source that answers no version fails the run rather than measuring the pin under the latest's name.
Windows runs no canary journey while a holder cannot leave the CI job ([INSTALL.md](INSTALL.md)).
The pins are measured beside it by the same run's `agent journey` job on the same commit, whose fake model reports (`agent-journey-fake-<system>`) the record reads as the pinned measurement, so the canary starts no journey of its own at the pins.
Each report sits at its artifact's root; from 2026-11-03 to 2026-11-28 the controller's evidence rode in the same artifact, which rooted the report one folder down, and every agent read `no report` (`scripts/tests/test_agent_canary.py` holds the layout).
`scripts/agent-canary-record.py` judges each agent on each system the run measured and keeps the result in one issue labelled `agent-canary`, with the other development issues ([TESTING.md](TESTING.md#flaky-tests)), "Agent CLI support record": per agent the latest version checked and its verdict on each system, the minimum Hide integrates (`minimum_version` in `contracts/agent-journey.json`, [agent-hooks.md](agent-hooks.md#the-oldest-version-of-each-agent)), the last version that passed and when, and the pin, with the state the next run reads in a comment of the body, so nothing is committed.
The record keeps each agent's last verdict on each system with the version it measured, and a run replaces only the systems it measured: a day that measures Linux alone leaves a macOS failure standing, and one for an older release than the one checked now reads `unknown` until macOS measures the current one, so a failure issue closes and `Last passed` moves only when every system the record holds passes the current release.
The record is issue #2552, found by its number (`RECORD_ISSUE`), which the release gate exempts by the same number; a closed record stops the job rather than being replaced.
The record job fails on what its run measured, not on a system it left for another day.
An agent passes on a system when every declared cell came out as declared there; a miss the pin does not repeat on that system is the release's (`fail`); a miss the pin repeats is Hide's (`⚠️ Hide`), as is every miss of an agent whose latest release is its pin; a missing report, or a pin that was not measured or not installed there, leaves it `unknown`, blaming no one.
On 2026-10-29 Hide's own Memory aging (#1816) failed `guidance_memory` for every agent, and before the pin was measured beside the release the canary filed five agent releases for it (with-hide/hide-private#341, #343 to #346; #358).
An agent whose latest release fails for its own reason gets one issue naming each system and cell and saying its pin passes them on the same commit, a comment when a later release fails differently, and the issue is closed when a release passes; the fix moves the pin in its own pull request, whose CI proves it on that version.
What the pins miss is filed once, by the nightly's report job from `agent journey` as a `nightly-failure` issue; the report job never reads the canary's jobs, so neither a vendor's break nor Hide's is filed twice.
A run of another branch writes no issue: the record job reads the record and shows the table it would write, and the issues it would open, comment on or close, in its job summary (`gh workflow run nightly.yml --ref <branch> -f lane=linux`).
No pull request is opened for a release that passes: the pins move when a change needs them.
An open `agent-canary` issue other than the record stops a release candidate ([CONTRIBUTING.md](../CONTRIBUTING.md#releases)).
Every cell runs against the latest release too, so a release that stops holding a launched brief through a new start screen, takes a brief that starts with `-` or `@` for an option or a file, or submits it twice fails `start` or `launch_brief` on the day it is published, and its pin's pass names it the release's; such a cell goes back to typing by changing its declaration, the standard of [delivery.md](delivery.md#the-input-ladder).

The runner and the lane judge load the same generated adapter contract through `scripts/agent_journey/contract.py`, refusing duplicate ids, missing or unknown cells, and non-boolean declarations.
A skipped cell is never proof of support.
`scripts/tests/test_agent_journey_contract.py` requires every active adapter's local-isolation, CI home and fake-model routes, a matching CLI pin at or above its minimum, its folder in the operator watch and its rows in the guides that list every agent, and names all an agent lacks in one verdict, so adding an adapter without its journey setup fails the script suite ([agent-hooks.md: Adding an agent](agent-hooks.md#adding-an-agent)).
The adapter's independent support matrix also requires explicit guidance, automatic Memory injection and title-reader decisions, including evidence and closure conditions for an absence.
Its journey export refuses a startable guidance-only combination without a matching probe, since the current context probe requires a private Memory-card token; a declared guidance path cannot disappear as `N/A`.
The hook contract checks declared native context against the installed start/prompt commands and Memory invocation flag, while installed plugin host suites check first and later prompt delivery; an installed hook alone is never evidence of model-context injection.
`scripts/tests/test_agent_journey_lane.py` removes each active agent and declared cell in turn and requires failure; `test_agent_journey_workflow.py` also checks that the workflow has no separate fake-lane agent selection and still fits the enlarged run inside its time caps.
These checks inspect candidate-core state, installed hooks and real CLI output; they do not open the Electron window and do not prove native label rendering or a permission menu's appearance.
The journey alone runs by hand: `gh workflow run agent-journey.yml --ref <branch> -f systems='["linux","macos","windows"]' -f fake=true`.

The final main measurement is [run 39152230964](https://github.com/with-hide/hide/actions/runs/39152230964), 2026-10-19 KST (2026-10-18 UTC), at `ac4a409ba`.
Each system's `report.json`, not just its job verdict, shows 76 passing cells, one `N/A` cell (Grok's undeclared `guidance_memory`) and eleven excluded Cursor cells, with exit 0, no failed cells, no request-budget failures and confirmed cleanup.
The six other selected agents pass all eleven cells on every system.
This supersedes the earlier Windows journey failures, OpenCode 2 fork gap and agy session/fork failure, as well as the macOS Grok letter failure of run 39134341492; those failures are not current support gaps.

| Agent | CLI measured | macOS | Windows | Linux | Native title source | Model requests per system / budget |
| --- | --- | --- | --- | --- | --- | --- |
| Claude Code | 2.1.302 | 11 pass | 11 pass | 11 pass | automatic: its own title request | 8 / 18 |
| Codex | 0.163.0 | 11 pass | 11 pass | 11 pass | automatic: its own title request | 8 / 18 |
| Grok | 1.0.52 | 10 pass, Memory N/A | 10 pass, Memory N/A | 10 pass, Memory N/A | automatic: its own title request | 19 / 20 |
| OpenCode | 2.0.29 | 11 pass | 11 pass | 11 pass | automatic: its own title request | 8 / 18 |
| Pi | 1.0.4 | 11 pass | 11 pass | 11 pass | named: `/name`, as an operator names a session | 6 / 18 |
| omp | 18.7.0 | 11 pass | 11 pass | 11 pass | automatic: its own title request | 8 / 18 |
| Antigravity | 1.4.2 | 11 pass | 11 pass | 11 pass | automatic: its own title request | 8 / 18 |
| Cursor | not run | excluded | excluded | excluded | not measured | not measured |

The `letter` evidence on every system shows one bell attempt and `hook_confirmed: true` for Claude Code, Codex and Grok, and next-prompt delivery with `hook_confirmed: true` and no bell for OpenCode, Pi, omp and agy.
Grok's bell turn is measured here; older reports whose `letter` is `not measured` remain unmeasured and cannot prove another letter path.
No `letter` cell sends during a running tool, so this run does not close the per-agent mid-turn gaps in [INSTALL.md](INSTALL.md#what-each-system-supports), or measure every hook event, picker or permission dialog.
The `start_untrusted` cells prove the prepared worktree starts, not how the engine classifies an open folder-trust dialog; agy's bell gap remains.
The successful Windows `sleep_wake` cells do not cover a draft preventing a clean quit and forcing process termination; that separate gap also remains in INSTALL.md.
The fake model proves no provider login, quota or billed usage; a release measures those on the Mac.
Physical input and the desktop window are not measured.
Hide AI's goal title is a separate path this table does not measure: Hide AI is off in the fake-model journey (D-54).
Product follow-up: agy's first-run onboarding holds the first prompt of an agy that was never set up, as Hide's spawn of it on a new machine would meet it.

## A device check

`desktop/e2e/remote-workspace.spec.ts` covers remote routes and `desktop/e2e/device-kit.spec.ts` the install kit against an isolated SSH server; a check against a real device is for what those specs cannot reach.
That server logs in as the account running the suite and connecting with consent installs Hide's kit there, so its sessions must get a private `HOME` (`SetEnv` in its config); `desktop/e2e/device-home.ts` describes the setup and refuses to register a device until it has proved both.
`SetEnv` reaches the commands a session runs but not its SFTP, which spells `~/` from the account's own home, so the consent folders (`HIDE_HOST_HELPER_ROOT`, `HIDE_HOST_CLI_DIR`) must be absolute paths inside the private `HOME`: on 2026-10-09 a probe that kept the `~/` defaults uploaded its helper into the real account's `~/.hide/host-helper` while its commands ran in the private one.

- Drive the device from a private hided: the web e2e fixtures `startEngine` and `startHided` with the fixture home's `.ssh` linked to the operator's, because hided resolves the alias from `$HOME/.ssh/config`.
- Register the device with `register_device` and `host_consent: false`, which installs no helper and no kit on the device; a check that needs the kit there needs a private `HOME` on the device too.
- A device is named by its machine's own id once it first connects ([ARCHITECTURE.md](ARCHITECTURE.md#a-devices-id)), so read it back by its alias, not by an id you chose; an isolated sshd on the candidate's own Mac is that same machine and is refused as it, so give each alias its own id with `SetEnv HIDE_MACHINE_ID=<id>` in the client config and `AcceptEnv HIDE_MACHINE_ID` in the server's (`desktop/e2e/device-home.ts`).
- On a device you cannot give a private `HOME` through its sshd (a shared Windows PC, whose OpenSSH config is the operator's), start the candidate with `HIDE_DEV_DEVICE_HOME` naming a home of its own on the device, `~/` and a path below the account's home or an absolute device path (`C:/...` on Windows).
  From then on `~/` in the consent folders means that home, so leave `HIDE_HOST_HELPER_ROOT` and `HIDE_HOST_CLI_DIR` at their defaults (`~/.hide/host-helper`, `~/.local/bin`); a value that names the device home again nests it inside itself.
  The device's start script makes that folder private where it is missing and starts the helper with it as `HOME`, and on Windows as `USERPROFILE` and `HOME` with `APPDATA`, `LOCALAPPDATA`, `TEMP` and `TMP` made inside it, clears every variable that would move a folder elsewhere (`hide_host::serve::HOME_FOLDER_VARIABLES`: `HIDE_STATE_DIR`, the `XDG_*` base folders, `CLAUDE_CONFIG_DIR`, `CURSOR_CONFIG_DIR`, `ZDOTDIR`), whatever the account's environment set them to, and sets each agent's declared home variable to its folder inside that home (`agent_home_variables`, today `CODEX_HOME=<home>/.codex`: on 2026-11-04 Codex 0.166 in a Windows candidate's pane ignored `USERPROFILE`, read the real profile's `.codex` and wrote a trust table into its `config.toml`); the helper reads its home only through `hide_platform::host::home_dir`, so the candidate's kit (hook files, `~/.hide/kit`, the `hide` command), node state, sessions, pane holders and the programs in its panes never meet the account's own.
  On 2026-11-04 a helper that read `HOME`, which Windows OpenSSH sets beside `USERPROFILE`, installed three candidates' kits into the shared PC's real profile and replaced the operator's hook entries there; `kit::tests::every_kit_location_follows_the_home_the_platform_names` now runs in the Windows lane, with every variable but the cleared ones naming the account's folders, and both start scripts' tests start the helper with each cleared variable and each agent home variable set to the account's folder and check the helper sees none of the former and every agent home inside the dev home.
  An install folder under a folder every signed-in account may change (such as `C:\hide-dev`, which inherits that from `C:\`) fails the install folder's check, so keep the device home below the account's home, such as `~/.hide-dev/<run>/home`.
  It is a development variable only, read from the candidate Mac's environment, and a value it does not take fails the daemon's check.
- Reuse one SSH connection (`-o ControlMaster=auto -o ControlPath=<short path> -o ControlPersist=120`); dozens of fresh connections fail with "Too many authentication failures".
- A web-attached pane grows its row count, so read it with a large `--lines`.
- Run every remote cleanup after the local daemon and server stop, or in its own `try`; an ssh that threw inside `finally` once leaked a hided.
