# Choosing a test, waiting and ordering, reviewing a test

- Code: `contracts/`, `hide-core/src/runtime/tests/`, `hided/tests/it/`, `hide-platform/tests/it/`, `web/e2e/wait.ts`, `web/src/mobile/testPage.ts`, `web/e2e/unit-runner.ts`, `scripts/check-timed-waits.py`, `scripts/timed-waits-baseline.json`
- Index: [TESTING.md](../TESTING.md)

## Choose what to test and where

A test is bought twice: once when it is written and again every time the implementation moves underneath it.
It earns its place when a plausible bug would make it fail and a change that keeps the behavior would not.

- Assert what a caller observes: the returned state, the serialized output, the snapshot the shell receives, the bytes a pane receives, the error a caller can branch on.
  Use internal events and call counts for diagnosis unless the count is itself a contract, such as one delivery per request.
  Check that contract at the receiving end.
- Take the expected answer from outside the implementation: the requirement or approved PRD, [UI_BEHAVIOR.md](../UI_BEHAVIOR.md), [status-model.md](../status-model.md) and `contracts/`.
  A test written by reading the code records what the code does, defects included.
- Exercise private helpers through the owning module's stable behavior whenever that boundary can express the case; a helper exported only so a test can reach it means the test is on the wrong boundary.
- Cover the unavailable, malformed and refused states alongside the successful one when the type can produce them, and the first value on each side of a rule's boundary.
- A test double stands in only for a boundary this repository does not own and implements the same trait or interface as production.
  Integration tests and e2e specs do not fake the engine: they run the core's own engine over real pane holders, and a test that needs to control a pane's timing does it at the holder or the daemon's events (see [The test decides the order](#the-test-decides-the-order)).
  A core or runtime test that decides what the engine answers uses `FakeEngine` (`hide-core/src/engine/fake.rs`), whose responder answers each engine call with that method's typed answer.
- Change an expectation or fixture only when the requirement changed or the test misrepresented an unchanged requirement, and say which.
  Copying the new implementation's result into the expectation is not a reason.
- Before trusting a new test, predict which assertion fails for a realistic planted defect (a moved boundary, a dropped condition, a failure handled as success), make the change, and confirm the prediction; a test that stays green is thin.

### Choosing what to keep

Name a plausible regression, who would notice it and which existing test would fail.
Do not repair flaky tests one by one, because repairing all of them costs more than it returns.
Check first what the failing assertion protects: delete a test of little value, and repair only one that guards behavior whose loss does a user real harm.
A test can protect a valuable outcome and still contain a redundant assertion.

| Decision | When to use it | Evidence to keep |
| --- | --- | --- |
| Delete | The requirement is retired, the assertion only mirrors implementation, another test catches the same fault at the same boundary, or the fault would do a user too little harm to be worth the upkeep. | Cite the retired requirement, explain why no caller relies on the detail, point to the surviving test and show it catches the fault, or say what a user would notice if it broke. |
| Combine | Cases repeat the same setup and protect the same outcome. | Keep distinct inputs and failure messages, with independent state for each case. |
| Move | A rule can fail independently of the UI or process that exercises it. | Prove the rule at the cheapest layer that observes it and retain the flow that proves the boundary works. |
| Keep and fix | The test uniquely protects a user action or its input, stored data, permissions, mission state, delivery, or an OS or device contract. | Reproduce the first failure, fix the product or the observation order, and repeat the affected check. |

For example, after rapid pane switches, type once and verify that only the last pane receives the text.
Use the focus trace to investigate an unexpected request before dismissing a count as incidental.
A save refused for lack of permission and a save after file deletion both leave a dirty tab, but only the latter can prove that saving does not recreate the deleted file.

For a replacement, make the surviving test fail on the original bug or a realistic planted fault and pass on the fix before removing the old check.
Compare the covered systems, devices and failure paths.
If the failing case could be a product defect, investigate it before dropping any assertion.
Keep the existing required checks while coverage is uncertain.

Moving a test to a cheaper layer and changing when it runs are separate decisions.
Keep the checks needed to catch regressions in a pull request on that pull request.
Consider broader combinations for nightly or release runs only when the remaining checks protect the affected paths and the destination actually runs those combinations.
A schedule change goes through [the lane plan](lanes.md#which-lanes-a-pull-request-runs) and its tests.
Compare time to the last required check separately from total runner time when claiming a speedup.

### Pick the cheapest layer that can observe the result

| Layer | Use it for | Where |
| --- | --- | --- |
| Unit | A decision that takes values and returns a result: policy, parsing, serialization, layout math, a rejected transition | Beside the owning module: `#[cfg(test)] mod tests` in Rust, `*.test.ts` or `*.test.tsx` in `web/` and `desktop/` |
| Core runtime and crate boundary | State the core owns, reached through a dispatched event and the snapshot it publishes; an engine fixture; the hided wire; an OS contract | `hide-core/src/runtime/tests/` and the other suites the core's modules include, `hided/tests/it/`, `hide-platform/tests/it/` |
| End to end | A flow that crosses a process boundary a user depends on: browser to hided to the core to its engine and a pane's holder to the PTY, or the desktop window and its native integration | `web/e2e/`, `desktop/e2e/` |

An e2e spec is for a flow that crosses a boundary, not for a rule a unit or core test can state.
The iOS app host (`mobile/`) has two kinds of test: node tests (`bash scripts/verify-web.sh mobile test`: the assembler against a pin, the pin generator, the Capacitor version and plugin-list check) that CI's checks lane runs, and Swift tests (the `HideShell` package's, and `AppTests` hosted in the app, which drives the real `ShellViewController`) that only `bash mobile/scripts/build-ios.sh` runs, on the Mac mini, and whose failure fails that command; they are not in CI, and wiring them there is the release workflow's work.
`session_sync::coordinator::coordinator_wait_tests` checks the coordinator's wait with an explicit clock: a connected pulled engine still waits for its 250 ms operation tick after the unused agent and reconnect deadlines expire, and a disconnected engine honors reconnect.
These deterministic scheduling checks do not measure daemon CPU; that claim needs an isolated daemon observation under [PERFORMANCE_TESTING.md](../PERFORMANCE_TESTING.md).
What a caller observes of the program that runs panes is the engine contract, `hide-core/src/engine/contract.rs`: one suite that every implementation of the engine boundary runs in a test of its own against an engine it started, as each agent's fixture runs through `hide-session/tests/it/adapters.rs`.
Today that is the core's own engine over pane holders the test's node starts from the built `hide-holder` (`HIDE_TEST_HOLDER_BIN`; the node's `hide`, which a start with a first input runs, is the built one, `HIDE_TEST_HIDE_BIN`; and on Windows `HIDE_HOLDER_CONPTY`, the folder `scripts/fetch-conpty.py --out` fills), ignored by default and run by the real-shell steps of `pr.yml` on Linux and Windows; a change behind the boundary keeps it passing.
Beside the contract, `an_own_engine_pane_names_itself_and_proves_its_recorded_shell` runs on the own engine alone: a pane started from a daemon whose environment names a Herdr pane says `HIDE_PANE_ID` and `TERM_PROGRAM=hide` and no `HERDR_*`, and its proof names the shell its record holds by the start the system gives it (PRD engine-bundle-3-core-owns B28).
`an_own_engine_claude_slept_with_its_hooked_conversation_wakes_resuming_it` (Unix) runs a stand-in `claude` the engine started, gives it the conversation its hook would report, sleeps it with the pane menu's own end and wakes it with the resume arguments a sleep record makes, and checks the stand-in ran `--resume <id>` and the woken agent holds that conversation (B18).
Locally: `. scripts/prepare-ignored-tests.sh`, which builds the holder and `hide` and names them and the shells it finds, then `bash scripts/verify-cargo.sh nextest -p hide-core --lib -E 'test(/^engine::contract::/)' --run-ignored only`.
The external crate-boundary lane in `hided/tests/it/remote_delivery.rs` runs candidate CLI binaries and the pane holder, a daemon and a device whose panes run on the core's own engine, and the system's own `sshd` on loopback.
It verifies real helper attestation and mailbox intake over the device's node link, the two-second disconnected hook boundary, and reconnect without duplicate delivery.
The fixture starts each machine's stand-in agent as the start panel resumes a session (`agent_start_in_checkout`), types into its pane with the screen's `key` event, and registers it under its name from inside the pane; the stand-in marks itself ready under its account's home by the pane its machine names (`HIDE_PANE_ID`), and a spawned agent's session is reported by running Hide's SessionStart hook in its pane.
Every socket the fixture makes sits under one short root, `/tmp/rd-<random>`, never under the run directory: the run directory is inside the checkout, and a Unix socket path holds about a hundred bytes (104 on macOS, 108 on Linux).
The root holds both state folders and the device's whole account, because a device node keeps its holders in the account's `.hide/device-node` (`hide_kit::layout::device_node_state`) and reads no state-folder variable for them; the account is also spelled by its real path, since the device reports a checkout that way and `/tmp` is a link on macOS.
The run was once rooted under `agents/runs/`, and from a checkout whose path was long its device holders could not bind (a 125-byte socket path), while `end_holders` looked in a state folder that held none of the device's records and left every device holder and its shell running.
The fixture ends every holder both nodes record, then fails `stop` if any process on the machine still names the root or is a child of one that does (`none_left`, which reads `ps` and ends nothing: the machine runs other people's holders, and only a record this fixture holds says a holder is its own).
It copies the state folders' `Logs` and the device holders' logs into the run directory before it ends.
A device is reached with the system `ssh`, so every test of the device link starts `hided/tests/it/support/sshd.rs`: the system's `sshd` run as the runner's own account, with no root, on a loopback port, with the fixture's host and client keys, `SetEnv` giving each session the fixture's private HOME, and a client config naming its own `known_hosts` and key, so neither side reads or writes the account's `~/.ssh`.
The remote delivery fixture reaches that server through a relay of its own (`hided/tests/it/support/relay.rs`), which can cut the connections it carries as a network that went away does: nothing crosses either way and no close reaches the server, the half-open state that stopping or killing the client's `ssh` cannot make on one machine, since its socket's close crosses the loopback at once; `a_device_link_cut_without_a_close_gives_its_panes_to_the_next_link` cuts the device's link that way and checks the next link restores its panes inside the restore wait and takes a spawn (with-hide/hide#2882).
The same lane runs `hided/tests/it/node_contract.rs` (the node link's contract through that `ssh`, and a working link's attempt ending only once its `ssh` is reaped), whose device links start their holders from the built one and whose pane proofs are asked by a relay running in a holder pane of the device, so the node proves each request by the pane's holder record; `hided/tests/it/device_own_engine.rs` (a device pane keeps its process when its node ends with its link); and `hided/tests/it/system_ssh.rs` (the sign-in journeys: a ProxyJump alias, a server trusted on the row and known after, a passphrase asked once per connection, a key path past ssh's 100 bytes reaching the row whole, a cancelled question that ends the attempt before the server logs a failed sign-in, a cancel that ends an upload blocked on its `ssh` and reaps every process of it), whose default-key and password journeys need what only a disposable runner may have, a key in the runner account's own `~/.ssh` and a second account with a password on a root `sshd`, which `scripts/prepare-ssh-accounts.sh` makes and names in `HIDE_E2E_SSH_DEFAULT_KEY` and `HIDE_E2E_SSH_PASSWORD`; never point them at a workstation's account.
The script proves that account itself, before the lane spends its build on it: it joins the account to macOS's Remote Login list (`com.apple.access_ssh`), which that sshd's PAM stack asks on every connection and which refuses an account that is not on it before ssh is ever asked for a password, and it reads the macOS directory record for the password hash, so an account without one fails there instead of at the sign-in.
That list was the cause of the lane's macOS password journey failing every nightly from 2026-10-31 to 2026-11-14: the account was made and held its password, and the `No clear text password` line `sysadminctl` prints on a run that did take it was read as the cause; it is not.
The sshd it starts writes its own log at `LogLevel VERBOSE`, named in `HIDE_E2E_SSH_PASSWORD_SSHD_LOG`, and the lane's step prints the tail only when its tests failed, saying so when the log was never written; a passing run reads none of it.
That script owns the preparation because the workflow step that used to hold it ran the same commands inline with no output, so when it hit its own 3-minute limit the log named none of them ([Flaky tests](flaky.md#flaky-tests) covers why a lane's own preparation must not fail a run for a reason no test names); it prints each command's name before it starts, stops and names one that overruns, and keeps the whole run inside a budget shorter than the step's limit, so the limit is a backstop and the last line of a failed preparation says which command it stopped in.
The lane also runs the ignored tests of `hided/tests/it/pairing.rs`: a machine reached over that `ssh` pairs with the Hide it already runs, through `hide device add <alias>`, and nothing is installed there; and two Hides whose endpoints have no IP path and an unreachable relay (`HIDE_PEER_RELAY` at a port nothing answers, with `HIDE_PEER_RELAY_ONLY`) connect over the alias the guest paired through, the far account's `hide device carry --ssh` carrying the connection, and both list the path as `ssh` (`two_hides_with_no_other_way_connect_over_ssh`); ending only the carrier's `ssh` on the guest, the two are back on SSH after the route's wait with nobody pressing anything (`a_cut_ssh_carrier_is_dialed_again`); an attempt given up by a removal while the far command holds it ends its own `ssh` on the guest and its far command on the target, each followed by pid and start time since the removal goes on dialing the target to tell it, and once a second removal forgets the target no `ssh` and no far command is left (`a_cancelled_ssh_attempt_leaves_no_process_on_either_machine`); and an alias that now leads to another Hide turns the route off, that Hide admits nothing, and no process stays (`an_ssh_alias_that_leads_to_another_hide_carries_nothing`); and a guest upgraded on the peer records v1.2.12 saved for a host it started over an SSH login (`started`, no `ssh` field) reaches that host through the login, with no record migrated (`released_ssh_host`).
It runs `hided/tests/it/pairing/guest_work.rs` too, which needs no `ssh`: two daemons of a shipped copy of the build pair by a link, the guest opens a folder of its host, and the pane that runs there in the guest's node is drawn and typed into by a screen of each machine and by `hide pane send` from a pane of the host, kept while each daemon and the node start anew, and ended with the pairing.
Its fixture places the guest's build in the guest's install root itself, because a development build's programs are larger than a build a host takes over the connection; it ends each pane's holder by its record however the test ends, and a failed run prints both daemons' logs.
It runs `hided/tests/it/pairing/moved_core.rs` as well, the journey of a core moved before 1.2.0: the machine that kept the core runs it from an older build, the machine it was moved off is a daemon in the node role that reaches it through the fixture's `sshd` with a key that asks for its passphrase, and the test is the operator at that machine's window (a Retry on each wait that is theirs, the passphrase each time `ssh` asks).
It goes on past the split: the core types into the same shell it opened on that machine, by the address it had, and its agent there (the delivery fixture's stand-in, `remote_delivery::place_stand_in`), the letter that agent sent and the core's mission are the ones they were.
The new connection is made to fail by telling the node's endpoint an address no machine has (`HIDE_PEER_DIRECT` at 192.0.2.1), which is how it stays a node with the SSH login working; the journey writes the records a move left itself, since no build since 1.2.0 makes them.
`hided/tests/it/remote_delivery/interrupted_restore.rs` needs no device: it seeds a saved session of twelve agents, kills the daemon among the starts and among the resumes of one restore after another, ends every shell under its agent while no daemon runs, and requires each conversation to run once, in one pane, at the end of either half.
Its explicit ignore marks the external prerequisites; the `remote mailbox` job in `pr.yml` (a Linux runner, planned for a change to a crate it builds and tests) builds those binaries and runs this lane with `--run-ignored only`.
The same step runs `hided/tests/it/stress_gate_canary.rs`, which passes unless a hand run names an iteration for it to fail, because that step is where the lane's repeated run is gated ([The repeat lane](flaky.md#the-repeat-lane)).
When the device's helper does not become ready, the fixture reports its last host state, and the remote mailbox workflow keeps the run directory without its staged binaries and keys, and summarizes the connection's last stages from its `logs-local/core.jsonl`.
A pull request runs it on Linux only: SSH, the helper's attestation and the mailbox are the same code on every system, and what differs by system beneath them is the `os-contract` lane's and `windows check`'s to prove; `windows check` runs `system_ssh`'s one Windows test, Windows' own OpenSSH reading a question through Hide's askpass, the `windows wsl` lane signs a Windows core in to real servers over that OpenSSH ([WSL device lane](runners-and-shards.md#wsl-device-lane)), and the two `handle::tests` in `hide-core` that need only the system's `ssh` and a loopback listener that never sends the SSH greeting: a core's stop and a device's removal each end that dial (with-hide/hide-private#75).
The fixture's macOS branches (codesign of the staged binaries, BSD `ps` and `strip`, the system's `sshd`) and the usual remote device being a Mac are why the nightly runs the lane on macOS too (`remote mailbox (macOS)`).
The fixture owns every process tree and SSH channel job, bounds retained jobs and reads, and keeps account configuration and run evidence in a private ignored run directory, which it removes once the journey passed and every process confirmed its exit and keeps after a failure for the lane to upload.
A fixture is started only through `Fixture::journey`, which takes the journey as a closure and ends the run by how it went (`finish` in `hided/tests/it/support/run.rs`, held by its own unit tests), so a test never removes or keeps the directory itself; a new fixture that keeps a run directory under `agents/runs/` implements `Run` and starts the same way.
Each spec starts its own hided, pane holders and browser, so a rule restated end to end costs runner minutes on every pull request and fails for reasons that have nothing to do with the rule.
Keep one representative journey per user-visible flow; when a long spec carries an independent contract, split that contract into a small spec that still runs against the real hided and its holders rather than adding steps to the journey.

## Wait for state, not time

- Never wait a fixed time: no `page.waitForTimeout`, `sleep`, or `setTimeout` used as a delay in a new test.
  The e2e lint refuses `waitForTimeout`; the sleeps a spec may use are the named helpers in `web/e2e/wait.ts` (see [Writing a Playwright e2e test](playwright-e2e.md#writing-a-playwright-e2e-test)).
  It does not see a hand-written `new Promise((resolve) => setTimeout(resolve, ms))`, which is the same mistake and is not allowed.
  Clippy refuses `std::thread::sleep` in Rust (see [Writing a Rust test](rust-tests.md#writing-a-rust-test)).
  Wait for the state the next step needs: a diagnostic `kind` with its subject ID, a snapshot field, an engine answer, the bytes in a pane's input log.
- No new timed wait enters a test unannounced: `scripts/check-timed-waits.py` (the `policy` lane, `python3 scripts/check-timed-waits.py` locally) counts a `timeout:` override in `web/e2e` and `desktop/e2e`, and a `thread::sleep` or `tokio::time::sleep` in Rust test code, per file against `scripts/timed-waits-baseline.json`.
  A file with more of them than its baseline fails, and a file the baseline does not list may have none.
  The baseline holds counts and never line numbers, so moving a line, or a change that removes waits, cannot fail it; after removing waits, `python3 scripts/check-timed-waits.py --lower` brings the numbers down, and nothing raises them: CI runs the check with `--base HEAD^1` and fails a baseline number higher than the base commit's for that file (0 for a file it does not list, the old file's number for one `git` shows renamed, whose key you move by hand).
  A sleep imported by name (`use tokio::time::sleep;` then `sleep(d)`, also as an alias or through a glob) is counted at its calls within the import's brace scope.
  Blocks inherit their enclosing scope, modules inherit through `use super::*`, and a local function with the same name shadows an inherited timer; an import in another scope never turns an unrelated function's calls into waits.
  A wait that waits for a named state ends its line with `// wait-ok: <the state it waits for>` (a long first start on a cold runner, the next poll of a pid file); the reason is read in review, and an annotated wait is not counted.
  The check does not see a wait spelled another way (a hand-written `setTimeout` promise, `Atomics.wait`), which is the same mistake and is not allowed either.
- Wait for the readiness the next step actually depends on.
  A healthy HTTP answer is not a subscribed socket, a delivered first snapshot, or a terminal that accepts input.
  The native `session-workflow.spec.ts` waits for the parent's raised ask carrying the child's label after the blocked-child grace introduced by #2443.
  Its snapshot guard allows that 60-second policy interval plus the existing 30-second label budget, and its test guard adds the same interval to the existing 90-second native workflow budget; neither is a fixed delay or a grace-boundary assertion.
- A row the snapshot shows is not a state the core has acted on.
  A pane is drawn before the engine confirms its split or close, so `splitPane` and `closePane` return once the tab's geometry line is empty (`tabGeometrySettled`), or an operation sent next starts beside it and is never answered (with-hide/hide-private#537).
  An agent's row names its session before a session pass has laid the delivery observation that lets the pane call `hide agent spawn`, so the family fixture polls the read-only `hide agent show here`, which resolves its caller the same way, before the parent spawns its child (#130).
- A file that exists is not a file that is written: a write creates it first and fills it after.
  A script that tells a test something through a file writes it under another name and renames it, so the name the test waits for never holds half an answer (`waiting` in `web/e2e/bounded-child.unit.ts`).
  A pid file read between the two gave pid 0, which `kill` answers for the caller's own process group, so the test waited out its limit for a process that had already ended (#4461).
- To prove that something stayed unchanged, wait for the action that could change it to finish.
  For example, a file can still hold its original text while a save is in flight.
  Wait for the refusal before checking both the text on disk and the unsaved edit in the tab.
- A poll only observes (`hide-e2e/no-action-in-poll` in the e2e lint).
  A click, focus, creation or resend is one explicit action outside the poll; an action repeated inside `toPass` or `expect.poll` turns one intent into several and can satisfy the assertion with the wrong one.
- Prefer subject IDs, request identity and generation or revision numbers over wall-clock comparisons and the last diagnostic string.
- A value the page computes from its own clock (a countdown, an age, a duration) is read with that clock held: `page.clock.setFixedTime` in a web e2e, `vi.useFakeTimers({ toFake: ["Date"] })` with `vi.setSystemTime` in a unit test.
  The test and the page each read a real clock, and a minute or an hour turning between the two reads draws a different answer: `weekly-usage.spec.ts` drew `5d 3h` for `5d 4h` (with-hide/hide-private#315), `MissionMap.test.tsx` drew `held 26m` for `held 25m` (#354), and the phone's `sleep.test.tsx`, which loads the whole app between taking its time and drawing it, drew `Thinking·5s` for `Thinking·4s` on a Windows runner.
- A web e2e that crosses the core's slow passes (agent sleep's decision, the memory read, the wait clock, the time between two memory waits) starts its daemon with `shortMinute` from `web/e2e/hided-fixture.ts`, so the core keeps a one-second minute (`hide_core::minute`, [ADR 0020](../adr/0020-agent-sleep.md#sleep-under-memory-pressure)): it waits for the same passes and asserts the same order.
  Three specs that waited on the real minute took 204, 150 and 84 seconds each (2026-12-22); the runtime tests hold the real 60 seconds on a clock they set.
- A desktop or web e2e seeds a record the daemon judges by its age relative to the real clock, never at a fixed date: the daemon reads its own clock, which the e2e cannot hold, while a unit test hands the store its `now` (`age_cards` in `hide-memory/src/store/upkeep.rs`).
  `memory-reconcile-fixture.ts` seeded its Memory cards on 2026-10-13, and on 2026-12-12, 60 days later, the daemon archived the lesson and preference cards the Memory tab test reads (main's push run 48911490433).
- A test's time limit does not pay for loading the runtime it runs on.
  Every web unit test file has a thread of its own in one Node process (`pool` in `web/vite.config.ts`): with a process each, the first ones on a Windows runner read the Node binary from the slow system disk while their first test's limit ran (with-hide/hide-private#354).
  On the Windows lane the unit suites' temporary folder is the runner's own (`RUNNER_TEMP`, `web` in `windows-check.yml`), on the disk of the checkout: the system disk, where Windows keeps it otherwise, can stand full of work for ten seconds, and a test that writes there runs out of its 5 s (with-hide/hide#3909).
  The iOS tests start WebKit's processes once (`WebKitStart` in `mobile/ios/App/HideShell/Tests/HideShellTests/`) before the first web view test's limit runs: in the new simulator each build creates, that start took 11 to 13 s of the test's 20 s, and 22 s once while the build machine ran other work.
  A phone test file imports the whole phone app once, in a hook of its own (`importAppFirst` in `web/src/mobile/testPage.ts`), whose budget guards against a hang and does not bound the import's speed: under vitest's 10 s default for a hook it ran past it on a Windows runner.
  A test of it does not import the app again: `vi.resetModules()` before each cost 0.3 to 1 s a test, and two to four on a Windows runner beside other files, where tests ran past 5 s (with-hide/hide#4070).
  `freshPage` starts the page over instead, through what the app itself does to leave a computer (`leaveHost` in `connection.ts`), and pairs each test with a computer of its own, so state one test leaves behind is a state a switch of computers leaves behind too: the pictures of the computer switched to were never read while one of the last was still being read, which this way found.
  Only a test of what one load leaves for the next, as `keptList.test.tsx`, resets the modules.
  `src/fileIcons.ts` names 1252 pictures, a module each, which every test file that draws a file would read one by one from vitest's main process; `web/vite.config.ts` gives a unit run the same names and addresses as one module.
- A test that runs out of time ends alone.
  vitest stops waiting for it but not its body, and an `act()` it was in stays open under every later one, so React drew nothing again in that file: one slow test of `DeskScreen.test.tsx` failed 147 more on Windows (with-hide/hide#4137).
  `web/e2e/unit-runner.ts` keeps each test's `act()` calls with it, closes the open ones once vitest has its result, and never takes the body's next step; `web/e2e/unit-runner.unit.ts` holds it.
- A barrier on what the page sent is not a barrier on what the daemon accepted.
  After a burst of clicks, `terminal_mouse` release frames counted at the page say the page sent them; hided may still hold a dozen on its socket, and the last `pane.focus` diagnostic the page has seen can be an earlier request's confirmation.
  Count replies only when each request produces exactly one matching reply and nothing else can produce one.
  In `pane-focus-ordering.spec.ts`, the core can also request focus to correct a late result, so the total of `pane.focus.requested` records cannot prove that the last click was processed.
  The test reads the core's ordered log, excludes requests caused by `pane.focus.corrected` and waits for focus confirmation before typing.
  The result that matters is which pane receives the text.
  Playwright's `framereceived` fires before the page's handler runs, so before reading what the page shows, poll `window.__hideProbe.arrivals()` up to the frames Playwright has seen.
- A test's own waiting must not compete with a deadline the product enforces.
  A hook fixture that tests a decision with a finite payload prepares that payload and EOF before starting the hook; `agy_hooks` preloads at most `PIPE_BUF` bytes into an empty pipe and preserves stderr and guard diagnostics on a refusal mismatch, while a separate open-input case tests the actual payload cutoff.
  While the test holds a request the product will time out, run nothing slow between holding and releasing it, and give every observation poll in that window explicit `intervals`.
  Playwright's default poll backoff grows to a second between attempts, which is time taken from the product's deadline.
  A process start is slow in that sense: `a_slow_ask_for_one_home_does_not_hold_another_home_behind_it` in `hide-platform/tests/it/programs.rs` started the second home's login shell while it held the first home's ten-second ask, and at load 32 the first ask reached its deadline (issue 859); it now reads the second home's answer before the hold, so the held window starts no process, and counts the shell's starts to show it.
  A test does not read through a product budget it is not about: `a_linked_node_s_closed_session_is_analyzed_through_its_link_and_waits_while_it_is_down` in `hide-core/src/runtime/memory_analysis.rs` asked Memory's hook, whose answer the hook cuts at one second, and under load got none in more than a third of its runs; it asserts the scope the hook would read, and the hook's answer is `memory_hook`'s tests' to hold.
  A store's own budget is the same: `MemoryStore::retrieve` reads with no deadline, the hook's 100 ms lives only in `hide_memory::hook::context_for`, and a test of which cards an ask gets holds the hook's clock still (`answer_until` in `hide-core/src/memory_hook.rs`); with the 100 ms inside every read, memory tests in `hide-memory` and `hide-core` read no cards under load (with-hide/hide-private#332, #338).
  The usage store's 250 ms step budget is measured on the clock it was opened with, and its tests open it on one that does not move (`open` in `hide-core/src/usage_ledger/store/tests.rs`): a prune of 40,000 rows ran past it at load 50 (#331).
  A budget in another process cannot be held this way: `every_supported_observation_reaches_admission` in `hide-agent-hooks/tests/it/adapter_contract.rs` runs the helper against its 1.2 s send budget, and when it answers not observed the failure names the time taken and the cause the helper recorded (#334, open).

An earlier rapid-click test held a focus request while sending forty clicks.
On a loaded macOS runner, detaching a CDP session and waiting through the default poll backoff consumed about three seconds of a five-second deadline.
Timing each stage also showed long pauses from reading back WebGL frames in headless Chromium.
Today web e2e runs use xterm's DOM renderer by default.
See [Writing a Playwright e2e test](playwright-e2e.md#writing-a-playwright-e2e-test) step 6 for the WebGL opt-in.
Terminal pixels in a web e2e screenshot come from the DOM renderer, so a claim about how the terminal looks comes from the desktop app.

## The test decides the order

When the behavior depends on the order of two events, the test fixes that order; it does not hope the scheduler produces it.

- Hold one side at a real boundary and release it after the competing event has been observed.
- The page's own side of an order rule holds the daemon's frames instead: `holdSnapshots` in `web/e2e/stale-snapshot-focus.spec.ts` routes the WebSocket (`page.routeWebSocket`), buffers what the daemon sends, and hands the page the frames the test chooses, so which snapshot the page has seen when the operator's last click is already sent is the test's decision.
  A frame that changes nothing on the screen gives no sign it arrived, so `read` waits until the page's probe (`arrivals`, with `?probe=1`) has counted every frame handed over before the test reads the result.
  Fence the page's effects with two animation frames before asserting that something did not move; a check that passes on the first poll proves nothing about an effect that has not run yet.
- A rule the core decides is gated one layer lower, in `hide-core/src/runtime/tests/control_order.rs`: `FakeEngine` records every call the core made of its engine, and the test hands the runtime each answer itself (`complete_lane_tab`, `complete_lane_pane_focus`), so late, replaced, refused and lost answers arrive in the order the test chooses.
  Put an order rule there; an e2e spec keeps one representative journey that shows the pieces are connected.
  Where many events interleave and no one order is the rule, drive the state in seeded random orders and assert what holds in every one, as `runs_that_share_a_thread_keep_apart_in_any_order` in `hide-core/src/runtime/desk/automation_runs.rs` does: fixed seeds and steps, so a run costs the same everywhere and a failure names the seed that repeats it, and what is expected kept by the test from what it did, never read back from the record under test.
  An order it finds gets a named test of its own.
  The subtree-close journey checks the existing `pane.close.requested` and `recent_closed.topology_confirmed` diagnostic lines in file order, correlated by exact pane id and the close key in `pane_op.timing`.
  Both are emitted under the same Runtime lock to one FIFO writer; completed timing lines can wait for a snapshot and cannot stand in for that order, nor can sums of rounded wall-clock and elapsed times.
  A missing or duplicated witness fails the check; the journey also requires every closed pane to leave the published layouts.
- A test that hands the delivery store its passes itself starts the store alone (`Worker::store`), not with the doorbell and watch producers (`Worker::spawn`), which pass on their own clocks.
  The store still passes on its own while a registration move or end is asked for, so the test looks at what an event left under that event's own lock, and stops the store before it compares the ledger's store with the published ledger.
  `SleepingChild` in `hide-core/src/runtime/tests/agent_sleep.rs` ran the producers, and in more than fifty recorded Linux CI runs a pass of theirs moved the woken pane's registration between the wake and the test's look; an order such a pass can make is a test of its own there (`a_pass_begun_before_the_wake_keeps_the_record_and_the_next_one_moves_the_registration`).
- An event whose worker answers at once is looked at under the event's own lock: dispatch it and read what it left (`loading`, `checking`) before releasing, or the answer may already have replaced it (`runtime/tests/ssh_hosts.rs`, `runtime/tests/inbound.rs`).
- A stand-in for the other side answers only what the test asks of it.
  The held node link in `hide-core/src/runtime/tests/inbound.rs` reaches a node that waits until the link ends, because a socket that never existed was refused at once and the node's session sync then marked the node disconnected after the test had connected it.
  A change of the current engine (`ConnectTransition` in `runtime/tests/links.rs`) is taken only by the worker's own thread, because the control lane calls the same engine beside it.
- A read is a barrier only when nothing else can have published it.
  The suggestions worker's tests wait for a pen's own reply (`handled`), not for the next read, because a read an earlier command published could still be waiting, and the clock moved before the wake was taken.
- Before releasing, assert the barrier the race needs, such as the number of accepted requests, so a stale snapshot or an earlier diagnostic cannot satisfy it.
- After releasing, assert the outcome and the boundary's own record (`gate.requests`, `gate.maximum()`), which show the order the product actually saw.
- A race the test cannot order proves nothing either way; find the boundary to gate before writing the assertion.

## Reviewing a pull request that adds or changes a test

- [ ] For a removal, consolidation or move, the `Tests` block explains [what remains protected](#choosing-what-to-keep), why the requirement ended or why the fault does a user little harm.
  Apply the repeat and fixture checks below to the tests added or changed, including replacements.
- [ ] The test asserts a result a caller observes, and the pull request names a plausible bug it would catch.
- [ ] The expected answer comes from a requirement or contract outside the implementation; a changed expectation names that source.
- [ ] It sits at the cheapest layer that can observe the result; an e2e spec covers a flow that crosses a boundary.
- [ ] An e2e spec names the user flow it protects and why a unit or core test cannot observe it; without both, the spec belongs at a lower layer.
- [ ] The folded `Tests` block links to the repeat job and names the changed tests, how many times each actually ran and the result.
  Verify that every requested run passed for each name, including on the affected system for a platform-specific flake.
  A listed, skipped or filtered test supplies no passing run.
  For a test outside automatic selection, link a [targeted repeat](flaky.md#the-repeat-lane) or give the local repeat result and explain why no job can run it.
- [ ] No fixed waits; every wait names the state it waits for, and polls only observe.
- [ ] No new `sleep`, fixed delay or `timeout:` override appears without the state it waits for, and the `Tests` block's `Waits` line lists each one ([Wait for state, not time](#wait-for-state-not-time)).
- [ ] Nothing slow runs while the test holds a request the product will time out, and polls in that window set `intervals`.
- [ ] An order the result depends on is fixed by a gate at a real boundary, with the barrier asserted before release.
- [ ] The fixture copies the whole isolation environment, owns every process it starts on every exit path, and reports cleanup failures without replacing the original error.
- [ ] A system difference lives beside the fixture that owns the resource, not in the spec.
- [ ] No timeout, retry, count or skip was changed to make the test pass, and no test was tagged out of a required lane.
