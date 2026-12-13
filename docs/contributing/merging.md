# Starting work, merging into main and releases

- Code: `scripts/merge-order.py`, `scripts/pull_requests.py`, `scripts/ci-watch.py`, `.claude/skills/merge-green/SKILL.md`, `.github/workflows/pr.yml`, `.github/workflows/release.yml`
- Index: [CONTRIBUTING.md](../../CONTRIBUTING.md)

## Planning a mission

Use the scope and gates in `hide mission help`.
In the plan, say who merges each pull request and when the operator first has enough information to make each decision.
Ask for that decision then, while unrelated work continues.
For example, show the screen when it is ready to judge and flag a later change to what the operator saw.
Leave a deployment, install or coordinated device update outside a merge approval unless separately authorized.

- For `pr` scope or an `operator_merge` node, report readiness and leave the merge to the operator.
- For an approved `merge` scope, the lead follows [Merging into main](#merging-into-main) as soon as the required reviews, verification, human gates and branch rules allow it, without a second routine permission prompt.
  A changed head needs its own evidence.
  Stop for unresolved decisions or a new risk outside the approval.

For each dependency, say what becomes safe to do when it clears.
Start independent work on main.
Where two changes in the same mission share a settled contract, put its test on a finish line of the earlier change and depend on that line (for example `core:c1`) to start the later one on its branch.
Check that the contract is actually available before starting, especially if a line was skipped or reopened.
If it changes, recheck the dependent work against the new version before landing either change.
Keep a real merge prerequisite, including one in another mission, when the later change needs the integrated result.
Do independent preparation during that wait without opening extra nodes solely to keep workers busy.

Name one person or session for each pull request to [watch CI](pull-requests.md#waiting-for-ci) and start diagnosis on the first failure.
In the existing mission record, keep the times of the start, pull request, first failure and response if any, human request and decision if any, readiness and merge.
Record which commit the evidence covers and what is still pending.
For example, a screen can be ready for a decision while its repeat run is still pending.
The decision can clear the human step only.

## Starting work beside open pull requests

Where work starts is decided twice: before it has code, and after its first push, from the conflicts git computes.
Of the 100 pull requests opened from 2026-10-14 13:06 KST, one that was already green conflicted with a pull request merged before it, merged main and waited for `verify` again 14 times, 1,602 minutes in all, and 46 of their 215 `verify` runs (21%) ran on a merge of main into the branch (read from the pull requests' commits and `verify` runs, with `git merge-tree` run again on the two parents of each merge of main).
A stack lets the later of two conflicting pull requests resolve the conflict once, on top of the earlier one, while both are still open.

1. Before there is code, start on an open pull request's branch only when the work needs what it adds: its API, state, schema or contract.
   Open the pull request with `--base <that branch>`.
   Work that only might overlap an open pull request starts from main, like work that does not: most pull requests touch `docs/UI_BEHAVIOR.md` or `docs/ARCHITECTURE.md`, so stacking on a guessed overlap would put nearly every pull request in one line.
2. After the first push, as a draft pull request or a branch, run `python3 scripts/merge-order.py <number>`, or `--branch <name>` before there is a pull request.
   It merges the branch and every open pull request with main in memory (`git merge-tree`) and those results with each other, so a conflict it reports is the one the branch would meet once the other merged.
   Act on its `Do:` line and nothing else; `Stay as you are` is the usual answer.
   No conflict, or one only in documents and design files (`*.md`, `*.pen`, `site/`), leaves the branch where it is; a documents-only conflict is resolved once, by merging main right before the merge.
   A conflict in code goes to step 3.
3. For a code conflict with an open pull request A, the script's `Do:` line says which of these applies:
   - A turned green first: change the base to A's branch and merge A's branch in (`gh pr edit <number> --base <A's branch>`, then `git merge origin/<A's branch>`), merging rather than rebasing, so the conflict is resolved once and `verify` runs once on the result.
   - The branch turned green first: it stays below, and A stacks on it when A turns green.
   - A is risky: nothing stacks on a pull request that changes `Cargo.lock`, `contracts/`, `hide-node-link`'s `PROTOCOL_VERSION` or a workflow under `.github/workflows/`, because it plans every lane or changes what every other change builds against, and its failure would hold every layer above it. Merge main once after A merges.
   - A's stack already has three layers: nothing more stacks on it, because a change to a layer runs `verify` again on every layer above; run the script again after its bottom layer merges. Three is a starting value, not a measured one.

In a stack, an upper layer merges only the layer directly below it, never main, and the bottom layer alone merges main.
That keeps each layer's diff to its own change and resolves each conflict once, at the layer where it starts.
Maintainer skill wrappers may automate these steps; the public commands here remain the authority.

## Merging into main

`main` accepts pull-request merges, and the `verify` check has to pass; this repository currently uses merge commits, and there is no way around branch protection, including for maintainers.
A pull request goes into main through GitHub's merge queue once the latest `verify` run on its head passed.
It does not have to contain the latest main, and branch protection does not ask it to.
Requiring that sends every other green pull request back through a full `verify` and the runner queue on each merge: the 40 pull requests merged in the 24 hours to 2026-10-08 10:40 KST waited a median 29 minutes from their first green `verify` to their merge (read from the runs' and pull requests' timestamps), one was brought up to date five times and waited 264 minutes, and a pull request with nothing ahead of it merged two to seven minutes after its run.

Adding a pull request to the queue is the merge: `gh pr merge <number> --match-head-commit <head>`, with no merge method, since the queue merges with a merge commit.
GitHub refuses it when the branch moved after you read its head, or when its `verify` has not passed.
The queue builds a group commit of main, every pull request queued ahead and this one, and runs `verify` on it, which for a group plans only the checks where two changes that each passed fail together without a conflict: the structural checks of `policy`, and `merge check rust` and `merge check web`, the web and desktop typecheck, the e2e test size budgets, `cargo fmt` and Clippy (`scripts/ci-plan.py`, MERGE_GROUP_LANES).
On 2026-10-05 one pull request removed an export another one imported, both had passed, and main's typecheck failed until a third pull request fixed it.
It builds up to five groups at once, each on the one ahead, and merges a group when it and every group ahead passed; one that fails leaves the queue, and the groups behind it are built again without it.
A failure there says what to do: merge main into the branch, fix it, let `verify` run again on the push, and add it again.
When that push changes nothing a lane reads beyond what the last green run checked, and main changed none of the pull request's files a lane reads since, `verify` reuses that run and runs `policy` alone ([docs/TESTING.md](../../docs/TESTING.md#which-lanes-a-pull-request-runs)).
A pull request that finishes an issue gets the `Closes #N` line before it goes in: Hide and GitHub relate a pull request to an issue only through that line, and one that finishes none goes in as it is.

The queue is the ruleset `main merge queue` (merge commits, all groups green, up to five built and five merged at once, a 30-minute check timeout).
The repository allows auto-merge because `gh pr merge` adds a pull request to a queue through GitHub's auto-merge request; with it off, the command fails with "Auto merge is not allowed for this repository" and adds nothing.
It was first turned on 2026-10-05 with every lane on each group and turned off the next day: with the organization's 20 concurrent jobs then, a pull request waited a median 47.6 minutes from ready to merged, of which 12.6 were its own runs.
In its place a script ran the same checks as a group runs now on the lead's Mac, one at a time under a shared lock, about five minutes each.
The organization's plan now runs 60 jobs at once; from 2026-11-02 to 2026-11-05 a Linux or Windows job waited a median of no time and 0.8 minutes at the 90th percentile, and a green pull request waited a median 11 and a 90th-percentile 70 minutes for the lead to merge it.
A trial on 2026-11-05 merged one queued pull request 5 minutes 20 seconds after it was added, refused one of three added together for importing a value one merged ahead had removed, and merged the other two 7 minutes 15 seconds after they were added.

The check does not prove a behavior that only the two changes together break, which only the unit and end-to-end suites would see.
Main's push run is the net for that: a push to main plans every lane, and in a burst of merges GitHub keeps one pending run, which checks the merges' combined state.
Whoever merges uses the `ship` skill and watches the first completed push run that contains the merge.

### Which green pull request merges first

Only the reviewer merges, so one person keeps the order.
Before a merge, the lead only, and this includes a merge `/ship` is about to make: run `python3 scripts/merge-order.py` with no argument first and add the green pull requests to the merge queue in the order it prints (`gh pr merge <number> --match-head-commit <head>`); a delegated session never merges.
[`.claude/skills/merge-green/SKILL.md`](../../.claude/skills/merge-green/SKILL.md) is that procedure step by step, for any agent runtime: the queue checks each one on main with the ones ahead of it and merges it, without asking the operator again, and the merged branch's worktree is removed.
When more than one pull request is green, `python3 scripts/merge-order.py` lists the ones that may merge now, in this order:

1. The one whose merge breaks the fewest open pull requests: it counts the green and running pull requests that would then conflict in code, and leaves out a red one, which has to push again anyway.
2. A pull request that conflicts with one already green goes after it: one that is not green yet is not on the list, and of two green ones that break as many, the one green longer goes first.
   7 of the 14 waits counted under [Starting work beside open pull requests](#starting-work-beside-open-pull-requests) came from merging a pull request that conflicted with one already green.
3. Of two that break as many, the more important work goes first, which only the reviewer can weigh; the script then puts the stack with more green layers first.
4. A pull request that breaks many goes last, and merges main once.

A stack merges from the bottom: the queue takes only a pull request into main, and when a layer merges GitHub moves the next layer's base to main, because the repository deletes a merged branch (it did so for #1246 on 2026-10-16).
Add the layers one after another as far as they are green, the next one once the layer below has merged, without waiting for the whole stack.
Each merge changes the counts, so run the script again before adding the next one.

### When main's push run fails

When main's push run fails, merge nothing else until main is green again, except the change that makes it green, or any change while only macOS jobs or only Windows jobs failed (below).
Revert the merge the failure points to in a pull request of its own (`git revert -m 1 <merge commit>`), then land the change again from the latest main in a new pull request; fix forward instead only when the fix is smaller than the revert and ready now.

A main push run that fails only in macOS jobs, or only in Windows jobs, does not stop merges.
Pull requests run no macOS job unless they change a macOS path (operator decision 2026-11-01), and a Windows job only for a Windows path that job proves (operator decision 2026-11-21); [docs/TESTING.md](../../docs/TESTING.md#where-the-macos-runners-went) and [Where the Windows runners went](../../docs/TESTING.md#where-the-windows-runners-went) own the paths and the measurements behind them.
So main's push run and the nightly are where a macOS-only or a Windows-only break first shows, and the operator accepted that it does.
The failed jobs must all be jobs of one of those systems and checks that only aggregate their results: for macOS, `desktop e2e`, `os contract (macOS)`, or a `(macos)` leg of `vt`, `omp SDK` or `package`; for Windows, `windows check`, `windows e2e`, `windows desktop`, `windows wsl`, `agy contract (windows)`, or a `(windows)` leg of `relay protocol`, `os contract`, `vt`, `holder restart`, `omp SDK`, `agent journey`, `agent CLIs` or `package`.
A Linux job failing in the same run keeps the freeze, and so does a run where both macOS and Windows jobs failed.
Whoever merges records the failed run and opens a development issue for it (`gh issue create --repo with-hide/hide --label development`), and the fix, a revert or a forward fix as above, lands before the next release.
Windows and macOS checks keep running on main, and their failures remain failures for the owner to resolve.

Before a stable or preview release, the exact tagged commit's full push/main `verify` must pass, Windows and macOS included, and all [release gates](#releases) must pass.
Neither rule grants a release waiver: `.github/workflows/release.yml`'s `main-verified` job waits for the tagged commit's own `verify` push run on main, which plans every Windows and macOS job, and refuses the release unless it passed.

A pull request already in the queue when main's push run fails still merges when its group passes; while merges are stopped, add none, and take one that should wait out with Remove from queue on its pull request page.

## Releases

Official app releases are prepared and published by a private workflow from a reviewed commit already on public `main`.
Pushing a tag by hand does not start official publication; the former public `release.yml` publisher is disabled.
Signing credentials and the maintainer's publication procedure are managed outside this public repository.
Existing releases and downloads remain available.

The public [unsigned release candidate](../../docs/BUILD.md#unsigned-release-candidates) prepares Linux and Windows packages, the two Linux device helpers the Mac app's device bundles are made from and the Mac app's release binaries, compiled on the operator's Mac mini ([The candidate's Mac build](../../docs/BUILD.md#the-candidates-mac-build)), and runs the agent journey's CI lanes on an exact main source.
It may start while that source's own `verify` push run is still running, and waits for one still pending behind another main run to start, so the publish, not the candidate, requires that run to have passed.
It creates no tag or Release, and produces its candidate receipt, which records the helpers' and the Mac binaries' digests, only after its packages, helpers and Mac binaries pass; the run succeeds only when its journey passes too, and a journey-only failure is retried with **Re-run failed jobs**.
Its first job, `nightly is green` (`scripts/check-nightly-green.py`), stops it when the newest scheduled nightly on main failed or a `nightly-failure` or `agent-canary` issue other than the "Agent CLI support record" is open ([docs/TESTING.md](../../docs/TESTING.md#nightly-failures)): the release goes out with what the safety nets found fixed, not with it unread.
An urgent release that cannot wait names why in the `allow_red_nightly` input; the job prints that reason beside each red item and goes on, and an empty reason is none.
It runs the Linux/macOS stand-ins, the Windows form checks and the fake-model checks on all three systems, and signs no agent in: since 2026-10-27, by the operator's decision, a real login is measured only on macOS, by the daily real-login journey on the Mac mini's journey account, because what only a login proves (the provider's sign-in, quota and billed usage) is the provider's, not Hide's code.
Public CI keeps the source, installation and update checks; official macOS signing and final publication run privately.

An official release requires:

- The candidate's phone job uploads that source's bundle to `app.withhide.dev` and confirms the retained protocol union, exact production bytes and CSP before desktop preparation ([the hosted phone release](../../docs/BUILD.md#the-hosted-phone-release)).
  A missing deployment secret or a failed upload stops the candidate; only main CI deploys the phone site, and older protocol folders remain available.
- The source commit's own `verify` push run on main passed, including its full Rust, web, desktop and package lanes; the publish checks this run, which the candidate's receipt names.
- The [agent journey](../../docs/VERIFICATION.md#agent-journey) ran on the source in the public candidate's stand-in and fake-model CI lanes, and with every agent signed in on the Mac mini's journey account, which runs it daily on main ([The daily real-login journey](../../docs/VERIFICATION.md#the-daily-real-login-journey)): a release reads that run's newest record and runs it once more on the source, and that run is a release's only evidence of a real login.
  A failed signed-in cell stops the release unless the operator explicitly approves and records that exception for this version; every unmeasured cell and its reason, and every agent recorded as `login needed`, `usage limit` or `update needed`, is shown in the version approval.
  The public candidate and the source's main `verify` run must succeed; operator approval cannot bypass either failed CI gate.
  Stand-ins and fake models do not prove a provider or a login.
- The candidate's Linux and Windows installers pass their installation, packaged-app and local-feed update checks.
  The official macOS app and dmg pass Developer ID signing, notarization, mounting and isolated packaged-app checks, including the app expanded from its update zip.
  Those macOS checks do not measure an installed app replacing itself through its updater.
- The [release asset gate](../../docs/BUILD.md#release-asset-gate) accepts exactly twenty files, a device kit for every platform of `contracts/device-kits.json` among them, and their matching checksums and update digests; until with-hide/hide-private#501 N3 (release-kits) makes the macOS and Windows kits, it refuses every release.
- The operator approves that version after reviewing the evidence and its limits.

The publisher creates the public source tag and adds the verified files to its matching draft without deleting or overwriting assets.
A stable `vX.Y.Z` becomes the latest release, which withhide.dev's download links follow; `vX.Y.Z-rc.N` is a pre-release those links ignore.
Official publication requires immutable releases to be enabled.
A published release is final: a fault the gates missed is fixed by the next version.
The Windows and Linux packages are unsigned, and [docs/INSTALL.md](../../docs/INSTALL.md) gives the SmartScreen and sandbox steps.
`package.yml` also runs as `pr.yml`'s `package` lane on a pull request that changes what goes into a package (`PACKAGE_PATHS` in `scripts/ci-plan.py`: `desktop/scripts/`, `desktop/package.json`, `desktop/resources/`, the ConPTY pin and its fetch script, `verify-cargo.sh`, `verify-web.sh` and `toolchain-env.sh`, `hided/build.rs`, which embeds the web shell, `hided/src/cli.rs`, `hide-kit/` and `hide-agent-hooks/`, and the package and release workflows).
There it also builds the macOS archive and runs the packaged app's own specs on it, keeps the packages for a week as the run's artifacts, and `verify` requires it like any planned lane.
