#!/usr/bin/env python3
"""Turn one CI run's test outcomes into GitHub issues.

Playwright and cargo-nextest retry a failed test once in CI; Vitest retries
nothing. Each lane's report step reads its tool's own report (Playwright's
JSON, nextest's or Vitest's JUnit):

- a test that passes the retry is flaky, and the run passes. The step files it
  as an issue labelled `quarantine` with a seven-day deadline, or adds the run
  to the open issue that already tracks it;
- a test that fails the retry too failed the lane. The step writes it on the
  job as an error annotation titled `Failed test`, with the test's file and
  line and its name on the first line of the message: the annotations are the
  record the nightly report reads, and the run's summary page shows the names.
  On main's push run it also files the test as a flaky one is filed, since no
  pull request is there to answer for it; on any other run it files nothing.

An excerpt says what the test was doing, not only how it ended: a timed-out
Playwright test's carries every error and the last steps its trace kept, and a
JUnit case that names no message carries the end of the test's own output.

    ci-flaky-report.py --suite web --playwright web/e2e-report.json
    ci-flaky-report.py --suite web --junit web/unit-report.xml
    ci-flaky-report.py --suite rust --junit target/nextest/ci/junit.xml

The nightly performance lane has no tests and no retry: its judge, in
`scripts/web-shell-measure/`, writes a record whose `failures` are the checks
the run failed, and `--measurement` writes each as an error annotation titled
`Failed measurement`, with the check on the first line:

    ci-flaky-report.py --measurement nightly-summary.json

A run with a flaky test also sets the step output `flaky=true`, so the lane
keeps the same logs it keeps for a failure: the first attempt's daemon, holder
and input logs are the evidence its issue needs. The reusable web/desktop
lanes also keep immutable, attempt-named Playwright reports with the actual
checkout SHA (`--history-record`). The existing verify job's `--retry-history`
connects an earlier unexpected failure to a later first-try pass, only within
the same workflow run and at the same tested checkout, OS and test identity.
Missing reports and infrastructure failures never prove a test passed.

The nightly's report job (`--nightly`) is the one writer of `nightly-failure`
issues, so the run's cap, the recurrence comments and the closing never race:
one issue per test or measurement a lane annotated, or, for a failed job with
no such annotation, per lane and failed step; a comment per run attempt on the
issue already open for the same failure; and a lane that passes a scheduled
run on main closes its issues. docs/TESTING.md, "Flaky tests" and "Nightly
failures", owns the policy.

    ci-flaky-report.py --nightly --lane-input all
    ci-flaky-report.py --nightly --runs-repo OWNER/REPO --run RUN_ID --dry-run

The issues live in the public repository with its user bug reports
(`ISSUE_REPOSITORY`), told apart by their labels; the runs, jobs, logs,
artifacts and pull requests read are those of GITHUB_REPOSITORY. It talks to
GitHub through `gh` (GH_TOKEN and the run's GITHUB_* variables come from
Actions); GH_TOKEN is the issues GitHub App's token, which writes the issues
and reads Actions, checks and pull requests. A lane's step must not fail the
lane: the flaky run already passed, and the report is a notice, so a GitHub
error costs one missed issue the next flaky run files. The nightly report
reads job logs, which needs gh 2.97 or newer, and refuses an older gh before
the first log read. The report job fails when GitHub does, so a failure it
could not file is a red job rather than a silence.
"""
import argparse
from datetime import date, datetime, timedelta
import functools
import hashlib
import io
import json
import os
from pathlib import Path, PureWindowsPath
import re
import subprocess
import sys
import threading
import xml.etree.ElementTree as ET
import zipfile

# Where every issue this script files lives: the public repository, beside the
# user bug reports, which the labels below tell them apart from.
ISSUE_REPOSITORY = "with-hide/hide"
LABEL = "quarantine"
EXPIRY_DAYS = 7
FLAKE_GUIDANCE = (
    f"[Review the failing assertion](https://github.com/{ISSUE_REPOSITORY}/blob/main/docs/testing/strategy.md#choosing-what-to-keep). "
    "Fix the cause or show why coverage is preserved or no longer needed. "
    "If unsure, keep the check in its required lane and record what remains unresolved."
)
# A lane whose run on main failed more tests than this broke as a whole: one
# issue lists them. In the 60 red push runs of 2026-12-13 to 22 no job named
# more than three.
MAIN_FAILURES = 3
# A run with more flaky tests than this is a broken environment, not flakiness;
# the rest are counted in the log, not filed.
MAX_PER_RUN = 20
# The oldest gh that hands over a job log: `gh_reads_logs`.
GH_FOR_LOGS = (2, 97)
# Terminal control in text read from a job log or bound for a public page:
# ECMA-48 escape sequences (CSI, such as the color the runner puts around each
# step's command in every job log; the OSC, DCS, SOS, PM and APC strings, each
# to its terminator or the end of its line; and the shorter forms) and every
# other C0 and C1 control but tab and newline. A carriage return ends a line
# (`plain`), as a terminal shows it.
CONTROL = re.compile(
    r"(?:\x1b\[|\x9b)[0-?]*[ -/]*[@-~]|\x1b(?:[\]PX^_][^\x07\x1b\n]*(?:\x07|\x1b\\)?|[ -/]*[0-~])?"
    r"|[\x00-\x08\x0b-\x1f\x7f-\x9f]"
)
# Hand-written issues quote a title cut short ("Agent tabs shrink in stages...");
# only they match by this much of the name (`tracks`).
MATCH_PREFIX = 20
# A home folder in a quoted path names the account that ran it; an excerpt
# goes to a public page. (The literals are split so the workstation-identity
# check does not read this line as one.)
HOME = re.compile(r"(/Users" r"/|/home" r"/|[A-Za-z]:\\Users" r"\\)[^/\\\s]+")
# An excerpt keeps this much of a longer text, HEAD of it from its start, where
# an error says what failed, and the rest from its end, where a test's output
# and its last steps say what it was doing.
EXCERPT = 2000
HEAD = 600
CUT = "\n[...]\n"
LAST_STEPS = 6
# A GitHub token, and the one a fixture's address hands its daemon (`#token=`).
TOKEN = re.compile(r"\b(gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})|(?<=[#?&]token=)[^\s\"'&)]+")

# The annotation a lane writes for a test that failed its retry too, and the
# one that counts those it had no room for. GitHub keeps 10 error annotations
# per step (REST check runs, "Update a check run"); one report step runs this
# script once, so 8 tests and the count leave one for the runner's own.
FAILED_TITLE = "Failed test"
UNANNOTATED_TITLE = "Failed tests not annotated"
ANNOTATED_TESTS = 8
# A failed check of a performance measurement. It names no file: a figure can
# move with any change, so every pull request merged since the lane's last
# green nightly is a candidate.
MEASUREMENT_TITLE = "Failed measurement"

NIGHTLY_LABEL = "nightly-failure"
INFRA_LABEL = "infra"
NIGHTLY_EXPIRY_DAYS = 2
# A broken environment fails everything at once; past this many new issues a
# run files one issue listing the rest (design principle 15).
NEW_ISSUES_PER_RUN = 10
# How far back the last green nightly of a lane is looked for.
GREEN_LOOKBACK_RUNS = 14
# Every listing reads at most this many pages of 100.
PAGES = 10
# Same-run history is deliberately small. Hitting a bound fails the report,
# never turns a partial search into a successful test or a new issue.
HISTORY_ATTEMPTS = 5
HISTORY_ARTIFACTS = 80
HISTORY_BYTES = 16 * 1024 * 1024
HISTORY_TESTS = 10000
HISTORY_PREFIX = "ci-test-history-"
# Jobs that only report on the others: this job, and `verify`'s gate, which
# fails whenever a lane it waits for did and so names no failure of its own.
REPORT_JOBS = ("nightly report", "verify / verify")
# The agent canary's jobs in the nightly: a cell only an agent's latest
# release fails is the vendor's, kept in that agent's `agent-canary` issue
# (scripts/agent-canary-record.py), and one the pins fail too is filed from
# `agent journey`, so the report reads none of them.
CANARY_JOBS = "agent canary "
# Full nightly runs moved these duplicate calls under verify. Keep old issue
# keys and green history attached to the identical suite, including build
# failures; OS-only dispatch still uses the former job names. The Rust lane's
# one job became its build, lint and test shards (`rust.yml`), and the Windows
# lane's one job its builds, Rust tests and unit suites (`windows-check.yml`),
# and the web and desktop checks' one job the web unit suite and the rest:
# each lane's jobs keep the one lane's key, so its issues match a failure in
# any of them and close only when every one passed. The Linux web lane's two
# builds moved to a call of their own, `web build`.
LANE_MOVES = {
    "verify / rust workspace / build tests": "verify / rust workspace",
    "verify / rust workspace / lint": "verify / rust workspace",
    "verify / rust workspace / tests": "verify / rust workspace",
    "verify / rust workspace / prepared tests": "verify / rust workspace",
    "verify / web and desktop checks (web unit)": "verify / web and desktop checks",
    "verify / web and desktop checks (static and desktop)": "verify / web and desktop checks",
    "verify / web build / build hided linux": "verify / web e2e / build hided linux",
    "verify / web build / build web shell linux": "verify / web e2e / build web shell linux",
    "verify / windows check / build core tests": "verify / windows check",
    "verify / windows check / build other tests": "verify / windows check",
    "verify / windows check / core tests": "verify / windows check",
    "verify / windows check / other tests": "verify / windows check",
    "verify / windows check / prepared tests": "verify / windows check",
    "verify / windows check / web unit": "verify / windows check",
    "web e2e (Windows @platform) / build hided nightly-windows": "verify / windows e2e / build hided windows",
    "web e2e (Windows @platform) / web e2e nightly-windows": "verify / windows e2e / web e2e windows",
    "desktop e2e (macos full) / desktop e2e nightly-macos": "verify / desktop e2e / desktop e2e macos",
    "desktop e2e (windows @platform) / desktop e2e nightly-windows": "verify / windows desktop / desktop e2e windows",
}
SHARD = re.compile(r" \d+/\d+$")
# Steps that prepare the runner rather than check the code: a failure there is
# the runner's or a download's. Anything else, a build included, is not.
INFRA_STEP = re.compile(
    r"Set up job|Keep line endings as committed|Install .+|\(runner\)"
    r"|Run (actions/checkout|actions/setup-node|actions/download-artifact|pnpm/action-setup|Swatinem/rust-cache)@.+"
)
# A failed job with no failed step lost its runner.
RUNNER_STEP = "(runner)"


def last_steps(attachments):
    """The last steps a timed-out test started, from the trace its attempt kept.

    A trace is a zip whose `test.trace` holds one JSON event a line: `before`
    and `after` for each step, times in milliseconds on one clock, and `error`
    where the test ran out of time. What starts after that is teardown. A step
    with no stack is Playwright's own setup, shown only when nothing else ran.
    """
    path = next((item.get("path") for item in attachments if item.get("name") == "trace"), None)
    if not path or not Path(path).is_file():
        return ""
    try:
        with zipfile.ZipFile(path) as archive:
            events = [json.loads(line) for line in archive.read("test.trace").decode("utf-8").splitlines()]
        start = next(event["monotonicTime"] for event in events if event["type"] == "context-options")
        steps, ended = [], set()
        for event in events:
            if event["type"] == "error":
                break
            if event["type"] == "before":
                steps.append(event)
            elif event["type"] == "after":
                ended.add(event["callId"])
        lines = []
        for step in ([step for step in steps if step.get("stack")] or steps)[-LAST_STEPS:]:
            line = " ".join(f"{(step['startTime'] - start) / 1000:.1f}s {step['title']} {step.get('subtitle') or ''}".split())
            for called in (step.get("stack") or [])[:1]:
                # A Windows runner writes its paths with backslashes.
                line += f" ({PureWindowsPath(called['file']).name}:{called['line']})"
            lines.append(line if step["callId"] in ended else f"{line}, unfinished")
    except (OSError, LookupError, TypeError, AttributeError, ValueError, StopIteration, zipfile.BadZipFile) as error:
        return f"(the trace could not be read: {type(error).__name__}: {error})"
    return "Last steps:\n" + "\n".join(lines)


def playwright_error(result):
    """Every error of an attempt; a test out of time names the pending action in its second, or none."""
    errors = [error.get("message", "") for error in result.get("errors") or [result.get("error") or {}]]
    if result.get("status") == "timedOut":
        errors.append(last_steps(result.get("attachments") or []))
    return "\n\n".join(filter(None, errors))


def playwright_tests(report, suite, status):
    found = []

    def walk(node, trail):
        for spec in node.get("specs", []):
            for test in spec.get("tests", []):
                if test.get("status") != status:
                    continue
                results = test.get("results") or [{}]
                # A flaky test's evidence is its first attempt; a failed
                # test's is the last one, the failure that stands.
                result = results[0] if status == "flaky" else results[-1]
                found.append({
                    "file": f"{suite}/e2e/{spec['file']}",
                    "line": spec.get("line"),
                    "name": " > ".join(trail + [spec["title"]]),
                    "error": playwright_error(result),
                })
        for child in node.get("suites", []):
            walk(child, trail + [child["title"]])

    for top in report.get("suites", []):
        walk(top, [])
    return found


def playwright_flaky(report, suite):
    return playwright_tests(report, suite, "flaky")


def playwright_failed(report, suite):
    return playwright_tests(report, suite, "unexpected")


# How Vitest reports a test, or a hook of one, that ran past its limit.
VITEST_HANG = re.compile(r"(?:Error: )?(?:Test|Hook) timed out in ")


def junit_error(node, case):
    """What a failed attempt said, with its own output when it said only how it ended.

    nextest writes a hang ended by the profile's slow-timeout, or an exit whose
    output it found no message in, as a type alone ("test timeout"), and Vitest
    a hang as the timeout it reached. The output of an attempt that a retry
    followed is inside it; the case's own is the last attempt's.
    """
    error = (node.text or "").strip() or node.get("message") or node.get("type") or ""
    if error != node.get("type") and not VITEST_HANG.match(error):
        return error
    attempt = case if node.tag in ("failure", "error") else node
    outputs = ((label, (attempt.findtext(name) or "").strip())
               for name, label in (("system-out", "Its output"), ("system-err", "Its error output")))
    return "\n\n".join([error, *(f"{label}:\n{output}" for label, output in outputs if output)])


def nextest_name(binary, test):
    """A nextest test as an issue names it: its binary id, which nextest's
    JUnit report writes as the classname (`hided::it`, `hided` for a library),
    then its name (`pairing::remote_view::a_test`).

    The repeat lane names each test it lists this way, so one `quarantine`
    issue tracks a test in both (`scripts/ci-repeat.py`, "leave_out_known_flaky").
    """
    return f"{binary} {test}"


def nextest_flaky(root):
    found = []
    for case in root.iter("testcase"):
        flake = case.find("flakyFailure")
        if flake is None:
            flake = case.find("flakyError")
        if flake is not None:
            found.append({"file": None, "name": nextest_name(case.get("classname"), case.get("name")), "error": junit_error(flake, case)})
    return found


def junit_failed(root, suite):
    """Each failed test of a nextest report, or of a web or desktop unit suite's Vitest one."""
    found = []
    for case in root.iter("testcase"):
        failure = case.find("failure")
        if failure is None:
            failure = case.find("error")
        if failure is None:
            continue
        classname = case.get("classname") or ""
        if suite == "rust":
            # The crate's folder: nextest names a test by crate and binary, not file.
            where = {"file": classname.split("::")[0] or None, "name": nextest_name(classname, case.get("name"))}
        else:
            where = {"file": f"{suite}/{classname}", "name": plain(case.get("name"))}
        found.append({**where, "line": None, "error": junit_error(failure, case)})
    return found


def plain(text):
    """`text` with its line breaks as newlines and no terminal control."""
    return CONTROL.sub("", re.sub(r"\r\n?", "\n", text))


def clean(text):
    """`text` as a public page may show it, inside a code block."""
    text = TOKEN.sub("***", HOME.sub(r"\1~", plain(text))).replace("```", "'''").strip()
    if len(text) > EXCERPT:
        text = text[:HEAD] + CUT + text[HEAD + len(CUT) - EXCERPT:]
    return text or "(no message)"


def escape_data(text):
    return text.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")


def escape_property(text):
    return escape_data(text).replace(":", "%3A").replace(",", "%2C")


def annotate(failed, write=print, title=FAILED_TITLE):
    """Writes each test that failed its retry (or each failed measurement) as an annotation on the job."""
    for test in failed[:ANNOTATED_TESTS]:
        properties = [f"file={escape_property(test['file'])}"] if test.get("file") else []
        if test.get("line"):
            properties.append(f"line={int(test['line'])}")
        properties.append(f"title={escape_property(title)}")
        name = " ".join(test["name"].splitlines())
        write(f"::error {','.join(properties)}::{escape_data(name + chr(10) + clean(test['error']))}")
    if len(failed) > ANNOTATED_TESTS:
        write(f"::error title={escape_property(UNANNOTATED_TITLE)}::{len(failed) - ANNOTATED_TESTS}")


# The `- Test:` line `new_issue` writes (`label_of`'s two forms). An issue
# carrying it was filed by this script and names its test whole.
FILED_TEST = re.compile(r'^- Test: `([^`\n]+)`(?: "(.*)")?$', re.M)


def tracks(issue, test):
    """Whether an open issue is about this test.

    An issue this script filed names its test whole, so only that exact file
    and name match: a renamed test, or a sibling that starts the same way,
    opens an issue of its own. A hand-written issue about a web test quotes a
    title cut short ("Agent tabs shrink in stages..."), so it matches by the
    file and the start of the name. One about a nextest test, which has no
    file, matches only where it names the test whole, its binary id and its
    path: `a_test` is not the test an issue quoting `a_test_twice` is about.
    """
    body = issue.get("body") or ""
    filed = FILED_TEST.search(body)
    if filed:
        return filed.groups() == ((test["file"], test["name"]) if test["file"] else (test["name"], None))
    if not test["file"]:
        return re.search(rf"(?<![\w:-]){re.escape(test['name'])}(?![\w:])", body) is not None
    if test["file"] not in body:
        return False
    return test["name"].split(" > ")[-1][:MATCH_PREFIX] in body


def tracking(issues, test):
    """The first of these issues that tracks the test (`tracks`), or None."""
    return next((issue for issue in issues if tracks(issue, test)), None)


def run_facts(env):
    server, repo, run = env["GITHUB_SERVER_URL"], env["GITHUB_REPOSITORY"], env["GITHUB_RUN_ID"]
    pull = re.fullmatch(r"refs/pull/(\d+)/merge", env.get("GITHUB_REF", ""))
    return {
        "marker": f"<!-- flaky-run:{run}:{env.get('GITHUB_RUN_ATTEMPT', '1')} -->",
        "run": f"{server}/{repo}/actions/runs/{run}",
        # The issue lives in another repository, where a bare #N names its own.
        "change": f"pull request {repo}#{pull.group(1)}" if pull else env.get("GITHUB_REF", "unknown ref"),
        "sha": env.get("GITHUB_SHA", "unknown")[:12],
    }


def label_of(test):
    return f"`{test['file']}` \"{test['name']}\"" if test["file"] else f"`{test['name']}`"


def on_main(env):
    """Whether this is main's push run. The nightly runs on main too, and its own report files its failures."""
    return env.get("GITHUB_EVENT_NAME") == "push" and env.get("GITHUB_REF") == "refs/heads/main"


def main_failures(failed, suite):
    """The failed tests of a lane's run on main as `report` files them, or the lane when it broke as a whole."""
    # An issue names a nextest test without the crate's folder its annotation points at (`tracks`).
    found = [{**test, "file": None if suite == "rust" else test["file"], "failed": True} for test in failed]
    if len(found) <= MAIN_FAILURES:
        return found
    listed = "\n".join([f"{len(found)} tests failed:", *(label_of(test) for test in found)])
    return [{"file": None, "name": f"{suite} suite: more than {MAIN_FAILURES} tests failed in one job", "error": listed, "failed": True}]


def new_issue(test, system, facts, today):
    failed = test.get("failed")
    first = "The" if failed else "First attempt's"
    expires = (today + timedelta(days=EXPIRY_DAYS)).isoformat()
    return {
        "title": f"{'Fails on main' if failed else 'Flaky test'}: {test['name']}"[:200],
        "labels": [LABEL, "bug"],
        "body": (
            f"{test.get('marker', facts['marker'])}\n"
            + ("CI found this test flaky across job attempts at the same tested commit.\n\n" if test.get("history") else
               "Main's push run failed on this test and passed no retry of it: a flaky test or a break a merge brought.\n\n" if failed else
               "CI found this test flaky: it failed, then passed on the one retry in the same job, so the run passed.\n\n")
            + f"- Test: {label_of(test)}\n- System: {system}\n"
            f"- First seen: {facts['run']} ({facts['change']}, commit {facts['sha']})\n- Expires: {expires}\n\n"
            f"{first} failure:\n\n```\n{clean(test['error'])}\n```\n\n"
            f"{test.get('history', '')}"
            f"Record a decision by the expiry date. {FLAKE_GUIDANCE} "
            "A longer timeout, more retries or a lower expectation does not end this issue. "
            "Each later run it fails in adds a comment here.\n"
        ),
    }


def comment(test, system, facts, expired):
    late = f"\n\nThis issue is past its expiry date. {FLAKE_GUIDANCE}" if expired else ""
    return (
        f"{test.get('marker', facts['marker'])}\n{'Failed on main, on' if test.get('failed') else 'Flaky again on'} {system}: {facts['run']} ({facts['change']}, commit {facts['sha']}).\n\n"
        f"```\n{clean(test['error'])}\n```\n\n{test.get('history', '')}{late}"
    )


@functools.cache
def gh_reads_logs():
    """Refuse a gh too old to read a job log, before the first one is read.

    gh 2.97 and later refuse a raw body that carries a terminal escape, as every
    job log does, unless told `--allow-escape-sequences`, which an older gh does
    not know: it would answer `unknown flag` and print its usage.
    """
    try:
        done = subprocess.run(["gh", "--version"], capture_output=True, timeout=10)
    except (OSError, subprocess.TimeoutExpired) as error:
        raise RuntimeError(f"gh could not run: {error}") from error
    said = done.stdout.decode("utf-8", "replace")
    version = re.match(r"gh version ((\d+)\.(\d+)\S*)", said)
    if done.returncode or not version:
        raise RuntimeError(f"gh --version did not say a version: {(said or done.stderr.decode('utf-8', 'replace')).strip()}")
    if (int(version[2]), int(version[3])) < GH_FOR_LOGS:
        raise RuntimeError(
            f"needs gh {'.'.join(map(str, GH_FOR_LOGS))} or newer to read job logs (found {version[1]}); upgrade gh"
        )


def gh(args, body=None, raw=False):
    """`gh api`'s JSON answer, or with `raw` a body's text with its terminal control removed.

    A raw body, such as a job log, is the bytes the job wrote, terminal escapes
    and all (`gh_reads_logs`), and a job may have written bytes that are not UTF-8.
    """
    if raw:
        gh_reads_logs()
    try:
        done = subprocess.run(
            ["gh", "api", *(["--allow-escape-sequences"] if raw else []), *args],
            input=None if body is None else json.dumps(body).encode("utf-8"), capture_output=True,
            timeout=30,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        raise RuntimeError(f"gh could not run: {error}") from error
    # gh speaks UTF-8; a named encoding keeps a Windows runner from reading it as cp1252.
    if done.returncode:
        raise RuntimeError(f"gh api {' '.join(args)}: {done.stderr.decode('utf-8', 'replace').strip()}")
    if raw:
        return plain(done.stdout.decode("utf-8", "replace"))
    return json.loads(done.stdout.decode("utf-8")) if done.stdout.strip() else None


def open_issues(repo, call=gh):
    issues = listing(call, f"repos/{repo}/issues?labels={LABEL}&state=open")
    return [issue for issue in issues if "pull_request" not in issue]


def report(tests, system, env, call=gh, today=None, issues=ISSUE_REPOSITORY):
    today = today or date.today()
    facts = run_facts(env)
    if len(tests) > MAX_PER_RUN:
        print(f"::warning::{len(tests)} tests to file in one run; filing the first {MAX_PER_RUN}")
    tracked = open_issues(issues, call)
    lines = [f"### Tests filed ({system})", ""]
    for test in tests[:MAX_PER_RUN]:
        facts = {**facts, "sha": test.get("tested_sha", env.get("GITHUB_SHA", "unknown")[:12])}
        issue = tracking(tracked, test)
        if issue is None:
            created = call([f"repos/{issues}/issues", "--input", "-"], new_issue(test, system, facts, today))
            tracked.append({**created, "body": created.get("body") or new_issue(test, system, facts, today)["body"]})
            print(f"filed {created['html_url']} for {test['name']}")
            lines.append(f"- filed {created['html_url']}: {label_of(test)}")
            continue
        number = issue["number"]
        comments = listing(call, f"repos/{issues}/issues/{number}/comments")
        lines.append(f"- {issues}#{number}: {label_of(test)}")
        marker = test.get("marker", facts["marker"])
        if any(marker in (item.get("body") or "") for item in [issue, *comments]):
            continue
        match = re.search(r"^- Expires: (\d{4}-\d\d-\d\d)", issue.get("body") or "", re.M)
        expired = bool(match) and date.fromisoformat(match.group(1)) < today
        call([f"repos/{issues}/issues/{number}/comments", "--input", "-"], {"body": comment(test, system, facts, expired)})
        print(f"added the run to {issues}#{number} for {test['name']}")
    summary(lines)


def summary(lines):
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as output:
            output.write("\n".join(lines) + "\n")


# The nightly report job.


def listing(call, path, key=None):
    """Every entry of a paged listing, up to PAGES pages; more is an error, not a cut."""
    items = []
    for page in range(1, PAGES + 1):
        data = call([f"{path}{'&' if '?' in path else '?'}per_page=100&page={page}"])
        batch = data[key] if key else data
        items.extend(batch)
        if len(batch) < 100:
            return items
    raise RuntimeError(f"{path} lists more than {PAGES * 100} entries")


def history_record(folder, data, suite, job_name, system, env):
    """Keep the checkout we actually tested, never GITHUB_SHA's PR head substitute."""
    done = subprocess.run(["git", "rev-parse", "HEAD"], capture_output=True, timeout=10, check=True)
    tested_sha = done.stdout.decode("ascii").strip()
    record = {
        "version": 1, "repository": env["GITHUB_REPOSITORY"], "run_id": int(env["GITHUB_RUN_ID"]),
        "attempt": int(env["GITHUB_RUN_ATTEMPT"]), "workflow_ref": env["GITHUB_WORKFLOW_REF"],
        "workflow_sha": env["GITHUB_WORKFLOW_SHA"], "tested_sha": tested_sha,
        "system": system, "suite": suite, "job_name": job_name, "runner_name": env["RUNNER_NAME"],
        "has_report": data is not None,
    }
    folder.mkdir(parents=True, exist_ok=True)
    # A reused local directory must not lend a missing run somebody else's pass.
    (folder / "record.json").unlink(missing_ok=True)
    (folder / "report.json").unlink(missing_ok=True)
    if data is not None:
        (folder / "report.json").write_bytes(data)
    (folder / "record.json").write_text(json.dumps(record), encoding="utf-8")


def artifact_bytes(args):
    """Download with gh's existing credentials, a byte cap and a process deadline.

    The reader stops at the cap, kills and reaps gh on every exit, and keeps
    stderr bounded on a separate reader so an API refusal cannot deadlock stdout.
    """
    gh_reads_logs()
    try:
        with subprocess.Popen(["gh", "api", "--allow-escape-sequences", *args],
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
            errors = []

            def read_errors():
                data = child.stderr.read(4097)
                errors.append(data)
                if len(data) > 4096:
                    child.kill()

            reader = threading.Thread(target=read_errors, daemon=True)
            timer = threading.Timer(45, child.kill)
            reader.start()
            timer.start()
            try:
                data = child.stdout.read(HISTORY_BYTES + 1)
                if len(data) > HISTORY_BYTES:
                    raise RuntimeError(f"artifact download exceeds {HISTORY_BYTES} bytes: {args[0]}")
                child.wait()
                reader.join()
                if len(errors[0]) > 4096:
                    raise RuntimeError(f"artifact download stderr exceeds 4096 bytes: {args[0]}")
                if child.returncode:
                    raise RuntimeError(f"artifact download failed or timed out: {args[0]}: "
                                       + clean(errors[0].decode("utf-8", "replace")))
                return data
            finally:
                timer.cancel()
                if child.poll() is None:
                    child.kill()
                child.wait()
                reader.join()
    except OSError as error:
        raise RuntimeError(f"gh artifact download could not run: {error}") from error


def history_archive(data):
    if len(data) > HISTORY_BYTES:
        raise RuntimeError("history archive exceeds the byte cap")
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        entries = archive.infolist()
        names = [item.filename for item in entries]
        if sorted(names) not in (["record.json"], ["record.json", "report.json"]):
            raise RuntimeError("history artifact must contain only record.json and its optional report.json")
        if sum(item.file_size for item in entries) > HISTORY_BYTES:
            raise RuntimeError("expanded history archive exceeds the byte cap")
        record = json.loads(archive.read("record.json"))
        report_data = json.loads(archive.read("report.json")) if "report.json" in names else None
    return record, report_data


def assertion_error(error):
    """Recognize the located expect diagnostic that Playwright 1.63 JSON retains.

    JSON drops matcherResult and expect steps. Its rendered message is the
    remaining positive signal, not a general exception classifier. Custom
    messages/matchers without this format stay unknown, as do generic errors.
    """
    if not isinstance(error, dict):
        return False
    location = error.get("location") or {}
    return (isinstance(location, dict) and bool(location.get("file"))
            and isinstance(location.get("line"), int) and location["line"] > 0
            and bool(re.match(r"^(?:Error: )?expect\([^\n]*\)(?:\.(?:not|resolves|rejects))*\.[A-Za-z]\w*\(",
                              plain(error.get("message", "")))))


def history_tests(data, suite):
    """Only supported assertions with explicit, complete outcomes prove a failure."""
    found = {}
    seen = 0

    def walk(node, trail):
        nonlocal seen
        for spec in node.get("specs", []):
            for test in spec.get("tests", []):
                seen += 1
                if seen > HISTORY_TESTS:
                    raise RuntimeError(f"history report exceeds {HISTORY_TESTS} tests")
                if (not spec.get("file") or not spec.get("title") or not isinstance(test.get("projectId"), str)
                        or not isinstance(test.get("projectName"), str) or test.get("expectedStatus") != "passed"):
                    continue
                titles = (*trail, spec["title"])
                key = (suite, spec["file"], titles, test["projectId"], test["projectName"])
                if key in found:
                    raise RuntimeError(f"ambiguous duplicate test identity: {spec['file']} {titles}")
                results = test.get("results", [])
                outcome = None
                if (test.get("status") == "expected" and len(results) == 1
                        and results[0].get("status") == "passed" and results[0].get("retry") == 0
                        and not results[0].get("error") and not results[0].get("errors")):
                    outcome = "pass"
                elif (test.get("status") == "unexpected" and len(results) >= 2
                      and all(result.get("status") in ("failed", "timedOut")
                              and result.get("retry") == retry
                              and assertion_error(result.get("error"))
                              and result.get("errors")
                              and all(assertion_error(error) for error in result["errors"])
                              for retry, result in enumerate(results))):
                    outcome = "fail"
                found[key] = {
                    "outcome": outcome, "file": f"{suite}/e2e/{spec['file']}", "line": spec.get("line"),
                    "name": " > ".join(titles), "project": test["projectName"],
                    "error": (results[0].get("error") or {}).get("message", "") if results else "",
                }
        for child in node.get("suites", []):
            walk(child, (*trail, child["title"]))

    for top in data.get("suites", []):
        walk(top, ())
    return found


def timestamp(value):
    return datetime.fromisoformat(value.replace("Z", "+00:00"))


def retry_history(env, call=gh, download=artifact_bytes, issues=ISSUE_REPOSITORY):
    """Read all bounded evidence before writing any issue. No cross-run inference."""
    repo, run, attempt = env["GITHUB_REPOSITORY"], int(env["GITHUB_RUN_ID"]), int(env["GITHUB_RUN_ATTEMPT"])
    if not 1 <= attempt <= HISTORY_ATTEMPTS:
        raise RuntimeError(f"retry history supports at most {HISTORY_ATTEMPTS} attempts; found {attempt}")
    if attempt == 1:
        print("first workflow attempt; no earlier job attempt to connect")
        return
    root = f"repos/{repo}/actions/runs/{run}"
    jobs, starts = {}, {}
    for number in range(1, attempt + 1):
        details = call([f"{root}/attempts/{number}"])
        if details["id"] != run or details["run_attempt"] != number:
            raise RuntimeError(f"wrong workflow attempt returned for {run}/{number}")
        starts[number] = timestamp(details["run_started_at"])
        jobs[number] = listing(call, f"{root}/attempts/{number}/jobs", "jobs")
    artifacts = [item for item in listing(call, f"{root}/artifacts", "artifacts")
                 if item["name"].startswith(HISTORY_PREFIX)]
    if len(artifacts) > HISTORY_ARTIFACTS:
        raise RuntimeError(f"retry history exceeds {HISTORY_ARTIFACTS} artifacts")
    evidence, notes, unique = [], [], set()
    for artifact in artifacts:
        if artifact.get("expired") or artifact["size_in_bytes"] > HISTORY_BYTES:
            raise RuntimeError(f"history artifact expired or too large: {artifact['name']}")
        try:
            record, data = history_archive(download([f"repos/{repo}/actions/artifacts/{artifact['id']}/zip"]))
        except (RuntimeError, ValueError, zipfile.BadZipFile) as error:
            raise RuntimeError(f"{artifact['name']}: {error}") from error
        number = record["attempt"]
        if (record["version"] != 1 or record["repository"] != repo or record["run_id"] != run
                or not isinstance(number, int) or number not in jobs
                or not re.fullmatch(r"[0-9a-f]{40}", record["tested_sha"])
                or not re.fullmatch(r"[0-9a-f]{40}", record["workflow_sha"])
                or record["workflow_ref"] != env["GITHUB_WORKFLOW_REF"]
                or record["workflow_sha"] != env["GITHUB_WORKFLOW_SHA"]
                or record["system"] not in ("Linux", "Windows", "macOS")
                or record["suite"] not in ("web", "desktop") or not record["job_name"] or not record["runner_name"]):
            raise RuntimeError(f"unsupported or missing history provenance: {artifact['name']}")
        matches = [job for job in jobs[number] if (job["name"] == record["job_name"]
                   or job["name"].endswith(" / " + record["job_name"]))
                   and job.get("runner_name") == record["runner_name"]
                   and job.get("run_attempt") == number and job.get("run_id") == run
                   and job.get("status") == "completed" and job.get("started_at")
                   and timestamp(job["started_at"]) >= starts[number]]
        if len(matches) != 1:
            raise RuntimeError(f"history job provenance is missing or ambiguous: {artifact['name']}")
        job = matches[0]
        identity = (number, job["id"])
        if identity in unique:
            raise RuntimeError(f"duplicate history report for job {job['id']} attempt {number}")
        unique.add(identity)
        if not record["has_report"] or data is None:
            notes.append(f"- Not measured: {job['html_url']} attempt {number} has no Playwright report.")
            continue
        if data.get("errors"):
            notes.append(f"- Not measured: {job['html_url']} has report-level errors.")
            continue
        suite_step = {"web": "End-to-end", "desktop": "Desktop app end-to-end"}[record["suite"]]
        suite_steps = [step for step in job.get("steps", []) if step["name"] == suite_step]
        outcome = job.get("conclusion")
        if len(suite_steps) != 1 or suite_steps[0].get("conclusion") != outcome or outcome not in ("success", "failure"):
            notes.append(f"- Not measured: {job['html_url']} has no completed test step matching its outcome.")
            continue
        tests = history_tests(data, record["suite"])
        if not tests or not any(test["outcome"] for test in tests.values()):
            notes.append(f"- Not measured: {job['html_url']} has no supported explicit test outcomes.")
        for test in tests.values():
            if test["outcome"] is None:
                notes.append(f"- Not measured: {job['html_url']} has an unsupported or ambiguous test outcome: "
                             f"{clean(test['name'])}.")
        evidence.append((record, job, tests))
    # A missing artifact is not a passing report. List it, including old runs
    # that predate this protocol; only explicit test outcomes below can pair.
    for number, rows in jobs.items():
        for job in rows:
            if re.search(r"(?:^| / )(?:web|desktop) e2e \S+ \d+/\d+$", job["name"]):
                if (job.get("started_at") and timestamp(job["started_at"]) >= starts[number]
                        and (number, job["id"]) not in unique):
                    notes.append(f"- Not measured: {job['html_url']} attempt {number} has no history artifact.")
    failures, flakes = {}, []
    for record, job, tests in sorted(evidence, key=lambda item: item[0]["attempt"]):
        for key, test in tests.items():
            identity = (record["tested_sha"], record["system"], record["workflow_ref"], record["workflow_sha"], key)
            if test["outcome"] == "fail" and job["conclusion"] == "failure":
                failures.setdefault(identity, (record, job, test))
            elif test["outcome"] == "pass" and job["conclusion"] == "success" and identity in failures:
                first, failed_job, failed_test = failures[identity]
                if first["attempt"] >= record["attempt"]:
                    continue
                # Stable across repeat reporting and later successful reruns:
                # one external effect for this original failure, per issue.
                test_id = hashlib.sha256(json.dumps(key).encode("utf-8")).hexdigest()
                marker = f"<!-- flaky-rerun:{run}:{failed_job['id']}:{first['attempt']}:{test_id} -->"
                duration = "not measured"
                original_duration = "not measured"
                if failed_job.get("completed_at"):
                    seconds = (timestamp(failed_job["completed_at"]) - timestamp(failed_job["started_at"])).total_seconds()
                    if seconds >= 0:
                        original_duration = f"{seconds:g} runner seconds"
                if job.get("completed_at"):
                    seconds = (timestamp(job["completed_at"]) - timestamp(job["started_at"])).total_seconds()
                    if seconds >= 0:
                        duration = f"{seconds:g} runner seconds for this newly executed passing job"
                base = f"{env['GITHUB_SERVER_URL']}/{repo}/actions/runs/{run}"
                history = (f"- Tested checkout: `{record['tested_sha']}`; project: `{test['project']}`.\n"
                           f"- Original failure: {failed_job['html_url']} ([attempt {first['attempt']}]({base}/attempts/{first['attempt']})).\n"
                           f"- Original failed job time: {original_duration}.\n"
                           f"- Later first-try pass: {job['html_url']} ([attempt {record['attempt']}]({base}/attempts/{record['attempt']})).\n"
                           f"- Additional runner time: {duration}; total added run cost not measured, not PR wall latency or billed cost.\n\n")
                flakes.append(({**failed_test, "marker": marker, "history": history, "tested_sha": record["tested_sha"]}, record["system"]))
                del failures[identity]
    summary(["### Job rerun test history", "", *notes, f"- {len(flakes)} test(s) failed then passed at the same tested checkout."])
    if len(flakes) > MAX_PER_RUN:
        print(f"::warning::{len(flakes)} cross-attempt flaky tests; filing the first {MAX_PER_RUN}")
    selected = flakes[:MAX_PER_RUN]
    for system in sorted({system for _, system in selected}):
        report([test for test, os_name in selected if os_name == system], system, env, call=call, issues=issues)


def lane_of(job_name):
    """A job's lane: its name without the shard, so a test is the same failure in whichever shard it ran."""
    return SHARD.sub("", job_name).replace(":", "-")


def canonical_key(key):
    """Resolve a moved suite's lane while retaining its test or step identity."""
    lane, separator, subject = key.partition(":")
    return LANE_MOVES.get(lane, lane) + separator + subject


def marker_text(text):
    return " ".join(text.split()).replace("--", "-")


def failure_marker(key):
    return f"<!-- {NIGHTLY_LABEL}:{key} -->"


def key_of(issue):
    match = re.search(rf"<!-- {NIGHTLY_LABEL}:(.+?) -->", issue.get("body") or "")
    return match.group(1) if match else None


def overflow_run(issue):
    match = re.search(r"<!-- nightly-overflow:(\d+) -->", issue.get("body") or "")
    return match.group(1) if match else None


def annotation_path(job):
    # The job's check run, named by the job rather than assumed from its id.
    return job["check_run_url"].split("api.github.com/", 1)[1] + "/annotations"


def unannotated_count(annotation):
    first = (annotation.get("message") or "").partition("\n")[0].strip()
    return int(first) if first.isdigit() else 1


def test_failure(job, lane, annotation):
    name, _, error = (annotation.get("message") or "").partition("\n")
    if annotation.get("title") == MEASUREMENT_TITLE:
        # Its candidates are every merged pull request, so it names no paths.
        return {
            "kind": "measurement", "lane": lane, "key": marker_text(f"{lane}:measurement {name}"), "job": job,
            "name": name, "error": error, "paths": None, "infra": False,
        }
    path = annotation.get("path")
    # A test with no file is annotated on GitHub's default path.
    file = None if path in (None, "", ".github") else path
    subject = f"{file} > {name}" if file else name
    return {
        "kind": "test", "lane": lane, "key": marker_text(f"{lane}:{subject}"), "job": job,
        "file": file, "line": annotation.get("start_line"), "name": name, "error": error,
        "paths": [file] if file else [], "infra": False,
    }


def log_excerpt(log):
    lines = [re.sub(r"^\d{4}-\d\d-\d\dT[\d:.]+Z ?", "", line) for line in log.splitlines()]
    end = next((index for index, line in enumerate(lines) if "##[error]" in line), len(lines) - 1)
    return "\n".join(lines[max(0, end - 12):end + 1])


def step_failure(job, lane, log, root):
    steps = job.get("steps") or []
    # A job that ran out of time cancels the step it was in.
    step = next((s for s in steps if s.get("conclusion") == "failure"), None) \
        or next((s for s in steps if s.get("conclusion") == "cancelled"), None)
    name = step["name"] if step else RUNNER_STEP
    return {
        "kind": "step", "lane": lane, "key": marker_text(f"{lane}:step {name}"), "job": job,
        "step": name, "error": log_excerpt(log), "paths": lane_paths(lane, root),
        "infra": bool(INFRA_STEP.fullmatch(name)),
    }


def called_workflow(text, job_name):
    """The workflow a job of `text` named `job_name` calls, if it calls one."""
    for block in re.split(r"\n  (?=[\w-]+:\n)", text):
        name = re.search(r"^    name: (.+)$", block, re.M)
        uses = re.search(r"^    uses: \./(\.github/workflows/[\w.-]+)$", block, re.M)
        if not (name and uses):
            continue
        pattern = ".*".join(re.escape(part) for part in re.split(r"\$\{\{.*?\}\}", name.group(1).strip()))
        if re.fullmatch(pattern, job_name):
            return uses.group(1)
    return None


def lane_paths(lane, root):
    """The workflows a lane runs through and the scripts they call: what a step failure's candidate touched."""
    files = [".github/workflows/nightly.yml"]
    for segment in lane.split(" / ")[:-1]:
        called = called_workflow((root / files[-1]).read_text(encoding="utf-8"), segment)
        if called is None:
            break
        files.append(called)
    scripts = {
        script for file in files
        for script in re.findall(r"scripts/[\w./-]+\.(?:sh|py|mjs|cjs|ps1)", (root / file).read_text(encoding="utf-8"))
    }
    return files + sorted(scripts)


def touches(filenames, paths):
    return any(name == path or name.startswith(path.rstrip("/") + "/") for name in filenames for path in paths)


class Nightly:
    """One nightly run's report: what it opens, comments and closes.

    `repo` holds the run, its jobs and the pull requests; `issues` holds the issues."""

    def __init__(self, repo, issues, run_id, attempt, lane_input, call, root, today):
        self.repo, self.issues, self.call, self.root, self.today = repo, issues, call, root, today
        self.run = call([f"repos/{repo}/actions/runs/{run_id}"])
        self.run_id = str(run_id)
        self.attempt = int(attempt or self.run["run_attempt"])
        self.lane_input = lane_input or ""
        self.marker = f"<!-- nightly-run:{self.run_id}:{self.attempt} -->"
        self.jobs_of = {}
        self.annotations_of = {}
        self.pr_files = {}

    def jobs(self, run_id, attempt):
        if (run_id, attempt) not in self.jobs_of:
            jobs = listing(self.call, f"repos/{self.repo}/actions/runs/{run_id}/attempts/{attempt}/jobs", "jobs")
            self.jobs_of[(run_id, attempt)] = [
                job for job in jobs if job.get("status") == "completed" and job["name"] not in REPORT_JOBS
                and not job["name"].startswith(CANARY_JOBS)
            ]
        return self.jobs_of[(run_id, attempt)]

    def annotations(self, job):
        if job["id"] not in self.annotations_of:
            self.annotations_of[job["id"]] = listing(self.call, annotation_path(job))
        return self.annotations_of[job["id"]]

    def green(self, jobs, lane):
        """Whether `lane` ran in `jobs` and every job of it passed."""
        mine = [job for job in jobs if canonical_key(lane_of(job["name"])) == canonical_key(lane)]
        return bool(mine) and all(job["conclusion"] == "success" for job in mine)

    def failures(self):
        """Each failure of this run once, in job order, and the count of failed tests no lane annotated."""
        found, unannotated = {}, 0
        for job in self.jobs(self.run_id, self.attempt):
            if job["conclusion"] not in ("failure", "timed_out"):
                continue
            lane = lane_of(job["name"])
            annotations = self.annotations(job)
            tests = [a for a in annotations if a.get("title") in (FAILED_TITLE, MEASUREMENT_TITLE)]
            left = sum(unannotated_count(a) for a in annotations if a.get("title") == UNANNOTATED_TITLE)
            unannotated += left
            if tests or left:
                items = [test_failure(job, lane, annotation) for annotation in tests]
            else:
                # The report step died or wrote nothing: the failure is still one.
                log = self.call([f"repos/{self.repo}/actions/jobs/{job['id']}/logs"], raw=True)
                items = [step_failure(job, lane, log, self.root)]
            for item in items:
                found.setdefault(item["key"], item)
        return list(found.values()), unannotated

    def last_green(self, lane):
        runs = self.call([
            f"repos/{self.repo}/actions/workflows/{self.run['workflow_id']}/runs"
            f"?branch=main&status=completed&per_page={GREEN_LOOKBACK_RUNS + 5}"
        ])["workflow_runs"]
        earlier = [
            run for run in runs
            if run["created_at"] < self.run["created_at"] and run["event"] in ("schedule", "workflow_dispatch")
        ][:GREEN_LOOKBACK_RUNS]
        for run in earlier:
            if self.green(self.jobs(str(run["id"]), run["run_attempt"]), lane):
                return run
        return None

    def candidates(self, green, paths):
        """Pull requests merged into main since `green` that touched `paths` (all of them for None), or None when the range is too long to read."""
        base, head = green["head_sha"], self.run["head_sha"]
        shas, total = set(), None
        for page in range(1, PAGES + 1):
            compare = self.call([f"repos/{self.repo}/compare/{base}...{head}?per_page=100&page={page}"])
            total = compare.get("total_commits", total)
            shas.update(commit["sha"] for commit in compare["commits"])
            if len(compare["commits"]) < 100:
                break
        if total is not None and len(shas) < total:
            return None
        merged = []
        for page in range(1, PAGES + 1):
            pulls = self.call([f"repos/{self.repo}/pulls?state=closed&base=main&sort=updated&direction=desc&per_page=100&page={page}"])
            merged += [pull for pull in pulls if pull.get("merge_commit_sha") in shas]
            # A pull request merged in the range was updated at its merge, after the green run.
            if len(pulls) < 100 or pulls[-1]["updated_at"] < green["created_at"]:
                break
        found = []
        for pull in sorted(merged, key=lambda pull: pull["number"]):
            number = pull["number"]
            if paths is None:
                found.append(number)
                continue
            if number not in self.pr_files:
                files = listing(self.call, f"repos/{self.repo}/pulls/{number}/files")
                self.pr_files[number] = [f["filename"] for f in files] + [f["previous_filename"] for f in files if f.get("previous_filename")]
            if touches(self.pr_files[number], paths):
                found.append(number)
        return found

    def subject(self, failure):
        if failure["kind"] == "measurement":
            return f"\"{failure['name']}\""
        if failure["kind"] == "test":
            where = f"{failure['file']}:{failure['line']}" if failure["file"] and failure["line"] else failure["file"]
            return f"`{where}` \"{failure['name']}\"" if where else f"`{failure['name']}`"
        return f"step \"{failure['step']}\""

    def new_issue(self, failure):
        run_url, sha = self.run["html_url"], self.run["head_sha"][:12]
        green = self.last_green(failure["lane"])
        if green is None:
            since = f"- Last green nightly of this lane: none in the last {GREEN_LOOKBACK_RUNS} nightly runs\n"
            candidates = "- Candidate pull requests: unknown without a green nightly to start from\n"
        else:
            since = f"- Last green nightly of this lane: {green['head_sha'][:12]} ({green['html_url']})\n"
            paths = failure["paths"]
            numbers = self.candidates(green, paths) if paths is None or paths else []
            if paths is None:
                touched = "any path, since a measurement moves with any change"
            else:
                touched = ", ".join(f"`{path}`" for path in paths[:6]) + (", ..." if len(paths) > 6 else "")
            if numbers is None:
                listed = f"unknown, more than {PAGES * 100} commits since then"
            else:
                listed = ", ".join(f"{self.repo}#{number}" for number in numbers) or "none"
            candidates = f"- Candidate pull requests (merged since then, touching {touched or 'nothing named'}): {listed}\n"
        label = {"test": "Test", "measurement": "Measurement"}.get(failure["kind"])
        what = f"- {label}: {self.subject(failure)}\n" if label else f"- Step: \"{failure['step']}\"\n"
        # The lane is in the title: the same test failing on two systems is two issues, told apart in a list.
        title = f"Nightly failure ({failure['lane']}): " + (failure["step"] if failure["kind"] == "step" else failure["name"])
        labels = [NIGHTLY_LABEL] + ([INFRA_LABEL] if failure["infra"] else [])
        return {
            "title": title[:200],
            "labels": labels,
            "body": (
                f"{failure_marker(failure['key'])}\n{self.marker}\n"
                f"Nightly CI failed in the `{failure['lane']}` lane.\n\n"
                f"{what}- Lane: `{failure['lane']}` on {', '.join(failure['job'].get('labels') or ['an unnamed runner'])}\n"
                f"- Run: {run_url} (attempt {self.attempt}), job {failure['job']['html_url']}\n"
                f"- Commit: {sha}\n{since}{candidates}"
                f"- Expires: {(self.today + timedelta(days=NIGHTLY_EXPIRY_DAYS)).isoformat()}\n\n"
                f"```\n{clean(failure['error'])}\n```\n\n"
                "Fix the cause or revert the candidate pull request; a longer timeout, more retries or a skip does not end this issue. "
                "Each nightly that fails here again adds a comment, and the first scheduled nightly on main that passes this lane closes it.\n"
            ),
        }

    def recurrence(self, failure):
        return {"body": (
            f"{self.marker}\nFailed again at {self.run['head_sha'][:12]}: {self.run['html_url']} (attempt {self.attempt}).\n\n"
            f"```\n{clean(failure['error'])}\n```"
        )}

    def overflow_issue(self, failures, unannotated):
        lines = [f"- `{failure['lane']}`: {self.subject(failure)}" for failure in failures]
        if unannotated:
            lines.append(f"- {unannotated} failed test(s) a lane had no annotation room for; read the failed jobs")
        count = len(failures) + unannotated
        return {
            "title": f"nightly: {count} more failures in run {self.run_id}",
            "labels": [NIGHTLY_LABEL],
            "body": (
                f"<!-- nightly-overflow:{self.run_id} -->\n{self.marker}\n"
                f"Nightly run {self.run['html_url']} (commit {self.run['head_sha'][:12]}) failed more than "
                f"{NEW_ISSUES_PER_RUN} ways at once, which is usually one broken environment. These were not filed one by one:\n\n"
                + "\n".join(lines)
                + "\n\nThe next scheduled nightly files whichever still fail and closes this issue.\n"
            ),
        }

    def commented(self, issue):
        if self.marker in (issue.get("body") or ""):
            return True
        comments = listing(self.call, f"repos/{self.issues}/issues/{issue['number']}/comments")
        return any(self.marker in (item.get("body") or "") for item in comments)

    def plan(self):
        """What this run writes, as (action, issue number or None, payload), without writing it."""
        if self.run.get("head_branch") != "main":
            return []
        issues = [
            issue for issue in listing(self.call, f"repos/{self.issues}/issues?labels={NIGHTLY_LABEL}&state=open")
            if "pull_request" not in issue
        ]
        open_by_key = {canonical_key(key_of(issue)): issue for issue in issues if key_of(issue)}
        failures, unannotated = self.failures()
        actions, opened, over = [], 0, []
        for failure in failures:
            issue = open_by_key.get(canonical_key(failure["key"]))
            if issue is not None:
                if not self.commented(issue):
                    actions.append(("comment", issue["number"], self.recurrence(failure)))
            elif opened < NEW_ISSUES_PER_RUN:
                actions.append(("open", None, self.new_issue(failure)))
                opened += 1
            else:
                over.append(failure)
        if over or unannotated:
            mine = next((issue for issue in issues if overflow_run(issue) == self.run_id), None)
            if mine is None:
                actions.append(("open", None, self.overflow_issue(over, unannotated)))
        scheduled = self.run["event"] == "schedule"
        by_hand = self.run["event"] == "workflow_dispatch" and self.lane_input in ("", "all")
        if scheduled or by_hand:
            jobs = self.jobs(self.run_id, self.attempt)
            passed = {"body": f"Passed at {self.run['head_sha'][:12]}: {self.run['html_url']}"}
            for issue in issues:
                key, earlier = key_of(issue), overflow_run(issue)
                if key and self.green(jobs, key.split(":", 1)[0]):
                    actions.append(("close", issue["number"], passed))
                elif earlier and earlier != self.run_id:
                    actions.append(("close", issue["number"], {"body": f"Run {self.run['html_url']} files its own failures."}))
        return actions

    def apply(self, actions):
        lines = ["### Nightly failures", ""]
        for action, number, payload in actions:
            if action == "open":
                created = self.call([f"repos/{self.issues}/issues", "--input", "-"], payload)
                lines.append(f"- opened {created['html_url']}: {payload['title']}")
            elif action == "comment":
                self.call([f"repos/{self.issues}/issues/{number}/comments", "--input", "-"], payload)
                lines.append(f"- commented on {self.issues}#{number}")
            else:
                self.call([f"repos/{self.issues}/issues/{number}/comments", "--input", "-"], payload)
                self.call([f"repos/{self.issues}/issues/{number}", "-X", "PATCH", "--input", "-"], {"state": "closed", "state_reason": "completed"})
                lines.append(f"- closed {self.issues}#{number}")
        for line in lines[2:]:
            print(line[2:])
        summary(lines if actions else lines + ["Nothing to write."])


def describe(actions, issues):
    """The plan as text, for a dry run."""
    if not actions:
        return "nothing to write"
    out = []
    for action, number, payload in actions:
        if action == "open":
            out.append(f"would open [{', '.join(payload['labels'])}] {payload['title']}")
            out.extend("    " + line for line in payload["body"].splitlines())
        else:
            out.append(f"would {action} {issues}#{number}")
            out.extend("    " + line for line in payload["body"].splitlines())
    return "\n".join(out)


def nightly(args, env, call=gh):
    repo = args.runs_repo or env["GITHUB_REPOSITORY"]
    run = args.run or env["GITHUB_RUN_ID"]
    attempt = args.attempt or (None if args.run else env.get("GITHUB_RUN_ATTEMPT"))
    if not args.dry_run and env.get("GITHUB_REF") != "refs/heads/main":
        print("not a run of main; the nightly report writes nothing")
        return 0
    report_run = Nightly(repo, args.issues_repo, run, attempt, args.lane_input, call, Path(__file__).resolve().parents[1], date.today())
    actions = report_run.plan()
    if args.dry_run:
        print(describe(actions, args.issues_repo))
        return 0
    report_run.apply(actions)
    return 0


def measurement(path):
    """Annotates each check a performance lane's record failed; a run that wrote no record has its failed step instead."""
    if not path.is_file():
        print("no record; nothing to annotate")
        return 0
    failures = json.loads(path.read_text(encoding="utf-8"))["failures"]
    annotate([{"file": None, "line": None, "name": f["name"], "error": f["error"]} for f in failures], title=MEASUREMENT_TITLE)
    print(f"{len(failures)} failed measurement(s)" if failures else "no failed measurement")
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--suite", choices=("web", "desktop", "rust"))
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--playwright", type=Path, help="a Playwright JSON report")
    source.add_argument("--junit", type=Path, nargs="+", help="JUnit reports: cargo-nextest's for the rust suite (a lane writes one per nextest run), Vitest's for web or desktop")
    source.add_argument("--measurement", type=Path, help="a performance lane's record, whose failures are annotated")
    parser.add_argument("--system", default=os.environ.get("RUNNER_OS", "unknown"))
    parser.add_argument("--history-record", type=Path, help="keep this job's checkout provenance and Playwright JSON")
    parser.add_argument("--job-name", help="the reusable job's displayed name, including its lane and shard")
    parser.add_argument("--retry-history", action="store_true", help="connect explicit same-checkout failures and passes across this run's job attempts")
    parser.add_argument("--nightly", action="store_true", help="the nightly report job: file, comment on and close nightly-failure issues (needs gh 2.97 or newer)")
    parser.add_argument("--runs-repo", help="OWNER/REPO whose run is reported (default: GITHUB_REPOSITORY)")
    parser.add_argument("--issues-repo", default=ISSUE_REPOSITORY, help=f"OWNER/REPO the issues live in (default: {ISSUE_REPOSITORY})")
    parser.add_argument("--run", help="the nightly run to report (default: this run)")
    parser.add_argument("--attempt", help="its attempt (default: this attempt, or the run's latest)")
    parser.add_argument("--lane-input", default="", help="the hand run's lane input; empty for the schedule")
    parser.add_argument("--dry-run", action="store_true", help="print what the nightly report would write, and write nothing")
    args = parser.parse_args(argv)
    if args.retry_history:
        try:
            retry_history(os.environ, issues=args.issues_repo)
        except (RuntimeError, KeyError, ValueError, TypeError, zipfile.BadZipFile) as error:
            print(f"::warning::job rerun test history was not reported: {error}")
            summary(["### Job rerun test history not reported", "", str(error)])
            return 1
        return 0
    if args.nightly:
        try:
            return nightly(args, os.environ)
        except RuntimeError as error:
            # A GitHub or gh failure is the job's red, said in one line.
            print(f"nightly report: {error}", file=sys.stderr)
            return 1
    if args.measurement:
        return measurement(args.measurement)
    if not args.suite or not (args.playwright or args.junit):
        parser.error("a lane's report needs --suite and --playwright or --junit")
    history_error = False
    if args.history_record:
        if not args.playwright or args.suite == "rust" or not args.job_name:
            parser.error("--history-record needs a Playwright suite and --job-name")
    report_bytes = None
    if args.playwright and args.playwright.is_file():
        try:
            with args.playwright.open("rb") as report_file:
                report_bytes = report_file.read(HISTORY_BYTES + 1)
            if len(report_bytes) > HISTORY_BYTES:
                raise RuntimeError(f"Playwright report exceeds {HISTORY_BYTES} bytes")
            report_data = json.loads(report_bytes)
        except (RuntimeError, ValueError, OSError) as error:
            print(f"::warning::could not read Playwright report: {error}")
            summary(["### Playwright report not measured", "", str(error)])
            # Do not upload a previous local record after rejecting this input.
            if args.history_record:
                try:
                    (args.history_record / "record.json").unlink(missing_ok=True)
                    (args.history_record / "report.json").unlink(missing_ok=True)
                except OSError as cleanup_error:
                    print(f"::warning::could not remove stale job test history: {cleanup_error}")
            return 1
    if args.history_record:
        try:
            history_record(args.history_record, report_bytes, args.suite, args.job_name, args.system, os.environ)
        except (RuntimeError, KeyError, ValueError, OSError, subprocess.SubprocessError) as error:
            print(f"::warning::could not preserve job test history: {error}")
            history_error = True
    paths = ([args.playwright] if report_bytes is not None else []) if args.playwright else [
        path for path in args.junit if path.is_file()]
    if not paths:
        print("no report; nothing to file")
        return int(history_error)
    if args.playwright:
        tests, failed = playwright_flaky(report_data, args.suite), playwright_failed(report_data, args.suite)
    else:
        roots = [ET.parse(path).getroot() for path in paths]
        tests = [test for root in roots for test in nextest_flaky(root)]
        failed = [test for root in roots for test in junit_failed(root, args.suite)]
    annotate(failed)
    if not tests:
        print("no flaky test in this run")
    elif os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
            output.write("flaky=true\n")
    if on_main(os.environ):
        tests += main_failures(failed, args.suite)
    if not tests:
        return int(history_error)
    try:
        report(tests, args.system, os.environ, issues=args.issues_repo)
    except (RuntimeError, KeyError, ValueError) as error:
        # The lane's own result stands, so the unfiled tests go where a reader
        # of the run sees them: the annotation and the job summary.
        print(f"::warning::the flaky report failed, so {len(tests)} test(s) are not filed: {error}")
        summary(["### Flaky tests that were not filed", "", f"Filing failed: {error}", ""]
                + [f"- {label_of(test)} ({args.system})" for test in tests])
        return 1
    return int(history_error)


if __name__ == "__main__":
    # A test name can hold any character (⌘D splits ...) and the Actions log
    # reads UTF-8, but a Windows runner writes stdout as cp1252: printing
    # the name of an issue just filed raised, and the run was told nothing was filed.
    sys.stdout.reconfigure(encoding="utf-8")
    sys.exit(main())
