# Before an e2e run, manual native QA and run isolation

- Code: `desktop/e2e/fixture.ts`, `desktop/e2e/electron-window.ts`, `web/e2e/ime.ts`, `web/e2e/pane-holders.mjs`, `web/src/areaCycle.test.ts`, `scripts/agent_live_check/`
- Index: [VERIFICATION.md](../VERIFICATION.md)

## Before an e2e run

- Build the current web shell with `bash scripts/verify-web.sh web build` before either suite.
  The web e2e command prepares phone assets but uses the existing `web/dist`.
  The desktop e2e command builds the host before launching it.
  Neither rebuilds the daemon or CLI.
  After a merge or checkout that touches `hide-core/` or `hided/`, run `bash scripts/verify-cargo.sh cli` first; a spec that fails on behavior main already has usually means the binary predates the merge.
- Spec filters resolve against the package directory, as in `bash scripts/verify-web.sh web e2e e2e/overview-modal.spec.ts`.
  To list matching tests without a build, use `bash scripts/verify-web.sh web e2e-list e2e/overview-modal.spec.ts`.
  A list confirms selection only.
  A wrong filter prints "No tests found" and exits 1, which a pipe into `tail` hides; set `-o pipefail` and read the "N passed" line before trusting the result.
- Desktop e2e windows open on the operator's screen, behind their windows.
  Run `bash scripts/verify-web.sh desktop e2e --grep-invert @needs-focus` locally, and leave the focus tests and repeated runs (`--repeat-each`) to CI.
- A relaunch that attaches to a running daemon swaps its page within tens of milliseconds, which Playwright can miss; use `relaunch()` from `desktop/e2e/fixture.ts`, which reads the window through the main process.

## Manual native QA

Read [PERFORMANCE_TESTING.md](../PERFORMANCE_TESTING.md#2-identify-the-build-and-protect-the-operator) sections 2 and 3 first; they own isolation and the foreground boundary, and this section adds the tools.

### Why targeting is the hard part

- The operator's `/Applications/hide.app` and a packaged candidate from `desktop/out/` share the name `hide` and the bundle id `me.grab.hide.desktop`.
  Anything that resolves an app by name or bundle id reaches whichever one it finds first: open-computer-use, System Events (even `first process whose unix id is N` dereferences by name), `open -a`, and `quit app id`.
- An unpackaged `pnpm --dir desktop dev` instance and every desktop e2e instance run as `Electron` (`com.github.Electron`), so those collide with each other instead.
- Without its own `HIDE_DESKTOP_USER_DATA_DIR`, a dev instance focuses the operator's app and exits ([dev-runtime.md](../dev-runtime.md#one-instance-per-profile)).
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
   A core runs the system's Tailscale only on the account's own state folder under the account's own home as the system names it, so a candidate isolated by `HIDE_STATE_DIR` or by `HOME` alone never adds a serve entry to the operator's tailnet name; a check of the phone's direct road names the CLI with `HIDE_TAILSCALE_BIN`, and ends with `tailscale serve status` as it was before the run.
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
- Artifacts go under `agents/runs/<slug>/` ([Evidence](../contributing/pull-requests.md#evidence)); the pull request states what was observed, how, and what was not.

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
Run it only in an agreed foreground QA slot, using `bash scripts/verify-web.sh desktop e2e browser.spec.ts --project needs-focus --no-deps --grep 'area cycle native'` after building this worktree's web and desktop output.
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
On macOS the guardian reads whose a process is, its group and its birth from the kernel's process table (`sysctl` `KERN_PROC`), which answers for every user's process, and asks `proc_pidinfo`, which refuses another user's, only for memory.
A pid is one of ours still, by its birth: live, live as another user (it became a set-user-ID program such as `ps`, which keeps its birth) or a zombie; or it is not: gone, or somebody else's with another birth.
Ours is kept and signalled whichever user it runs as, and a refused signal to one still running is a failure; somebody else's is dropped and never signalled; only a table that cannot say leaves a pid unknown, which stays a failure.
Group enrollment takes membership and birth from the same kernel record, so a PID reused outside the reserved group cannot inherit its ownership.
Individual signals recheck the proven birth, and refresh once after permission refusal; only a positively terminal identity ends that signal obligation.
A changed argument pointer width makes a stale token read unknown without ending established birth ownership.
A zombie prior guardian has ended supervision; an unavailable prior guardian grants no authority to adopt its marked helper.
A final group probe denied for a zombie-only group continues bounded absence polling, because zombies remain present until reaped.
Guardian and cleanup failures end the measurement as failures rather than being reported as scene timeouts.
Per-scene integration observation and workspace close are attempted independently; their failures are reported beside any original scene failure without replacing it.
Group metadata and RSS enforce the process and memory caps; a partial host-wide resource summary never proves cleanup.
Past the memory cap the guardian ends the one process holding the most, after a fresh birth check, and goes on guarding when that process is not the child itself, such as an agent the journey's daemon started in a pane (`processes.over_memory_cap`); it writes `guardian_ended:` and the cap's reason, naming the process it ended, to the child's stderr, which is no failure of the guardian.
When the child holds the most itself, or the process it ended is still there four seconds later, it ends the whole tree as before: an agent's memory ends that agent's process, not the daemon the next agents are measured on, and the daemon's own memory still ends the run.
If Darwin's RSS read fails, one fresh look at the process table distinguishes a vanished or replaced subject, a zombie and a still-live unreadable process.
An observed replacement in the owned group retains unknown RSS; a host-wide replacement requires its own ownership proof, and a replacement outside the sampled group never inherits the old identity's ownership.
RSS measures resource use independently of ownership; a missing sample never removes a live identity from process counts, signalling or cleanup.
Vanished subjects and zombies need no RSS sample, and one that runs as another user, whose memory macOS tells nobody else, leaves the sum marked incomplete without a missed sample.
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
Past that cap the job keeps the guardian's rule (`job_over_budget`): a process other than the child that holds the most is ended alone, once Windows confirms it is still in the job, and the line naming it is kept on the job (`OwnedProcesses.ended`) instead of a stderr Windows has no guardian to write.
This replaces the committed memory #1327 capped on Windows: Windows counts every page a process committed, touched or not, so that cap ended a run Linux and macOS pass within theirs.
Between two samples the sum can pass 2 GiB by what the job's processes touch in 0.1 s; the job's own limit on committed memory stays behind it as the hard stop, at twice the cap (4 GiB), which Windows applies to each allocation, so a runaway ends there whatever a sample saw.
Its handle is never inheritable, and closing it ends what the job holds, so an owner that dies takes the tree with it.
A refused process or allocation reaches the owner through the job's completion port, and resident memory past the cap that the child holds itself is found by the thread that reads that port; either ends the job, and the owner's next end of that child fails with the cap's name, as a guardian's refusal does.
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
