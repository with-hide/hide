# Flaky tests, the repeat lane and nightly failures

- Code: `scripts/ci-flaky-report.py`, `scripts/ci-repeat.py`, `web/scripts/e2e-test-lines.mjs`, `scripts/check-stress-report.py`, `.github/workflows/repeat-comparison.yml`, `scripts/agent-canary-record.py`, `.config/nextest.toml`, `web/playwright.config.ts`, `web/e2e/windows-sockets-reporter.ts`, `web/e2e/unit-failure-reporter.ts`
- Index: [TESTING.md](../TESTING.md)

## Flaky tests

A test is flaky when it both fails and passes on the same SHA.
A failure on a different SHA is not evidence of flakiness by itself, and the same title can carry two different failures.

An open flaky issue leaves the test in its required lane.
A failure that persists through the lane's retry still fails that check.
CI retries a failed test once, for classification and for the report, and for nothing else.
The repeat lane, which retries nothing, leaves out a known flaky test that a pull request did not change itself, a Rust test it reached only through another file and a web test of a changed spec whose own lines it did not change, and repeats one it did change ([The repeat lane](#the-repeat-lane)).

Every issue CI files lives in with-hide/hide beside the user bug reports, so a contributor can open each one a test or a comment names: the flaky `quarantine` issues, the `nightly-failure` issues, and the `agent-canary` record and its failures.
The labels tell them apart from user reports, and an issue a person files about the code itself takes the Development issue form and its `development` label.
`ISSUE_REPOSITORY` in `scripts/ci-flaky-report.py` and `scripts/agent-canary-record.py` names that repository.
Each job that files these issues mints a token from the development issues GitHub App (its Client ID in `vars.HIDE_ISSUES_APP_CLIENT_ID`, and `secrets.HIDE_ISSUES_APP_KEY` in both the Actions and the Dependabot secret stores) with `actions/create-github-app-token`, and that token reads the run and writes the issue; the issues it files come from `with-hide-dev-issues[bot]`, which the contribution gate does not check.
A reusable workflow receives the key from each caller by name.
A lane whose run has no key, such as a fork's, files nothing and still passes.
A job that only reads them, such as the repeat lane's count of the open `quarantine` issues for its Rust and web tests, uses the run's own token with `issues: read` (`pr.yml`'s `repeat` job and the nightly's call of `pr.yml` grant it), which needs no key and works in a fork's pull request too.

- Playwright runs with `retries: 1` when `CI` is set (`web/playwright.config.ts`, `desktop/playwright.config.ts`), and the Rust workspace runs under `cargo nextest` with the `ci` profile's `retries = 1` (`.config/nextest.toml`, `scripts/verify-cargo.sh nextest`).
  Neither retries locally: a flaky test fails where it is written.
  Vitest retries nothing in CI either, so a unit test that fails once fails its lane.
- A test that fails and passes its retry is flaky: the lane passes, the log marks it, and `scripts/ci-flaky-report.py` reads the tool's own report (Playwright's JSON, nextest's JUnit) and files it as an issue labelled `quarantine`, or comments on the open issue that already tracks it.
  An issue CI filed names its test whole in its `- Test:` line and tracks only that file and exact name, so a renamed test or a sibling that starts the same way opens an issue of its own; only a hand-written issue about a web test, which quotes a title cut short, matches by the file and the first 20 characters of the name, and one about a Rust test matches where it names the test whole, its binary and its path, so `a_burst` is not the test an issue quoting `a_burst_more` is about.
  Issue and comment lookup read every page, using the nightly report's existing bound of ten pages of 100 entries; an incomplete listing or a GitHub error stops filing and leaves the warning and unfiled-test summary below, rather than creating an issue or comment from a partial search.
  The issue names the first run, the change and the system, and carries a deadline seven days out.
  The report step also sets its `flaky` output, and a lane that keeps its e2e logs for a failure keeps them for a flaky run too, because the first attempt's daemon, holder and input logs are the evidence its issue needs.
  The reusable web and desktop lanes suffix their log and screenshot artifact names with the workflow attempt, so a rerun preserves the first failure instead of replacing it or colliding with its upload.
  On Windows CI the web suite also logs, for each failed attempt and at that moment, what holds TCP connections (count by state and by process name, the dynamic port range, and the kernel's nonpaged pool beside the available memory, `[windows sockets]` lines from `web/e2e/windows-sockets-reporter.ts`), because a Chromium `ERR_NO_BUFFER_SPACE` on a loopback connect left nothing saying who held the sockets, and then, with sixty-odd connections against a range of thousands, nothing saying whether the kernel's buffer memory ran short (with-hide/hide-private#296, #323); a passing attempt runs nothing.
  Before querying sockets, the same reporter prints `[windows processes]` lines with the existing `windowsBusiestProcesses` helper: cumulative CPU seconds and resident memory for the eight processes with the most CPU time, plus available memory.
  This captures runner-wide slowdowns without increasing a test deadline; cumulative CPU is context, not proof of which process was busy during the failure.
  An excerpt in an issue, a comment or an annotation says what the test was doing, not only how it ended (`clean`, `playwright_error`, `last_steps` and `junit_error` in `scripts/ci-flaky-report.py`): it carries every error Playwright recorded for the attempt, since the first of a timed-out test's says only that time ran out and the second names the action it waited in; for a timed-out test the last six steps of its own its trace kept, each with its time, its line and whether it finished; and for a nextest or Vitest case that names no message ("test timeout", an exit code, a test that ran out of its 5 s) the attempt's own output from the JUnit report.
  Home folders and GitHub tokens are removed from it first, and past 2,000 characters it keeps the first 600 and the end, where an output says what came last.
  In CI, Playwright keeps the trace of a failed attempt as `trace.zip` in that attempt's `test-results` folder, which the e2e log artifact carries (`trace` in both `playwright.config.ts`; open it with `npx playwright show-trace`), and drops a passing attempt's.
  It records the steps and the console in some tens of kilobytes, and neither a film of the page nor its DOM at each step (`screenshots` and `snapshots` are off), because every passing test would pay for those.
  With the DOM on, CI's Linux web suite took 5,459 s of tests against main's median of 5,014 s (+8.9 %, run 51131138195), about 0.7 s more for each test whatever its length, while three runs without it in the same hours stood at -3.3 to +0.7 %; the film added about 6 % more on a Mac.
  On that Mac a short page test took 0.64 s with no trace, 0.63 s with the steps alone and 0.87 s with the DOM.
  A trace carries the fixture daemon's token in the page's address; that daemon listened on the runner's loopback and ended with its test, and the step that runs the suite is given no secret, so nothing in it opens anything.
  A Rust test whose lane reports through JUnit runs with its output captured (`--success-output immediate --test-threads 1` where a step prints what passed, never `--no-capture`): nextest records "(stderr not captured)" otherwise, and #3284 was filed as "exit code 101" over a hundred times while its panic stood in the log.
  When a web unit test fails, `web/e2e/unit-failure-reporter.ts` prints `[unit failure]` lines from vitest's own process at that moment: the test's duration, the machine's processor count, load and free memory and, on Windows, the processes that have used the most processor time, because a test that ran in half a second on every other Windows run timed out at 5 s together with the files beside it and left nothing saying what else held the machine (with-hide/hide-private#354); it measures nothing before a failure, so a passing run costs and prints nothing.
  A wait that gives up on a race between the engine and the page (the agent tab count in `checkout-owner.spec.ts` and `tab-strip-fit.spec.ts`, the dropped file's paste in `s3.spec.ts`) records both sides at that moment through `dumpOnFailure` in `web/e2e/failure-dump.ts`: a `[failure dump]` line in the log and an attachment in the attempt's `test-results` folder. It rethrows the wait's own error unchanged, so it explains a flake and never absorbs one.
  The way into a Workspace every web spec takes (`enterWorkspace` in `web/e2e/wire.ts`) records the page's side the same way when the shell or the Project's row never draws: whether the app mounted, which screen it shows, the projects the sidebar lists, each request with the status it got and, for a page that counts its events (`countSent`), the first 32 requests that got no answer with Chromium's reason (`pageSide`, `keepFailedRequests`); a passing test prints none of it, because on Windows a shell that never drew opened no socket and raised no page error, which left the lost request unnamed (with-hide/hide-private#116, #133).
  The same dump names failed render regions and, when the page's probe is enabled, their newest eight diagnostics, because a caught sidebar error leaves Main drawn but no project row (with-hide/hide-private#530).
  The web fixture keeps what a daemon's pane holders logged as `holders-<label>-<folder>.log` beside the daemon's own `hided-<label>-<folder>.log`, in the artifact a failed or flaky shard uploads, because only a holder logs that it could not read its terminal, and an agent that stayed starting on Windows while its daemon ran at normal speed could not be explained without it (`keepHolderLogs` in `web/e2e/hided-fixture.ts`, with-hide/hide#3680).
  The checkout PR card's final theme-and-hover step records its row key, distinct DOM mount count, geometry, pointer hit, focus and tooltip state at the failure, before teardown can move the sidebar; its observer keeps only the newest 32 transitions and is removed on every exit (checkout-hover.ts).
  The desktop fixture's waits for the shell in the window (`shellPage`, `relaunch` in `desktop/e2e/fixture.ts`) record the app's side the same way when the shell never draws: the last forty lines of the host's `desktop.log` (its discovery, the CLI's connect records and the window's loads), each window as the main process sees it (its address path, whether it is loading or its renderer is gone, and what the page drew) and, for each page Playwright reports, the requests its performance entries list with their status (`pageSide`; why a request failed is not kept there), because on Windows a window missed its shell for 30 s in the middle of a job while its daemon had started and no view reported a size, and nothing said which step stopped (with-hide/hide-private#328).
  The desktop suite keeps, for each failed attempt, the end of each private daemon's `Logs/core.jsonl` (at most 256 KiB, whole records) as `hided-<n>.jsonl` in that attempt's `test-results` folder, which the same artifact carries, with the run's folders, the repository, the home and the temporary folder written as placeholders, because the host log alone could not show the order of the core's focus records behind a flaky ⌃Tab cycle (issue 629); a passing attempt copies nothing.
  A test that fails its retry too fails the lane; nothing else is retried anywhere.
  On main's push run the same step also files that test, under the same `quarantine` label, deadline and matching as a flaky one, so a test that keeps failing on main gathers its runs in one issue ("Fails on main: ..."), or in the one its flaky runs opened; on a pull request the failure may be the change's own, and the nightly's report files the nightly's, so neither files it here.
  Such an issue may be a break a merge brought rather than a flake: what to do with a red main is [When main's push run fails](../contributing/merging.md#when-mains-push-run-fails).
  A job on main that fails more than three tests files one issue for its suite, which lists them as far as an excerpt holds and which the next such run comments on, because a broken suite is one failure, not forty.
  The pull request that ends the failure closes the issue (`Fixes #n`): nothing closes it when main turns green, since a flaky test passes most runs, and while it is open the repeat lane leaves the test out.
  A job that fails with no test named, such as a download or a build, files nothing on a push run, and neither do `policy`'s script tests and Linux's `web and desktop checks`, which have no report step (#4395).
  The Windows lane's `web unit` jobs, whose Vitest suites fail main more often than any other lane (19 of 60 red push runs, 2026-12-13 to 22), write a JUnit report that two steps of the same script read, one for each package.
  The report step writes it on the job as an error annotation titled `Failed test` (its file and line, and its name on the first line of the message), which the run's summary page shows and the nightly report files (below).
- A job rerun can reveal a flake that neither job's retry classified: a test fails both tries in attempt 1 (`unexpected`), then passes its first try in attempt 2 (`expected`).
  The same reporter's `--history-record` mode preserves each reusable web/desktop job's original Playwright JSON and provenance for seven days, including successful jobs, under `ci-test-history-<suite>-<lane>-<shard>-attempt-<n>`.
  The actual tested commit comes from `git rev-parse HEAD` in that checkout; neither the PR head nor the jobs API's `head_sha` substitutes for a tested merge commit.
  The existing final `verify` job calls `--retry-history`, with the development issues App's token, even after a planned lane failed; it reads only this workflow run's attempts and files through the same `quarantine` issue, deadline, matching and comment contract.
  The nightly's full `verify` call uses this path too; OS-only nightly calls retain their reports but have no final `verify` collector and do not link reruns.
  A link requires equal checkout SHA, OS, calling workflow ref/SHA, suite, test file, complete describe/title path and Playwright project ID/name, plus one unambiguous completed job with the recorded runner, run and attempt.
  Failure evidence requires explicit failed/timed-out results on both tries, each with a located standard `expect(...)` matcher diagnostic in both `error` and every entry of `errors`, followed by an error-free explicit first-try pass in a successful test job.
  Playwright 1.63 JSON does not retain a general matcher type or assertion steps: the collector recognizes its rendered `expect(...).matcher(...)` message after removing terminal controls, with a source file and positive line number.
  Generic exceptions, worker exits, plain test timeouts, mixed assertion/infrastructure errors, report-level errors and custom assertion messages without that format are unsupported or ambiguous and remain `Not measured`; status and retry count alone never prove an assertion failed.
  This is a limited diagnostic format contract, not a classifier for every failure or a guarantee about custom errors that imitate that format; existing within-job flaky reporting is unchanged.
  Skips, expected failures, interrupted or unsupported results, infrastructure failures and missing reports never prove a test passed or flaked; the summary identifies missing or unsupported evidence as `Not measured`.
  The issue keeps the original first failure, the tested SHA, project, job URLs and workflow-attempt URLs, and records each original failure only once across repeated collection and later reruns.
  It reports the original job's runner time and the newly executed passing job's additional runner time when their timestamps measure those intervals; total added run cost remains `not measured`.
  A jobs endpoint can return earlier successful jobs under a new ID and `run_attempt`; a start before the attempt's `run_started_at` is a copied job, never a newly executed pass or added runner cost.
  Runner seconds are not PR wall latency or billed cost, and missing duration is `not measured`.
  History is capped at five workflow attempts, eighty history artifacts, sixteen MiB per archive and expanded contents, ten thousand tests per report and ten pages of one hundred entries per API listing.
  The lane reporter reads its local Playwright JSON once, with the same sixteen MiB cap before parsing, and shares those bytes with history preservation; an oversized input stops reporting with a warning, summary and nonzero exit instead of being loaded again.
  Artifact downloads use the existing `gh` credentials, need gh 2.97 or newer, stop at the byte cap and a 45-second deadline, and reap the child process on every exit.
  Unsupported provenance, ambiguity, API refusal or a resource cap stops history filing with a warning and summary rather than guessing from partial evidence; a history notice cannot turn a failed lane green or block a passing lane.
  Local reporter regressions use fixture reports and mocked APIs, never live test issues or comments.
- A fix is shown by repetition in a CI job, not on a machine under load: `gh workflow run repeat.yml` repeats a named web or desktop spec, unit test file or Rust test module on Linux, macOS or Windows ([The repeat lane](#the-repeat-lane)), and `gh workflow run remote-mailbox.yml --ref <branch> -f repeat=10` runs the remote mailbox lane's tests ten times in one Linux job (nextest's `--stress-count`, with `--retries 0`), and a green job is the evidence.
  A repeated job reads its own report with `scripts/check-stress-report.py`, because `--stress-count` exits 0 when its last iteration passes however many earlier ones failed.
  That the read is right is shown on the runner rather than assumed: `-f repeat=10 -f canary-fail-iteration=3` fails the lane's gate canary in one iteration and passes the rest, and a red job proves the gate ([The repeat lane](#the-repeat-lane)).
- When a test flakes, apply [Choosing what to keep](strategy.md#choosing-what-to-keep) to the failing assertion.
  By the seven-day deadline, record the decision to fix, combine, move or remove the check and the evidence for it.
  Keep the first failure in the issue or linked pull request.
  New issues and overdue reminders link to the same decision guide.
  If the cause or coverage remains unclear, keep the check, record the open question and bring it to the operator.
  Neither the deadline nor the number of failures authorizes a skip or a move to nightly.
- A green lane is not proof that a flaky test passed on that commit: its first attempt failed.
  Read the `Report flaky and failed tests` step and the `quarantine` issues before claiming a flow verified.
- The report step cannot fail a lane: the run already passed.
  If it cannot file (a GitHub error, a run without the App's key), it leaves the unfiled tests in a warning annotation and in the job summary under "Flaky tests that were not filed", and the next flaky run files them; a filed run lists its issues in the same summary.
- GitHub keeps 10 error annotations per step, so one report step runs the script once and annotates at most 8 failed tests; past that it writes one more annotation, `Failed tests not annotated`, whose message is the count it left out.
- `cargo nextest` runs no doc test.
  The workspace has none that runs (its three doc blocks are `ignore`, `text` and `sh`); a runnable doc test needs its own `cargo test --doc` step.
- `verify-cargo.sh test` and `test-scoped` stay `cargo test` for local runs and the sealed harness; they never retry.

What the retry does not do:

- Record each failure in the issue that tracks the test: the run, job and attempt link, the tested SHA, the system, the failing assertion and its message.
  Group failures by assertion signature, not by title, so two causes under one name are not read as one.
- A flaky test is not a product-defect verdict.
  A failure that shows lost or misrouted input, a broken OS contract, or a missing tab the user asked for is a product defect candidate, and is investigated as one.
- Do not make a flaky test pass by raising a timeout or deadline, adding retries beyond the CI one, changing the number of clicks or keys, lowering an expected count, resending an action, accepting a partial string, or skipping it.
  Each of these hides the order or readiness problem the failure was reporting; fix the wait or the gate, or fix the product.

A flaky test is isolated by its issue, never by leaving a required lane:

- Web and desktop e2e tests stay in the lanes their plan selects, with no quarantine tag or step.
- Rust tests never use `ignore` for quarantine.
  An `ignore` that names an external binary, such as `remote_delivery`, is an opt-in run with its own step and says what it needs; it is not a quarantine.

### The repeat lane

A new test that fails one run in ten passes its own pull request nine times in ten, so retrying a failure cannot keep it out.
The `repeat` lane runs the tests a pull request adds or changes many times with no retry, and one failed run fails the lane and so `verify`.
`pr.yml` calls it in two halves: `repeat-count.yml` chooses how many times and on how many shards while the web lane's builds are made, and `repeat-run.yml` runs that choice on them, so a changed spec builds nothing of its own; `repeat.yml` is a hand run of the same two.
Nothing is handed to the nightly.

- **What counts as a changed test is a file, not a test.**
  A web `e2e/*.spec.ts` added or modified runs whole, and so does a module of a crate's `tests/it` binary added or modified (`foo.rs`, `foo/mod.rs` or `foo/bar.rs`, picked by nextest's `test(/^foo::/)`, children included).
  A changed line says nothing reliable about which test it reaches (a helper, a hook, a fixture at the top of the file, a loop that declares tests), and reading the TypeScript to tell is more machinery than the lane earns.
  Only a known flaky web test reads its lines, for the narrower question of whether the pull request changed that test itself (below).
  A change to `tests/it/support` or `tests/it/main.rs`, or a module that lists no test (a helper file such as `stand_ins.rs`, even beside modules that do list tests), selects the crate's whole `it` binary, since what a helper reaches is not knowable from the diff; a deleted file and a desktop spec are not selected; the desktop suite needs the macOS runner, so a desktop spec is repeated by hand (`-f desktop=`), and [Where the macOS runners went](runners-and-shards.md#where-the-macos-runners-went) owns who gets one.
  A unit test file of the `web`, `desktop` or `mobile` package added or modified (`src/a.test.ts`, `src/a.test.tsx`, `e2e/a.unit.ts`, `scripts/a.test.mjs`) runs whole under that package's Vitest, which is what `checks` runs, with the package's other changed files in one run an iteration.
  A unit test file whose tests run on one system says so with Vitest's own declaration around them, `describe.runIf(process.platform === "win32")`, never a skip inside a test: Vitest's listing then leaves out the tests a system does not run, so the lane counts and repeats a file where its tests run (`desktop/e2e/windows-processes.unit.ts`), and the e2e lint still reads each `test` inside it as a test.
  A file under a crate's `src` that the crate's `lib`, `main` or `bin` target builds is selected by the test modules it declares: its own module when only a test build compiles it (`#[cfg(test)] mod clear_tests;` in `hided/src/mobile/` gives `mobile::clear_tests`), and each test-gated module block when a product file holds them (`#[cfg(test)] mod tests { ... }` in `hide-kit/src/process.rs` gives `process::tests`).
  The product module itself is never selected: its name holds the product's code, not its tests. A `src` file whose tests sit nowhere a declaration names is not selected, because the diff cannot say what they are; `scripts/rust_scan.py`, "module_tree", reads the declarations the way rustc does, `#[path]` and inline blocks included.
  `scripts/ci-repeat.py` selects them, `scripts/ci-plan.py` plans the lane from its answer, and `scripts/tests/test_ci_repeat.py` holds both.
- **A known flaky test is repeated only when the pull request changes it: a Rust test's own file, a web test's own lines.**
  Selecting by file reaches more than the changed file declares: a module selects its children and a helper the whole binary, so with-hide/hide#3159, one call changed in `hided/tests/it/pairing.rs`, failed its repeat on `pairing::remote_view::a_screen_page_request_comes_from_a_port_the_host_dialed`, which #3064 already tracks.
  The count job reads the open `quarantine` issues and matches each Rust test the plan lists with the flaky report's own matcher (`tracking` in `scripts/ci-flaky-report.py`, under the name it files a nextest test by, `hided::it pairing::remote_view::...`); the issues are the list, and no other list is kept.
  A matched test whose declaring file the pull request changes is repeated with no retry like any other, so its fix still has to pass every run; the declaring file is the deepest module of the test's name with a file of its own, as `scripts/rust_scan.py` reads the declarations, checked against the plan's changed files (`repeat-rust-files`) before a child module is folded into its parent.
  Any other matched test is left out of the filterset with its binary (`and not ((binary_id(=...) and test(=...)))`, since the programs of one package can hold tests of the same name) and the count listed again; a target left with no test drops out, and when every selected Rust test is left out the Rust leg does not run, while a target that listed no test before anything was left out still fails the lane.
  The `rust` lane still runs a left-out test with its one retry, so a change that breaks it outright fails `verify` there.
  The job summary's `Known flaky tests` section names each test left out and each one repeated because its file changed, with its issue; when the issues cannot be read, nothing is left out and a `Known flaky tests not read` warning says why, never a silent pass or a silent skip.
  A web spec is selected only by a change to itself, so its file says nothing about which of its tests changed, and repeating every test of it repeated a known flaky one that a pull request editing another test never touched: with-hide/hide#3505's test in `hide-bot-rooms.spec.ts`, #3313's in `s3.spec.ts` and #3451's in `session-panel.spec.ts` failed the repeat of such pull requests.
  So a web test's own lines decide: the count job reads the same open issues, matches each listed test with the same `tracking`, under the name the report files a Playwright test by (its spec's path and its describe and test titles joined by ` > `), and repeats a matched test only when the pull request's diff against the base its merge commit merges into (`git diff -U0`, the checkout two commits deep) changes a line of its `test` call, from the line Playwright lists it on to the line the call closes on, as `web/scripts/e2e-test-lines.mjs` reads them with the web package's TypeScript.
  A change to a helper, a hook or a fixture elsewhere in the spec leaves it out, as a Rust helper does; the lane cannot tell what a helper reaches, and the `web-e2e` lane still runs every test of the spec with its one retry, so a change that breaks it outright fails `verify` there.
  A matched test no `test` call starts on the line Playwright lists it on cannot be told apart from the rest of its changed file, so it is repeated, and the summary says why.
  The specs are listed again with Playwright's own `--test-list-invert` of the tests left out, which must name exactly the other tests, and each web shard leaves them out of its listing, its dealing and its run with the same list (`leave-out` of `web-e2e.yml`); when every selected web test is left out the web leg does not run, and when the issues cannot be read nothing is left out and a `Known flaky tests not read` warning says why.
  A unit test file's tests are always repeated, whether or not an issue tracks one, and a hand run leaves out nothing; `leave_out_known_flaky` and `leave_out_known_flaky_web` in `scripts/ci-repeat.py` decide, and `scripts/tests/test_ci_repeat.py` (`KnownFlaky`, `KnownFlakyWeb`) holds them.
- **The web specs' budget is 2400 recorded test-seconds for the pull request.**
  A web test costs seconds, from 1 to 150 of them, so a count of runs said nothing about how long the leg took: one spec of 132 runs at 38 s each held one runner for 84 minutes, and the web leg ended last in 28 % of the pull request runs that ran lanes (measured 2026-11-23 to 27).
  Playwright's own `--list` names the tests that will run (so a loop that declares tests counts as many as it runs), and each weighs its recorded seconds in the Linux table `web/e2e/shard-durations.json`, a test the table lacks weighing the table's median as `scripts/e2e-shard.py` weighs it.
  One pass is the sum of those seconds, and each test runs `clamp(floor(2400 / one pass), 3, 10)` times: a 6.6-second spec runs 10 times on one shard, a spec of 286 seconds 8 times, and one of 630 seconds 3 times.
  The specs run on as many of `web-e2e.yml`'s shards as keep each at 300 s of planned test time or less, at most eight, which hold the whole budget; when even three passes exceed 2400 seconds they run three times anyway, on no more shards.
  A shard runs one group of the tests, dealt by `e2e-shard.py split` as the suite's shards are, for one part of the repeat, so a test heavier than a shard's share repeats on several runners: one test of 75 s runs its ten repeats as 4, 3 and 3 on three shards.
  The repeat is cut only where dealing the tests alone needs more shards, and with no plan under 300 s the shards are the ones whose heaviest is lightest.
  `web_plan` in `scripts/ci-repeat.py` makes the plan and `shard_share` gives each shard its group and repeat; over the 2026-12 table, 167 of the 198 specs plan one shard, and none plans a shard over 300 s.
  The job summary says the tests, their seconds, the shards and the repeat chosen.
- **The Rust modules and the unit test files repeated on Linux share a budget of 200 test runs; a Windows units leg has 200 of its own.**
  N is the number of tests that will run, not the number of files: each package's `vitest list` counts its unit tests, and `cargo nextest list` counts the Rust tests the final plan matches.
  A unit file that lists no test on Linux is not in N: its tests declare Windows, the one other system whose `windows check` runs the packages' Vitest suites in a pull request, so the units job gets a Windows leg that lists it there and repeats it by that count, `clamp(floor(200 / N), 3, 10)` again; a file that lists none there either fails the lane, as a file that lists none anywhere did (`units_plan` and `choose` in `scripts/ci-repeat.py`).
  Before, a pull request that changed `desktop/e2e/windows-processes.unit.ts` repeated it on Linux, where every test skipped, and the lane failed with zero completed runs (#3150, run 46157698314).
  A helper lists none under its own filter, so the PR plan counts and repeats its crate's whole `it` binary instead, and a `src` file that lists no test under its own module repeats its whole target.
  A pull request's repeat asks for no ignored test: they need what another lane prepares (an sshd, an agent's program, Windows OpenSSH, a retained older build) or are a subprocess's entry point that fails run alone, and repeating them here would turn an ordinary pull request red.
  A changed module of ignored tests alone lists none, so it runs its target whole with the ordinary tests, as a helper file does.
  A hand run that names such a module (`-f rust=hide-core:lib:engine::contract`) runs its ignored tests: the Rust job lists it again with `--run-ignored ignored-only` and passes that flag.
  A test is marked ignored because it needs something prepared that an ordinary run should not pay for, so a hand run that asks for ignored tests has the Rust job prepare them first, once, with `. scripts/prepare-ignored-tests.sh`: the built pane holder, its pinned ConPTY runtime on Windows, and the real login shells (`HIDE_TEST_ZSH_BIN`, `HIDE_TEST_FISH_BIN`, `HIDE_TEST_BASH_BIN`, `HIDE_TEST_TCSH_BIN`, `HIDE_TEST_CSH_BIN`).
  `rust.yml`'s `prepared tests` source that one script too, so a test that needs one more thing is a change in one place; a lane that prepared its own again would drift from the other.
  The count job's listing builds the changed crates' tests, the one build of them the lane makes: it packs each target of the plan into a nextest archive with the cargo arguments the listing used, so cargo only packs what it built (`rust_archive`), and the Rust job runs the archives as the `rust` lane's shards do ([The Rust lane's shards](runners-and-shards.md#the-rust-lanes-shards)).
  Before, the Rust job built the same tests again on its own runner, 2 to 4 minutes of every Rust repeat.
  Each test runs `clamp(floor(200 / N), 3, 10)` times: 5 tests run 10 times (50 runs), 20 run 10 (200), 50 run 4 (200), and 100 run 3 (300, the floor of 3 wins).
  Fewer than three repeats shows too little, so a pull request that changes more than 66 of them runs over 200.
  The job summary says how many tests were counted and the repeat chosen.
- **Web specs** run through `web-e2e.yml` with `specs`, `repeat`, `shards` and `repeat-parts` (a pull request's on the suite's own builds, with the same fixtures and runner setup; a hand run's one shard builds in place) as `playwright test --retries=0 --repeat-each=<share> <spec>$...`, with the shard's `--test-list` and the same `e2e-shard.py check` as a suite shard when the tests are dealt into groups.
  Each shard keeps passes and declared skips by file, describe path and title.
  `repeat total` requires every shard, its assigned repeat count per test and the full repeat count for each name across shards.
  A pull request must also match the count job's filtered list by SHA-256. A manual run checks each shard against its own filtered listing on the chosen system.
  A consistently declared skip contributes no pass. Mixed skips and passes, retries and a shard with no passes fail the repeat.
  The lane files no flaky issue because this run has no retries.
  **Unit test files** run as `<package> test --retry=0 <file>` once per iteration, `<repeat>` times, through the package's own `test` script, which builds what the tests import; Vitest has no `--repeat-each`, and each iteration writes its own report, which `scripts/check-stress-report.py` reads for the verdict.
  **Rust modules** run under nextest with `--profile ci --retries 0 --stress-count <repeat>`: a pull request's from the count job's archive of their target (`--archive-file`, the filterset picking the modules), and a hand run's built on the `rust` lane's caches, selected by target: `--test it` for a `tests/it` module, `--lib` or `--bins` for a `src` module.
  A PR's all-ignored module runs its target's ordinary tests, as above; the remote mailbox lane has its own `repeat` input for its opt-in tests.
  A hand run keeps the named module's filter, so a module with no runnable test fails; a module whose tests are all ignored is proved this way, which is how a fix to one is shown on the system it failed (`gh workflow run repeat.yml --ref <branch> -f rust='hide-core:lib:engine::contract' -f repeat=20`).
- **A failed iteration fails the lane, whatever nextest's exit status.**
  `--stress-count N` exits 0 when the last iteration passes, so iterations 1 to N-1 can each fail and the command still ends successful: on 2026-11-14 a job ended green with `20/20 stress run iterations: 19 passed, 1 failed` in its log (run 43626029599).
  `scripts/check-stress-report.py` reads the run's own JUnit report and its nextest log, and fails on any failed testcase or any failed iteration the summary counts; `repeat-run.yml` runs it after every repeated leg, and the remote mailbox and WSL device lanes take it for their own `--stress-count` runs.
  It also fails a run whose summary counts fewer iterations than were asked for, and one whose log holds no stress summary at all when a repeat was asked for, so a truncated run, or a step that never repeated anything, proves nothing.
- **The gate is shown on a real runner, not assumed.**
  The remote mailbox lane runs `hided/tests/it/stress_gate_canary.rs` beside its own tests: with `canary-fail-iteration` naming a 1-based iteration it fails in that one and passes in the rest, so the run ends with a summary that counts a failure nextest itself exits 0 for, and a red job is the gate working.
  The canary passes with the input empty, which is every ordinary run, and it injects nothing into a product test: no product test carries a fault path.
  It reads nextest's own `NEXTEST_STRESS_CURRENT` (the 0-based iteration, `none` outside a `--stress-count` run) rather than counting processes, so the iteration it fails is the one nextest says it is in.
  An iteration the run's repeat cannot reach, or the last one, which nextest itself fails on, stops the lane before it starts, so a hand run cannot pass for the wrong reason.
- **A chosen repeat leg must complete tests.**
  `scripts/ci-repeat.py choose` writes explicit `run-web`, `run-units` and `run-rust` decisions on every branch.
  The final `verdict` job always checks those decisions, every job result and the actual completed runs from Playwright JSON, Vitest JUnit and nextest JUnit reports.
  A missing decision or report, a chosen job skipped, cancelled or failed, or zero completed tests fails the lane and `pr.yml`'s required `verify` check.
  A PR with no changed tests may skip every repeat leg; selected files that list no tests fail during counting.
- **All three run on Linux in a pull request**, except a unit test file whose tests declare Windows, as above.
  A fix is shown on the system that failed with a hand run, with no temporary commit:

  ```sh
  # web specs, N times, on linux (default), macos or windows
  gh workflow run repeat.yml --ref <branch> -f runner=windows -f web='s3.spec.ts' -f repeat=10
  # some tests of a spec, by Playwright's --grep
  gh workflow run repeat.yml --ref <branch> -f web='s3.spec.ts' -f grep='explorer' -f repeat=20
  # unit test files of a package
  gh workflow run repeat.yml --ref <branch> -f units='web/src/searchDetail.test.ts' -f repeat=10
  # desktop specs, all their repeats in one job of the system asked for
  gh workflow run repeat.yml --ref <branch> -f runner=macos -f desktop='restoration.spec.ts first-run.spec.ts' -f repeat=20
  # Rust test modules, as package:test:module, where test is it, lib or bin
  gh workflow run repeat.yml --ref <branch> -f runner=macos -f rust='hided:it:handshake hided:lib:mobile::clear_tests' -f repeat=10
  ```

  `repeat` is 1 to 100, and a name that is no spec, unit test file or module fails before anything runs.
  `desktop` is a hand run's alone: nothing in a pull request or on main repeats a desktop spec, because the organization runs five macOS jobs at once.
  Its repeats run one after another in one job of `desktop-e2e.yml` (`specs` and `repeat`), with no retry and no flaky issue filed, and `scripts/ci-repeat.py report` fails a run that passed no test.
  A named spec, file or module with no runnable test, a `grep` that keeps none, and a spec whose tests all skip fail rather than ending green with no work.
  A green run with completed tests is the evidence.
  The macOS runner is the scarce one (operator decision 2026-11-01), so ask for it only when macOS is what failed.
  A hand run's web specs run on one shard, the repeat it named; the step cap for a web repeat is 120 minutes, which a pull request's 300-second shards stay far inside and a hand run of 100 repeats of a long spec can reach.

#### Comparing a large Rust repeat

Run `gh workflow run repeat-comparison.yml --ref <branch>` by hand for a timing sample.
Use a full new run for each sample, since a partial rerun cannot supply the current attempt's archive and all three results.
Only one comparison runs at a time.
It builds the ordinary Linux `hide-core --lib` tests once and runs them three times without retries on one runner and on two runners sharing the work.
It includes known flaky tests and does not reproduce a pull request's exclusions.
It runs outside `verify` and cannot satisfy any required check.

Each runner checks the stress summary and JUnit failures and must show the same nonempty test set exactly once per iteration.
The two partitions together must match the single runner by binary and test name, with no duplicates.
The summary compares test seconds and combined runner seconds.
Check queue time, setup and total job minutes separately before considering a change to the required lane.
A faster split alone cannot show that changing test order preserves the failures the original run would catch.

### Nightly failures

The nightly runs at 02:17 in Korea (17:17 UTC): Linux and Windows every day, and macOS on Monday and Thursday (operator decision 2026-11-28).
One full run had held 7 macOS jobs for 65 minutes, and the account shares five macOS runners across every repository, so the nightly was turned off on 2026-11-22 and two releases then lost about 13 hours to breaks first seen on their candidate.
Each cron line names a lane, `scripts/ci-plan.py nightly-scope` turns it into the jobs and systems that run, and `nightly-aggregate` checks the run against the same answer: `all` (Monday and Thursday) is every job on every system with `verify` and the macOS package, `daily` (the other days) is the direct jobs on Linux and Windows (the agent journey and canary, holder restart, the agent contracts, the desktop and Windows web `@platform` tests) with the Linux and Windows packages.
A hand run picks `all`, `daily`, one system or `agy` (`gh workflow run nightly.yml --ref <branch> -f lane=<lane>`).

The nightly's `report` job (`scripts/ci-flaky-report.py --nightly`) is the one writer of `nightly-failure` issues, so the run's cap, the comments and the closing never race between lanes; a lane only writes its annotations.
The agent canary's jobs in the same run are not the report's: it neither waits for nor reads them, since a vendor's release that breaks Hide is kept in its agent's `agent-canary` issue and a cell the pins fail too is filed from `agent journey` ([VERIFICATION.md](../VERIFICATION.md#the-agent-canary)).

- A failure is one issue: a test a lane annotated as `Failed test`, a check the performance lane annotated as `Failed measurement`, or, for a failed job that annotated none (its report step died, wrote nothing or never ran), the lane and its failed step.
  The lane is the job's name without its shard, so a test is the same failure in whichever shard ran it; `verify`'s gate, which fails whenever a lane it waits for did, is not a lane.
  A step that only prepares the runner (checking out, installing, a lost runner) adds the label `infra`; any other step, a build included, does not.
- The issue names the test, measurement or step, the lane and its runner, an excerpt of the error (run through the same cleaning as a flaky issue's), the run and its commit, the lane's last green nightly within 14 runs, the pull requests merged since then that touched the failing test's file (for a step, the lane's workflows and the scripts they call; for a measurement, every one of them, since a measurement moves with any change) as candidates, and an expiry two days out.
  It is ended by fixing the cause or reverting the candidate; a longer timeout, more retries or a skip does not end it.
- The same failure again (a hidden `nightly-failure:<lane>:<test or step>` marker) is one comment per run attempt on the open issue, never a second issue.
  Windows web/build and Windows/macOS desktop calls that moved under `verify` resolve their former lane names to the same suite, so existing issues and green history remain connected; OS-only hand runs keep their direct names and use the same mapping.
- A scheduled run on main, or a hand run of `all`, that passes a lane closes that lane's issues with a comment naming the commit and the run; a skipped or cancelled lane closes nothing, so a macOS lane's issue waits for the next Monday or Thursday run.
- One run opens at most 10 issues; the rest, with the count of failed tests a lane had no annotation room for, go into one issue, `nightly: N more failures in run <id>`, which the next scheduled run closes as it files its own.
- A run of any other branch writes no issue.
- A failed scheduled nightly on main, or an open `nightly-failure` issue, stops a release candidate at its first job ([CONTRIBUTING.md](../../CONTRIBUTING.md#releases)), so the issues are read before a release rather than after it.
- The report fails its job when GitHub does, and when it cannot mint the App's token, so a failure it could not file shows as a red report job rather than a silence.
  `--dry-run` with `--runs-repo` and `--run` prints what it would write for any finished run and writes nothing; `--issues-repo` reads another issue repository than with-hide/hide.
- The report reads a failed job's log through `gh api`, which from gh 2.97 hands over a body carrying a terminal escape only when told `--allow-escape-sequences`, and every job log carries one (the runner colors each step's command), so the report and its `--dry-run` need gh 2.97 or later.
  An older gh does not know that flag, so the report reads `gh --version` before the first log and stops with one line naming the minimum, the version it found and the fix (`upgrade gh`) instead of gh's `unknown flag` and usage.
  It decodes whatever bytes the log holds, reads a carriage return as a line break and removes every terminal control before it parses or quotes the text, and every excerpt a lane writes into an annotation or the report quotes into an issue goes through the same removal; on 2026-10-10 and 2026-10-16 the report died on the first log it read and opened no issue.
