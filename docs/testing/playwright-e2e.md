# Playwright e2e tests

- Code: `web/e2e/`, `web/playwright.config.ts`, `web/e2e/daemon-actions.ts`, `web/e2e/hided-control.mjs`, `desktop/e2e/`, `desktop/playwright.config.ts`
- Index: [TESTING.md](../TESTING.md)

## Writing a Playwright e2e test

The rules above say what a test may assume; this section is the order of work for a new `web/e2e` or `desktop/e2e` spec, with the file to copy at each step.
Nothing here is new policy.
A piece that another open change is still building is marked as pending with the change that owns it, and the guide is aligned when that change merges.

1. **Start from the fixture, one stack per test.**
   `web/e2e/engine-fixture.ts` starts the engine a spec's panes run on and `web/e2e/hided-fixture.ts` a private `hided` over it; `desktop/e2e/fixture.ts` gives the window its own `HOME` and `hided` state.
   The desktop fixture's `startStack` starts that home's daemon through its bundled `hide connect`, then creates its panes over the daemon's connection; `prepare` makes any files or environment the daemon must read before it starts.
   The packaged-window, install-kit and update checks in `package.yml` run through `scripts/package-e2e.sh`, which retains each suite's report, screenshots and traces under `agents/runs/package-e2e/<suite>`, on a packaged copy whose debugger `desktop/scripts/open-inspector.mjs` opened; each update pass reinstalls the previous version before starting.
   Why: a test that shares a server with another inherits its panes, focus and timers, and its failure cannot be read alone.
   Every web spec runs on the core's own engine, the one engine a daemon builds: `startEngine()` is a daemon over the `hide-holder` built beside `hided`.
   `startFixture()` is the default: one checkout, the folder `fixture` under the run's root, whose one tab holds two panes, each running the `claude` stand-in on a session whose transcript names it `Agent one` and `Agent two`; `agents: false` leaves two shells, and `family: true` makes the second agent the first one's delegated child, spawned beside it with `hide agent spawn --parent here` from inside the first agent's pane, so the core records the relationship as it records a real delegation.
   `startCaller()` is that parent alone, for a spec whose subject is a command an agent runs rather than the family.
   A spec or fixture starts an agent as the start panel does through `startAgentInCheckout` in `web/e2e/daemon-actions.ts`, which waits for the core's answer to that start, the receipt the start panel reads too (`web/src/startAnswer.ts`), until the agent has started, and fails with the core's answer on a refusal.
   The core holds one task slot and refuses another start (`task_operation.busy`) while an agent is still starting, and it publishes the agent's row before that, so a second start sent once the first row appears was refused on a loaded runner and nothing retried it (with-hide/hide-private#561).
   The two-shell setup waits for both terminals to be controlling before returning: a published split can precede its holder, and a spec that immediately restarts the daemon needs running shells to restore.
   `startEngine()` is the empty engine for a spec that builds its own projects, and `startLayoutStack` a stack for pane and layout specs.
   The fixture makes everything with the events the web shell sends, over its own connection to the daemon (`web/e2e/hided-control.mjs`, which the web shell measurement shares), and reads it back from the snapshot frames, never from an engine's CLI, so the fixture's checkout and panes exist only once the first `startHided` has returned.
   A spec does the same: `web/e2e/daemon-actions.ts` holds the operator's actions as events (Add project, New tab, Split, Close, a click on a pane or a tab, a command typed into a pane) and the snapshot reads, and `web/e2e/fixture-agents.ts` what the stand-in does (the screens an engine reads an agent's state from, a new session as Claude Code reports one through Hide's hook, a finished turn the operator has not seen, a child it spawns).
   The fixture sizes the panes it makes, and a spec that types into a pane of its own before the page shows it sizes it first (`viewPane`), so a pane runs at a known grid before any page shows it.
   `hide pane read` and `hide pane send` answer only inside a pane, so a spec reads a pane through the page's probe.
   The own engine's pane holders outlive their daemon by design, so a daemon restart leaves them for the next daemon to adopt, and the fixture's end ends each one by the pid its record in that daemon's state folder names, on Windows with the start time beside it, since another program can have taken a closed holder's pid (`endPaneHolders` in `web/e2e/pane-holders.mjs`, the rule the web shell measurement runs too) and fails while any process of that folder still runs: leaked holders once used up every PTY of a machine.
   The native writers in `session-readers.spec.ts` (Pi, omp and Grok) and the Pi flow in `session-thread.spec.ts` run on the core's own engine.
   The stand-in reports its session from inside its pane through the agent's Hide integration.
   These synthetic native-format records prove session reading and continuation, while `pi-omp-extension.spec.ts` exercises the integration itself.
   The web and desktop native-caller fixtures share `web/e2e/spawn-provider.ts`; the compiled stand-in writes its own bounded config through `--write-config`, also used by the Python journey, so none of those callers repeats its line format.
   A synthetic trigger sent as a `key` event is operator input and moves keyboard focus: `agent-pane.ts` and `runInPaneKeepingFocus` hold the command behind a file gate until `restoreFocusAfterInput` observes that input and restores the prior focus, before the command runs as the agent.
   The screen-state setters in `fixture-agents.ts` first read whether the requested state already holds, including a question supplied by a prepared transcript, and send no input when it does.
   Otherwise a wait can finish on the old state before the synthetic key's input report moves the keyboard, undoing the next tab selection (`close-subtree.spec.ts`, with-hide/hide-private#444).
  The native stand-ins write `terminal-ready-<pane>` only after configuring their terminal and drawing their first screen; `waitForAgentInput` waits for that mark before a command trigger or a session-report key.
  Before a start in an existing pane, `prepareAgentInput` removes the previous program's mark; `agentRunner` does this before Reopen, and `startAgentIn` before a typed start.
  The Reopen journey holds the resumed program's session reporter before terminal setup and proves the previous readiness cannot admit its hook command.
  A listed resume session is not input readiness: the own engine knows it from the launch arguments before the program starts, and a session reporter can finish before the stand-in sets its terminal mode.
  `agent-start-platform.spec.ts` uses the captured resting screens and native session reports while spawn waits for identity; its rule-less stand-in reports an interrupted turn through the real hook helper.
  The report's source comes from the generated journey contract; state-reporting integrations supply their session with the state report, and Pi and omp identify sessions by their file paths.
  The Codex start fixture seeds an existing install record before the bundled kit runs, then waits for that device's kit capability in the navigator snapshot; first-run choices belong to their own flow tests.
  A Windows own-engine fixture bundle carries the lane's pinned `holder-conpty` folder beside its linked programs, matching the packaged node's runtime lookup.
   Ordinary Windows shell panes run the product's integrated PowerShell; an agent-start tab uses the integrated launch recipe.
   The engine fixture names its ordinary shell, and shared command and prompt helpers use that syntax without changing the account's PowerShell profile.
   The disposable runner's registry PATH preparation above belongs to the CI job, not to a fixture running on a developer's account.
   The desktop SSH specs use `ssh-pane-fixture.ts`: a native pane is made through the connected device's node, and cleanup ends its private HOME's holder records.
   They retain their isolated-SSH environment skips; the native fixture is prepared, while connecting an SSH CI lane remains follow-up work.
   `agent-start-platform.spec.ts` starts all six native stand-ins through `hide agent spawn` and through a typed shell command and checks their visible state; its Windows npm cases run real `.ps1` and `.cmd` launchers over Node, distinguishing Pi and omp despite their shared `cli.js` filename.
   Each start path is its own test on its own `startCaller()` stack, the family fixture's parent alone, so a slow runner spends one path's starts against the per-test budget rather than both paths' and a second fixture agent's (with-hide/hide-private#516, #522: holder starts of 0.5 to 2.4 s on a loaded Windows runner used up 30 s across four starts).
   Each package, launcher and start path has its own start journey with both packages installed, keeping the shared-filename check within the ordinary per-test time budget.
   The real-holder engine contract refuses `agent_pane_busy` while an ordinary program runs above the shell.
   The Windows stand-in waits for its command runner instead of overlaying itself: Windows exec ends that parent, which would break the live ancestry the pane capability proves.
   A failed engine-fixture setup keeps its final snapshot and at most 32 terminal updates within 256 KiB, with a dropped-update count, in the run directory; these are diagnostics, never a successful start assertion.
   Every web and desktop e2e lane runs every test on the core's own engine, on Linux in every full plan and on Windows with the `@platform` tests.
   Tag a web test `@platform`, with a comment saying what differs, for a process, a path, a terminal, a chord or a file watch of the system's own, never for where the page puts things: the Linux lane holds that in the same Chromium.
   Locally: `bash scripts/verify-cargo.sh build -p hided -p hide-agent-hooks -p hide-holder`, `bash scripts/verify-web.sh web build`, then `bash scripts/verify-web.sh web e2e`.
   The config runs one worker (`web/playwright.config.ts`) so a timing assertion does not compete with a neighbour for cores; CI deals tests out across runners by their recorded durations (`scripts/e2e-shard.py`, [Balancing the e2e shards](runners-and-shards.md#balancing-the-e2e-shards)).
   What a desktop spec evaluates in the main process runs in a turn of the host's loop (`inLoopTurn` in `desktop/e2e/fixture.ts`), and `app.close()` defers its quit the same way: Playwright's debugger otherwise runs it as an interrupt inside whatever the host is executing, and a window closed or a timer cleared there left an uncaught `Object has been destroyed` or `timer._onTimeout is not a function` that no operator's app can have (with-hide/hide#3728, #3269).
   A desktop spec opens another computer's screen with `openComputer` (`device-lan-fixture.ts`), which waits for the shell, the tile, the connection and that screen's shell one by one.
   A desktop spec sizes its window with `fitWindow` in `desktop/e2e/fixture.ts`, inside the work area of a CI runner's 1024-point screen; `hide-e2e/window-size-through-fixture` refuses `setSize` and `setBounds` anywhere else, and a spec whose subject needs a larger window (`right-lane.spec.ts` asserts lane widths in whole CSS pixels of bodies wider than the screen) says why in a line allow and never orders that window out and in.
   Why: macOS can keep a window larger than the work area until the window is next ordered in, by the test's own `blur()` or `focus()`, and clamp it then, so the layout changes in the middle of the test; `area cycle native` lost both View areas that way in about one run in ten (issue 511).
   Every desktop app the fixture launches, and every web page that goes through `countSent` or `enterWorkspace`, fails its test when the shell's page asks for something its content policy refuses (`web/e2e/page-policy.ts`).
2. **Wait for a product signal, never for time.**
   The signals a spec waits on, in order of preference:
   - A DOM state the product exports as a data attribute: `data-pane-view` and `data-focused` for pane focus, `data-checkout-kind` for a checkout row, `data-tab`, `data-main-view` for the Overview's tab, `data-dependency-layout="layered"` for a dependency graph whose cards are placed (`placedBoxes` in `web/e2e/wire.ts`; the placed drawing mounts the cards anew).
     `expect(panes[0]).toHaveAttribute("data-focused", "true")` in `web/e2e/pane-focus-ordering.spec.ts` is the shape.
     A value the page shows is not the expectation for itself: a new tab is the one the engine created (`createdTabs` in `web/e2e/group-start-helper.ts`), which `waitForTerminal` waits for the page to select and draw, because the strip can still select the tab before it while the canvas already draws the new one.
   - A diagnostic `kind`, read from the snapshot frames the page receives (`observeDiagnostics` in the same file; `recordWire` in `web/e2e/s7.spec.ts`).
     Wait for `pane.focus` (the core's record of a confirmed pane focus), not for "a moment after the click".
   - What the fixture can read from the real systems: the bytes in a pane's input log, an engine answer, a file the core wrote.
   - What the daemon published or logged, through `web/e2e/daemon-actions.ts`: `withControl(daemon, (control) => control.until(read, what, ms))` waits for a snapshot field and returns it (`tabsOf`, `corePaneFocus` and `agentIn` are the reads), and `untilLogged(daemon, match, count, what)` waits for the core's own structured log (`loggedCount` counts it) to hold `count` records with the fields of `match`.
     The log is the signal for a decision whose outcome is that nothing happens: the daemon logs `push.skipped` with its `reason` for a notice it does not push, so `pushSkippedByMode` in `web/e2e/mobile.spec.ts` takes `loggedCount` before the action, waits for one more record, and then asserts the push list, instead of sleeping three seconds and hoping a push would have arrived by then.
     Take the baseline before the action and match new records to that action.
     If another source can emit the same record, [a count alone cannot establish order](strategy.md#wait-for-state-not-time).
   - That every event a fixture connection sent has been applied, before the next step sends on a connection of its own: `withControl` and `useControl` (`web/e2e/hided-control.mjs`) return only once the daemon has closed the connection, which hided does after applying every frame read before the close (`close` returns that wait, and `web/e2e/hided-control.unit.ts` holds it).
     Every connection that sends an event and then goes on to another step closes through `useControl`; only one that sends nothing, or one closed as its daemon stops, closes without the wait.
     The wait has the connection's bound, and a daemon that does not close within it fails the step, naming the connection and the latest events sent on it.
     A wait on the state an event asks for proves nothing when that state already holds: the projects-sidebar journey's last tab focus named the tab already shown, its wait passed at once, and that focus reached the core after the next step's focus on another connection and took the screen back without a record (with-hide/hide#2575).
   When there is nothing to wait for, `web/e2e/wait.ts` has the only sleeps a spec may use, one per reason:
   - `animationsFinished(page)` for the colour transitions before a capture; it waits for the page's finite animations, not for a time.
   - `quietFor(page, ms, why)` for a window in which something must not happen (nothing is sent, the row does not move); `why` states the claim.
   - `compositorPresents(page)` for a native capture, because the macOS compositor presents a frame after the page reports it; `animationsFinished` before it does not replace it.
   - `unchangedForFrames(page, read)` for "the burst has finished" before a baseline is taken: it waits until `read()` has not changed for thirty animation frames, counted in frames and bounded, not in time.
   - `measureFor(page, ms, why)` for an interval a measurement spans on purpose.
   Waiting for something to appear or settle with one of these is the mistake the lint exists for: wait for the data attribute, the size or the frame count instead.
   If the product has no signal for the readiness the next step needs, add one to the product (a data attribute, a diagnostic) in the same pull request.
   A signal added for a test is still a product contract: it is an attribute or a diagnostic, not a banner ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md)).
3. **Fix the order with a gate when two events race.**
   [The test decides the order](strategy.md#the-test-decides-the-order) owns the rule: the page's side is held at the daemon's frames (`holdSnapshots` in `web/e2e/stale-snapshot-focus.spec.ts`), and a rule the core decides between engine answers belongs in `hide-core/src/runtime/tests/control_order.rs`, where the test hands the runtime each answer itself.
4. **Control UI timers with `page.clock`, not with a wait.**
   A timer the page owns (a toast timeout, a debounce, a hover delay) is advanced with `page.clock.install()` and `page.clock.fastForward()`.
   Why: waiting out a 3-second timer costs 3 seconds on every run and still races a slow runner.
   `page.clock` also controls the shell's own timers (reconnect, debounces), so install it only in a test that is about a timer, and advance it by the amount the timer needs.
   See `terminal-webgl.spec.ts` for advancing timers with `pauseAt` and `runFor`.
   To hold just the displayed time while timers keep running, use `setFixedTime` as in `weekly-usage.spec.ts`.
   The timers of `hided` and the core are not the page's; those are injected in Rust (see [Writing a Rust test](rust-tests.md#writing-a-rust-test)).
5. **Keep the size of a test bounded.**
   One representative journey per user-visible flow, and one small spec per independent contract.
   A long journey that joins several contracts fails whole, so one shaky step hides every contract after it and turns the lane red for all of them; split a test so the part that shakes can be fixed alone.
   The reference splits are `agent-close-contract.spec.ts` (two UI contracts of a primary checkout's last tab and pane), the drag contracts in `agent-tab-groups.spec.ts`, the row menus in `sidebar-menus.spec.ts` and the view caps in `s7.spec.ts`: each spec starts from one shared `start...` helper, puts itself into the shape it needs as setup, and asserts one contract.
   Splitting costs a stack start per spec, so say in the pull request what the split bought.
   `web/scripts/check-e2e-test-size.mjs` (run by `lint` in `web` and `desktop`) fails a test over 120 lines or 40 `expect` calls, counted on the `test(...)` call itself.
   The tests that were already over are recorded in `e2e/test-size-baseline.json` as a ceiling that only shrinks: a recorded test that grows fails, and so does an entry whose test is gone or fits the limit, until the entry is removed.
   Moving assertions into a helper lowers the count, not the line span, so the line limit stays; a split that removes an entry is the intended way out.
6. **Leave the renderer off; turn WebGL on only in a spec that tests it.**
   Headless Chromium composites in software, so each frame of xterm's WebGL canvas is read back synchronously on the page's main thread, 250 to 500 ms at a time.
   `web/playwright.config.ts` launches every web e2e Chromium with `--disable-webgl`, so the shell uses xterm's DOM renderer, its existing fallback, and a spec needs no setting of its own; [Wait for state, not time](strategy.md#wait-for-state-not-time) has the measurement.
   A spec file that tests the WebGL renderer sets `test.use({ launchOptions })` at file top level, which replaces the config's `launchOptions` rather than adding to it, and says why: `sleep-wake-click.spec.ts` does, because the layer that once covered Wake agent is a WebGL canvas the DOM renderer never draws, and `terminal-webgl.spec.ts` gives its WebGL cases a separate fixture pool with `test.extend` beside a case that keeps the suite's flag.
   Assert terminal content through the probe, never through DOM text, because the DOM renderer puts terminal text in the page.
   The desktop suite is not covered: Electron has its own GPU path.
   Do not raise a timeout to cover the stall.
   Chromium test launches pass their arguments through `web/e2e/browser-launch.cjs::testBrowserArgs`, including these WebGL opt-ins; Electron's test preload uses the same module's `disabledTestFeatures` to extend the effective launch flags before app readiness.
   On Windows it disables `TcpPortRandomizationWin`, following upstream [Playwright #43605](https://github.com/microsoft/playwright/pull/43605): randomized port allocation can fail a loopback document, script or stylesheet request with `ERR_NO_BUFFER_SPACE` even while ports and memory remain available.
   It merges the installed browser's entire disabled-feature list and the caller's features into one switch, because Chromium keeps only the last switch; a change to that internal upstream module fails test startup explicitly.
   This applies only to test launches, never the product app's default launch; it changes no wait, timeout or retry.
7. **Restart through `daemon.restart()`, and leave the old page first.**
   `daemon.restart()` in `web/e2e/hided-fixture.ts` stops `hided` and starts it again on the same state folder and port, as a real restart does, and takes an optional callback to edit the state folder before the start; `web/e2e/sidebar-pr-start.spec.ts` restarts three times in one test.
   It uses `hide stop` on every system and preserves the own engine's holders for adoption; only final fixture cleanup sweeps their process trees.
   It returns only after its own WebSocket reads the core's connected engine and, when a saved checkout is selected, its restored Workspace view.
   `/health` alone proves only that the listener is back; this shared snapshot boundary keeps restart callers from acting on an unresolved saved selection.
   A navigation that only changes the hash does not remount the page: its connection follows the new token (`followToken` in `web/src/ws.ts`), but the page it keeps has the old page's state and may already have been refused with the old token, so a test that reopens the product goes through a fresh page.
   Go through `about:blank` before opening the new origin and token, as `openSettings` in `web/e2e/interface-language.spec.ts` does, and keep that step in one helper per spec.
   Why: the old page and the new token reconnect at the same time and either can win.
   `hide-e2e/reopen-after-restart-through-blank` fails a `goto` of `#token=` after `restart()` in the same function; a helper defined elsewhere and called after the restart is not seen, so keep the step in the helper.
   A test whose subject is a surviving page reconnecting to the restarted daemon (`web/e2e/s3.spec.ts`, the two draft recovery tests) must not reload it, and says so in a line allow.
   A restored editable draft needs an editable file: the View-tab draft test makes the parent folder unwritable to refuse atomic saves while keeping the file editable when the restarted node opens it.
   Making that file itself read-only would correctly prevent the draft from being restored into it.
8. **Put a system difference in one fixture helper.**
   See [Operating-system differences belong to one fixture helper](fixtures.md#operating-system-differences-belong-to-one-fixture-helper); native home variables, executable names, the tool path and the no-op opener live in `web/e2e/platform-fixture.ts`, not in a `process.platform` branch in a spec.
9. **A retry is a label, not a fix.**
   CI runs Playwright with `retries: 1` (`web/playwright.config.ts`, `desktop/playwright.config.ts`), so a test that fails and then passes is reported as `flaky` instead of failing the run; two failures still fail the lane.
   Follow [Flaky tests](flaky.md#flaky-tests) to investigate the first failure and record a decision by the deadline.
   Keep the wait intact.
   Local runs and the repeat lane use no retries.
