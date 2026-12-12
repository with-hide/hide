// The sidebar's PR list and the pull request decision card on an isolated
// engine and hided (PRD work-tab-pr-lens; PRD sidebar-task-lens
// B26-B37; PRD lane-two-columns B35, B38, B41): a
// Git project whose pull requests a fake `gh` answers and records every write
// of, so nothing reaches GitHub. The list groups by whose move it is with a
// reason line per row (B6, B8, B24); a row opens the card in the lane's 보기
// slot, never as a Files tab (B27, B50); Merge asks once and goes out
// conditioned on the head commit the card showed (B37); a pull request that
// moved after the card was drawn is refused and the card says so (B37);
// Update branch reaches a behind pull request. Light and Dark captures land in
// HIDE_E2E_SCREENSHOT_DIR.

import { expect, test, type Locator, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { initGithubRepository } from "./github-remote";
import { focusTab, newTab, openProject, openWorktree, withControl, type OpenedProject } from "./daemon-actions";
import { startEngine } from "./engine-fixture";
import { setAgentState, startAgentInProject } from "./fixture-agents";
import { startHided } from "./hided-fixture";
import { fakeGh, git, head, holdReads, moveHead, releaseReads, skewCardHead, writes, type ExtraQuery } from "./work-prs-fixture";
import { chord } from "./chords";
import { chooseTheme, countSent, hideExplorer, registerFolder, screenshot, showExplorer, showProjectRow, showSidebarPrs, showTool } from "./wire";

test.describe.configure({ timeout: 180_000 });

/**
 * A project on a private engine and hided with the fake `gh`, the sidebar on
 * its PR list; `agentOn` starts a working agent in a worktree of that branch.
 */
async function openWork(page: Page, fn: (stack: { gh: { bin: string; state: string }; work: Locator; sent: Map<string, number>; last: Map<string, Record<string, unknown>>; daemon: { origin: string; token: string; home: string }; project: OpenedProject }) => Promise<void>, options: { failing?: ExtraQuery[]; teamAsk?: boolean; agentOn?: string } = {}): Promise<void> {
  await page.setViewportSize({ width: 1600, height: 1000 });
  const engine = await startEngine();
  let daemon: Awaited<ReturnType<typeof startHided>> | null = null;
  try {
    const repo = path.join(engine.root, "repo");
    const origin = path.join(engine.root, "origin.git");
    fs.mkdirSync(repo);
    git(engine.root, ["init", "--bare", origin]);
    initGithubRepository(repo);
    fs.writeFileSync(path.join(repo, "README.md"), "# repo\n");
    git(repo, ["add", "README.md"]);
    git(repo, ["commit", "-m", "initial"]);
    git(repo, ["remote", "add", "origin", origin]);
    git(repo, ["push", "-q", "origin", "main"]);
    git(repo, ["remote", "set-head", "origin", "main"]);
    const worktree = path.join(engine.root, "repo-agent");
    if (options.agentOn) git(repo, ["worktree", "add", "-q", "-b", options.agentOn, worktree]);

    const gh = fakeGh(engine.root, options);
    daemon = await startHided(engine, "work-prs", undefined, { PATH: `${gh.bin}${path.delimiter}${engine.fixturePath}` });
    const project = await withControl(daemon, (control) => openProject(control, repo, "repo"));
    const last = new Map<string, Record<string, unknown>>();
    const sent = countSent(page, last);
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    // The repository's own row opens its main checkout, whose row is drawn only while it holds an agent or the focus.
    await (await showProjectRow(page, page.locator("[data-project]", { hasText: "repo" }).locator("[data-project-row]"))).click({ position: { x: 12, y: 8 } });
    await chooseTheme(page, "light");
    if (options.agentOn) {
      // A working agent in the worktree of that branch. The core lists a repository's worktrees once the
      // project is in front, so this waits for the page to open it.
      const live = daemon;
      await withControl(live, async (control) => {
        // The session's transcript names the worktree, which is how the core ties the agent to that branch's pull request.
        const agent = await startAgentInProject(engine, live, await openWorktree(control, worktree), { task: "Clean branch work", cwd: worktree });
        await setAgentState(live, agent.pane, "working");
        // The PR list names the agents the last GitHub read found, so the operator's Check again reads it anew with the agent there.
        control.send("github_request", { workspace_id: project.workspace, refresh: true });
      });
    }
    await showSidebarPrs(page);
    const work = page.locator("[data-sidebar-prs]");
    await expect(work.locator("[data-pr-group]").first()).toBeVisible({ timeout: 30_000 });
    await fn({ gh, work, sent, last, daemon, project });
  } finally {
    daemon?.stop();
    engine.stop();
  }
}

/** A pull request's card, a tab on a desk (PRD lane-desk-pair-view D-13). */
const cardOf = (page: Page, number: number) => page.locator(`[data-card] [data-pr-card="${number}"]`);

/** Opens the card's folded files line (B36); the card keeps it open while the app runs. */
async function unfold(card: Locator, section: "files"): Promise<void> {
  const toggle = card.locator(`[data-pr-card-toggle="${section}"]`);
  if ((await toggle.getAttribute("aria-expanded")) !== "true") await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
}

test("the PR list groups by whose move it is and says why on each row", async ({ page }) => {
  await openWork(page, async ({ work }) => {
    // The rail is the documents button, then Project · Memory | Explorer · Changes; the list is the sidebar's (PRD lane-two-columns B25, B41).
    await expect(page.locator("[data-lane-tool]")).toHaveCount(5);
    await expect(page.locator('[data-sidebar-lens-option="prs"]')).toHaveAttribute("aria-checked", "true");
    // The Project icon counts worktrees left behind, not the PRs that wait on the operator: those are this list's (PRD project-panel-results D-01).
    await expect(page.locator('[data-lane-tool="project"] [data-lane-todo-count]')).toHaveCount(0);

    // The groups by whose move it is; each row says why in its second line (B6, B8, B24).
    const groups = work.locator("[data-pr-group]");
    expect(await groups.evaluateAll((sections) => sections.map((section) => section.getAttribute("data-pr-group")))).toEqual(["needs_you", "blocked", "drafts", "bots", "merged"]);
    const rowsOf = (group: string) => work.locator(`[data-pr-group="${group}"] [data-pr]`).evaluateAll((rows) => rows.map((row) => row.getAttribute("data-pr")));
    await expect(work.locator('[data-pr-group="needs_you"] [data-pr]')).toHaveCount(3);
    expect((await rowsOf("needs_you")).sort()).toEqual(["31", "32", "33"]);
    expect(await rowsOf("blocked")).toEqual(["34"]);
    // Drafts, Bots and merged start folded (B7); a group opens from its header.
    for (const group of ["drafts", "bots", "merged"]) await expect(work.locator(`[data-pr-group="${group}"]`)).toHaveAttribute("data-folded", "true");
    await work.locator('[data-pr-group="drafts"] [data-pr-focus="group"]').click();
    expect(await rowsOf("drafts")).toEqual(["35"]);
    const reason = (number: number) => work.locator(`[data-pr="${number}"] [data-pr-reason]`);
    await expect(reason(31)).toHaveAttribute("data-pr-reason", "merge");
    await expect(reason(32)).toHaveAttribute("data-pr-reason", "update");
    await expect(reason(33)).toHaveAttribute("data-pr-reason", "review");
    await expect(reason(34)).toHaveAttribute("data-pr-reason", "conflict");
    await screenshot(page, "work-prs-light");
  });
});

/** The groups the PR list draws and the pull requests in each, in the order drawn. */
async function groupsOf(work: Locator): Promise<Record<string, string[]>> {
  // Everything after Blocked starts folded (B7); a group opens from its header.
  for (const group of ["waiting", "drafts", "bots", "merged"]) {
    const section = work.locator(`[data-pr-group="${group}"]`);
    if ((await section.count()) > 0 && (await section.getAttribute("data-folded")) === "true") await section.locator('[data-pr-focus="group"]').click();
  }
  return work.locator("[data-pr-group]").evaluateAll((sections) =>
    Object.fromEntries(sections.map((section) => [section.getAttribute("data-pr-group")!, [...section.querySelectorAll("[data-pr]")].map((row) => row.getAttribute("data-pr")!).sort()])),
  );
}

// Issue #1189: the pull request list alone decides whether a project's read
// succeeds. A question beside it that fails leaves the judgments derived from
// it unknown, the list stays, and the ⚠ in the PR list's head says which question it was.
const UNREAD = '[data-prs-header] [data-prs-stale="true"]';
const warning = (work: Locator) => work.locator(UNREAD);
/** The ⚠ says `text` in its tooltip, and its accessible name; the lane is captured with the tooltip open, cropped so no pane or terminal prompt is in it. */
async function warnsWith(page: Page, work: Locator, text: string, name: string): Promise<void> {
  await expect(warning(work)).toHaveAttribute("aria-label", text);
  await warning(work).hover();
  await expect(page.locator('[data-slot="tooltip-content"]')).toContainText(text);
  const dir = process.env.HIDE_E2E_SCREENSHOT_DIR;
  if (!dir) return;
  // The tooltip slides in: capture after it has settled.
  for (let frame = 0; frame < 20; frame += 1) await page.evaluate(() => new Promise((done) => requestAnimationFrame(done)));
  const box = (await work.boundingBox())!;
  const tip = (await page.locator('[data-slot="tooltip-content"]').boundingBox())!;
  const right = Math.max(box.x + box.width, tip.x + tip.width);
  await page.screenshot({ path: path.join(dir, `${name}.png`), clip: { x: box.x, y: Math.min(box.y, tip.y), width: right - box.x, height: box.height } });
}

/** The reason a row says, by its kind and words. */
const reasonOf = (work: Locator, number: number) => work.locator(`[data-pr="${number}"] [data-pr-reason]`).first();

test("an unreadable account keeps the list and leaves every pull request's owner unjudged", async ({ page }) => {
  await openWork(
    page,
    async ({ work }) => {
      // Nobody can be said to be the author: the four open ones wait, plain.
      expect(Object.keys(await groupsOf(work))).toEqual(["waiting", "drafts", "bots", "merged"]);
      expect((await groupsOf(work)).waiting).toEqual(["31", "32", "33", "34"]);
      for (const number of [31, 32, 33, 34]) {
        await expect(reasonOf(work, number)).toHaveAttribute("data-pr-reason", "unjudged");
        await expect(reasonOf(work, number)).toContainText("Unsorted · can't tell if it is yours");
      }
      // What the list alone decides is still decided: a draft, a bot's, a merged one.
      expect((await groupsOf(work)).drafts).toEqual(["35"]);
      expect((await groupsOf(work)).bots).toEqual(["36"]);
      expect((await groupsOf(work)).merged).toEqual(["37"]);
      await warnsWith(page, work, "GitHub read incomplete · could not read the signed-in account", "work-prs-unread-account-light");
    },
    { failing: ["account"] },
  );
});

test("unreadable review requests keep the list and judge a team's ask only as unknown", async ({ page }) => {
  await openWork(
    page,
    async ({ work }) => {
      // The request list still names the account on 33, and nobody on the others, so only the team's ask is unknown.
      expect(Object.keys(await groupsOf(work))).toEqual(["needs_you", "blocked", "waiting", "drafts", "bots", "merged"]);
      expect((await groupsOf(work)).needs_you).toEqual(["31", "32", "33"]);
      await expect(reasonOf(work, 33)).toHaveAttribute("data-pr-reason", "review");
      expect((await groupsOf(work)).waiting).toEqual(["38"]);
      await expect(reasonOf(work, 38)).toHaveAttribute("data-pr-reason", "unjudged");
      await expect(reasonOf(work, 38)).toContainText("Unsorted · can't tell if a review was asked of you");
      await warnsWith(page, work, "GitHub read incomplete · could not read review requests", "work-prs-unread-review-requests-light");
    },
    { failing: ["review_requests"], teamAsk: true },
  );
});

test("an unreadable facts query keeps the list, holds back only the pull requests a queue could hold, and names the merge queue and the reviews", async ({ page }) => {
  await openWork(
    page,
    async ({ work }) => {
      const groups = await groupsOf(work);
      // 31 (clean) and 32 (behind) could be queued; 33 is a review, 34 a conflict.
      expect(groups.needs_you).toEqual(["33"]);
      expect(groups.blocked).toEqual(["34"]);
      expect(groups.waiting).toEqual(["31", "32"]);
      for (const number of [31, 32]) {
        await expect(reasonOf(work, number)).toHaveAttribute("data-pr-reason", "unjudged");
        await expect(reasonOf(work, number)).toContainText("Unsorted · can't tell if it is in the merge queue");
      }
      // The facts query that failed carries the reviewers too (PRD pr-review-status B15).
      await warnsWith(page, work, "GitHub read incomplete · could not read the merge queue, reviews", "work-prs-unread-merge-queue-light");
    },
    { failing: ["merge_queue"] },
  );
});

test("all four extra questions failing still lists every pull request and names all four", async ({ page }) => {
  await openWork(
    page,
    async ({ work }) => {
      const groups = await groupsOf(work);
      expect(Object.keys(groups)).toEqual(["waiting", "drafts", "bots", "merged"]);
      expect(groups.waiting).toEqual(["31", "32", "33", "34", "38"]);
      await expect(reasonOf(work, 31)).toContainText("Unsorted · can't tell if it is yours");
      await warnsWith(page, work, "GitHub read incomplete · could not read the signed-in account, review requests, the merge queue, reviews", "work-prs-unread-all-light");
    },
    { failing: ["account", "review_requests", "merge_queue"], teamAsk: true },
  );
});

// Operator decision 2026-11-08: a card belongs to the desk of the Agent tab that was in front when it
// opened (PRD lane-desk-pair-view D-06, D-13). Another tab in front, here the checkout's second, shows
// no card tab of the first tab's; back in the first tab the card is there as it was.
test("the card stays with the Agent tab it was opened in and does not follow to another tab", async ({ page }) => {
  await openWork(page, async ({ work, daemon, project }) => {
    await work.locator('[data-pr-row="31"]').click();
    await expect(cardOf(page, 31)).toBeVisible({ timeout: 30_000 });
    await expect(page.locator('[role="tab"][data-tab-kind="card"]')).toHaveCount(1);
    await screenshot(page, "work-pr-card-first-tab-light");

    const second = await withControl(daemon, async (control) => {
      const created = await newTab(control, project, "second");
      await focusTab(control, project, created.tab);
      return created;
    });
    // The page draws the tab the core shows a few frames after it says so.
    for (let frame = 0; frame < 20; frame += 1) await page.evaluate(() => new Promise((done) => requestAnimationFrame(done)));
    await screenshot(page, "work-pr-card-second-tab-light");
    await expect(page.locator('[data-card]')).toHaveCount(0);
    await expect(page.locator('[role="tab"][data-tab-kind="card"]')).toHaveCount(0);

    await withControl(daemon, (control) => focusTab(control, project, project.tab));
    await expect(cardOf(page, 31)).toBeVisible({ timeout: 30_000 });
    await expect(page.locator('[role="tab"][data-tab-kind="card"]')).toHaveCount(1);
    expect(second.tab).not.toBe(project.tab);
  });
});

test("the card opens as a desk tab and Merge goes out on the head it showed", async ({ page }) => {
  await openWork(page, async ({ gh, work, sent, last }) => {
    // A row opens the card as a desk tab and no file tab (B27, B50; PRD lane-desk-pair-view D-13), and
    // merge asks once, then goes out conditioned on the head commit the card
    // showed (B37).
    await work.locator('[data-pr-row="31"]').click();
    const card = cardOf(page, 31);
    await expect(card).toBeVisible({ timeout: 30_000 });
    await expect(page.locator('[data-view-tab-bar] [role="tab"][data-tab-kind="file"]')).toHaveCount(0);
    // The card's tab draws its PR mark in its state, and the rail has the desk's button alone above its rule (B46; PRD lane-desk-pair-view D-29).
    const rail = await page.locator("[data-tool-rail] > [data-lane-tool], [data-tool-rail] > [data-tool-rail-divider]").evaluateAll((nodes) => nodes.map((node) => node.getAttribute("data-lane-tool") ?? "divider"));
    expect(rail).toEqual(["documents", "divider", "project", "memory", "divider", "explorer", "changes"]);
    await expect(page.locator('[role="tab"][data-tab-kind="card"] [data-detail-mark]')).toHaveAttribute("data-detail-mark", "mergeable");
    // The tab carries its mark and short name alone, a desk being one checkout's; its full name is
    // the tab's tooltip and the card's path line (PRD lane-desk-pair-view D-30, B13).
    const cardTab = page.locator('[role="tab"][data-tab-kind="card"]');
    await expect(cardTab).toHaveText("PR #31");
    await expect(cardTab).toHaveAttribute("aria-label", /^PR #31 · \S/);
    await expect(page.locator("[data-card] [data-card-name]")).toHaveText("PR #31 · 머지할 수 있는 PR");
    await expect(card.locator('[data-pr-card-reason="merge"]')).toBeVisible();
    // Issue linking lives in the menu and hands focus to its picker.
    // The other actions still assign, create an issue or copy the branch; with
    // no review block on the card the agent pre-check is here too (PRD
    // pr-review-status B12).
    await card.locator('[data-pr-card-menu="31"]').click();
    await expect(page.getByRole("menuitem")).toHaveText(["Link issue", "Assign", "Pre-check with an agent", "Create new issue", "Copy branch name"]);
    await page.getByRole("menuitem", { name: "Link issue", exact: true }).click();
    await expect(page.locator('[data-pr-link-picker="31"]').getByRole("combobox")).toBeFocused();
    await page.keyboard.press("Escape");
    // The timeline holds the pull request's milestones oldest first, with no
    // session yet (PRD pr-card-and-session-record-redesign B4, B5); the body
    // is open under its heading chips (B12, B13).
    await expect(card.locator("[data-timeline-milestone]").first()).toHaveAttribute("data-timeline-milestone", "opened");
    await expect(card.locator("[data-timeline-now]")).toBeVisible();
    await expect(card.locator("[data-pr-card-files]")).toHaveAttribute("data-pr-card-files", "3", { timeout: 30_000 });
    await expect(card.locator("[data-pr-card-outline]")).toBeVisible();
    await expect(card.locator("[data-pr-card-markdown]")).toBeVisible();
    await unfold(card, "files");
    await expect(card.locator("[data-pr-card-generated]")).toBeVisible();
    await screenshot(page, "work-pr-card-light");
    await chooseTheme(page, "dark");
    await screenshot(page, "work-pr-card-dark");
    await chooseTheme(page, "light");
    const merge = card.locator("[data-pr-card-merge]");
    await expect(merge).toBeEnabled();
    expect(writes(gh.state)).toEqual([]);
    await merge.click();
    await expect(card.locator("[data-pr-card-confirm]")).toBeVisible();
    expect(writes(gh.state)).toEqual([]);
    await card.locator("[data-pr-card-confirm-yes]").click();
    // The merged pull request's buttons, and with them the write line, are
    // gone as soon as the merge is seen, so the write is read from gh's log.
    await expect.poll(() => writes(gh.state), { timeout: 30_000 }).toHaveLength(1);
    expect(sent.get("pr_merge")).toBe(1);
    expect(last.get("pr_merge")).toMatchObject({ pr_number: 31, head: head(gh.state, 31) });
    expect(writes(gh.state)).toEqual([["pr", "merge", "31", "--merge", "--match-head-commit", head(gh.state, 31)]]);
    // The merged pull request's card draws no Merge, and the list, still in
    // the sidebar beside the card, has it out of Needs You.
    await expect(card.locator("[data-pr-card-merge]")).toHaveCount(0);
    await expect(card).toBeVisible();
    await expect(work.locator('[data-pr-group="needs_you"] [data-pr]').first()).toBeVisible();
    await expect(work.locator('[data-pr-group="needs_you"] [data-pr="31"]')).toHaveCount(0);
    await work.locator('[data-pr-group="merged"] [data-pr-focus="group"]').click();
    await expect(work.locator('[data-pr-group="merged"] [data-pr="31"]')).toHaveCount(1);
  });
});

test("the lane chord brings the card back with its tool and alone, and another checkout in front shows no card of this tab's (lane-two-columns B15, B22)", async ({ page }) => {
  await openWork(page, async ({ work, daemon }) => {
    const screen = page.locator("[data-workspace-screen]");
    const cardTab = page.locator('[role="tab"][data-tab-kind="card"]');
    await showTool(page, "project");
    await work.locator('[data-pr-row="31"]').click();
    const card = cardOf(page, 31);
    await expect(card).toBeVisible({ timeout: 30_000 });
    await expect(screen).toHaveAttribute("data-lane-shows", "project");

    // Closed whole beside the Project tool, the chord brings both back (B15).
    await page.keyboard.press(chord("toggle_lane"));
    await expect(screen).toHaveAttribute("data-lane-mode", "closed");
    await page.keyboard.press(chord("toggle_lane"));
    await expect(card).toBeVisible();
    await expect(screen).toHaveAttribute("data-lane-shows", "project");

    // The card alone, its tool column folded by the Project icon, comes back alone.
    await page.locator('[data-lane-tool="project"]').click();
    await expect(screen).toHaveAttribute("data-lane-shows", "none");
    await expect(card).toBeVisible();
    await page.keyboard.press(chord("toggle_lane"));
    await expect(screen).toHaveAttribute("data-lane-mode", "closed");
    await page.keyboard.press(chord("toggle_lane"));
    await expect(card).toBeVisible();
    await expect(screen).toHaveAttribute("data-lane-shows", "none");

    // Another checkout in front, whose lane was never opened: the card belongs
    // to the desk of the Agent tab it was opened in, so this checkout's tab
    // shows no card tab (B22).
    const other = path.join(daemon.home, "projects", "other");
    fs.mkdirSync(other, { recursive: true });
    fs.writeFileSync(path.join(other, "README.md"), "# other\n");
    await registerFolder(page, daemon, other);
    await page.locator('[data-sidebar-lens-option="projects"]').click();
    const otherRow = page.locator("[data-project]", { hasText: "other" });
    await expect(otherRow).toHaveCount(1, { timeout: 20_000 });
    await (await showProjectRow(page, otherRow.locator("[data-checkout]").first())).click({ position: { x: 12, y: 8 } });
    await expect(screen).toHaveAttribute("data-lane-mode", "closed");
    await expect(cardTab).toHaveCount(0);
    await expect(card).toHaveCount(0);

    // Back in the first checkout's tab its card is there as a tab.
    await (await showProjectRow(page, page.locator("[data-project]", { hasText: "repo" }).locator("[data-project-row]"))).click({ position: { x: 12, y: 8 } });
    await expect(cardTab).toHaveCount(1);
    await expect(card).toBeVisible();
  });
});

test("in a stacked lane with the Project tool in front, every way of opening the viewing column brings it forward (lane-two-columns B9, B19, B30, B35)", async ({ page }) => {
  await openWork(page, async ({ work }) => {
    const screen = page.locator("[data-workspace-screen]");
    const tool = page.locator('aside[data-lane="project"]');
    // A document in the viewing column and the Project tool in a body with
    // room for one column only: the lane stacks with the tool in front.
    await showExplorer(page);
    await page.locator('[data-explorer-row$="/README.md"]').dblclick();
    await expect(screen).toHaveAttribute("data-lane-view", "documents");
    await hideExplorer(page);
    await showTool(page, "project");
    await page.setViewportSize({ width: 1000, height: 1000 });
    await expect(screen).toHaveAttribute("data-lane-stacked", "true");
    const toolInFront = async () => {
      await showTool(page, "project");
      await expect(screen).toHaveAttribute("data-lane-shows", "project");
      await expect(screen).toHaveAttribute("data-lane-view", "none");
    };
    await toolInFront();
    // The sidebar's PR row.
    await work.locator('[data-pr-row="31"]').click();
    await expect(cardOf(page, 31)).toBeVisible({ timeout: 30_000 });
    await expect(screen).toHaveAttribute("data-lane-view", "documents");
    await expect(screen).toHaveAttribute("data-lane-shows", "none");
    // The count line's worktree number.
    await toolInFront();
    await tool.locator('[data-project-count="worktrees"]').click();
    await expect(page.locator('[data-card] [data-worktrees-view]')).toBeVisible({ timeout: 30_000 });
    await expect(screen).toHaveAttribute("data-lane-view", "documents");
    // The desk's button brings the desk back after the tool.
    await toolInFront();
    await page.locator('[data-lane-tool="documents"]').click();
    await expect(screen).toHaveAttribute("data-lane-view", "documents");
  });
});

test("an agent's mark on a pull request row takes the press while the row's buttons show (lane-two-columns B41)", async ({ page }) => {
  await openWork(page, async ({ work, sent }) => {
    const row = work.locator('[data-pr="31"]');
    const mark = row.locator("[data-pr-agent]").first();
    await expect(mark).toBeVisible({ timeout: 30_000 });
    // The row's buttons show under the pointer and by the keyboard, beside the mark rather than over it.
    await row.locator('[data-pr-title="31"]').hover();
    await expect(row.locator('[data-pr-github="31"]')).toBeVisible();
    const before = sent.get("focus_pane") ?? 0;
    // No force: a click Playwright finds covered fails here.
    await mark.click({ timeout: 5_000 });
    await expect.poll(() => sent.get("focus_pane") ?? 0).toBeGreaterThan(before);
  }, { agentOn: "feat/clean" });
});

test("a pull request row opens the card on its maker's standing desk with the keys, so the close chord closes the card and not the maker (UI_BEHAVIOR, Opening, preview, and Open to the side)", { tag: "@platform" }, async ({ page }) => {
  await openWork(page, async ({ work }) => {
    const maker = work.locator('[data-pr="31"] [data-pr-agent]').first();
    await expect(maker).toBeVisible({ timeout: 30_000 }); // wait-ok: the PR list names its maker once the core's GitHub read after the agent's start lands
    // The core brings the maker's pane forward with the card, focusing it, in its worktree's Workspace.
    await work.locator('[data-pr-row="31"]').click();
    await expect(cardOf(page, 31)).toBeVisible();
    const pane = page.locator('[data-pane-view][data-focused="true"]');
    await expect(pane).toHaveCount(1);
    const makerPane = await pane.getAttribute("data-pane-view");
    // A closed lane coming up hands the keys to the desk on its own; the operator's case is the desk already standing.
    await page.locator(`[data-terminal-host="${makerPane}"]`).click();
    await expect(page.locator(`[data-terminal-host="${makerPane}"] textarea`)).toBeFocused();
    await work.locator('[data-pr-row="31"]').click();
    await expect(page.locator('[data-view-area-id] [role="tab"][data-tab-kind="card"][aria-selected="true"]')).toBeFocused();
    await page.keyboard.press(chord("close_tab"));
    await expect(cardOf(page, 31)).toHaveCount(0);
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page.locator(`[data-pane-view="${makerPane}"]`)).toBeVisible();
  }, { agentOn: "feat/clean" });
});

test("a branch update on a pull request that moved is refused, looked at again, then goes out on the new head", async ({ page }) => {
  await openWork(page, async ({ gh, work }) => {
    // GitHub refuses, the card says it changed, Look again reads it and the
    // update then goes out on the new head (B32, B33).
    await work.locator('[data-pr-row="32"]').click();
    const behind = cardOf(page, 32);
    await expect(behind).toBeVisible({ timeout: 30_000 });
    await expect(behind.locator('[data-pr-card-reason="update"]')).toBeVisible();
    await expect(behind.locator("[data-pr-card-files]")).toBeVisible({ timeout: 30_000 });
    const shown = head(gh.state, 32);
    // Opening the card reads it twice, once for the card tab the core opened and
    // once by the page on mount, and the list is read again beside them, so
    // one of those can land after the push below. Both keep answering the
    // pull request that was drawn, so the refused write is the operator's
    // update going out on the head they saw, not a read that overtook it.
    holdReads(gh.state);
    moveHead(gh.state, 32, shown.slice(0, 39) + "e");
    await behind.locator("[data-pr-card-update]").click();
    await behind.locator('[data-pr-card-confirm-yes="update"]').click();
    await expect(behind.locator('[data-pr-card-write="failed"]')).toHaveAttribute("data-pr-card-write-reason", "head_moved", { timeout: 30_000 });
    await screenshot(page, "work-pr-card-moved-light");
    // Until Look again has read the card the refused write cannot be repeated.
    await expect(behind.locator("[data-pr-card-update]")).toBeDisabled();
    // Look again reads the list and the card; the update goes out once both
    // show the new head, on the head the card showed (B33).
    releaseReads(gh.state);
    await behind.locator("[data-pr-card-look-again]").click();
    await expect(behind.locator("[data-pr-card-title]")).toContainText("(moved)", { timeout: 30_000 });
    await expect(behind).toHaveAttribute("data-pr-card-head", `${shown.slice(0, 39)}e`, { timeout: 30_000 });
    await behind.locator("[data-pr-card-update]").click();
    await behind.locator('[data-pr-card-confirm-yes="update"]').click();
    await expect(behind.locator('[data-pr-card-write="done"]')).toBeVisible({ timeout: 30_000 });
    const updates = writes(gh.state).filter((args) => args[0] === "api");
    expect(updates).toHaveLength(2);
    expect(updates[1]).toEqual(["api", "--method", "PUT", "repos/acme/repo/pulls/32/update-branch", "-f", `expected_head_sha=${shown.slice(0, 39)}e`]);
  });
});

test("the list and the card read without sideways scrolling in each language and both themes", async ({ page }) => {
  await openWork(page, async ({ work }) => {
    await work.locator('[data-pr-row="33"]').click();
    const review = cardOf(page, 33);
    await expect(review).toBeVisible({ timeout: 30_000 });
    const overflow = (target: Locator) => target.evaluate((node) => node.scrollWidth - node.clientWidth);
    // The narrowest lane (B48): the divider's keys narrow it to its minimum.
    const divider = page.locator('[data-lane-divider="lane"]');
    await divider.focus();
    const reading = (name: string) => divider.evaluate((node, attribute) => Number(node.getAttribute(attribute)), name);
    const narrowest = await reading("aria-valuemin");
    for (let before = await reading("aria-valuenow"); before > narrowest; before = await reading("aria-valuenow")) {
      await page.keyboard.press("ArrowRight");
      await expect(divider).not.toHaveAttribute("aria-valuenow", String(before), { timeout: 10_000 });
    }
    await expect(divider).toHaveAttribute("aria-valuenow", String(narrowest));
    for (const [language, theme] of [["ko", "light"], ["ja", "dark"], ["zh-CN", "light"], ["en", "dark"]] as const) {
      await page.keyboard.press(chord("settings"));
      await page.locator('[data-settings-tab="general"]').click();
      await page.locator("[data-interface-language]").click();
      await page.locator(`[data-language-option="${language}"]`).click();
      await expect(page.locator("html")).toHaveAttribute("lang", language);
      await page.locator(`[data-theme-option="${theme}"]`).click();
      await page.keyboard.press("Escape");
      await expect(page.locator('[data-settings="true"]')).toHaveCount(0);
      // The card on the desk and the list in the sidebar beside it.
      await expect(review).toBeVisible();
      await expect.poll(() => overflow(review)).toBeLessThanOrEqual(0);
      await expect(work.locator('[data-prs-view="board"]')).toBeVisible();
      await expect.poll(() => overflow(work.locator('[data-prs-view="board"]'))).toBeLessThanOrEqual(0);
      await screenshot(page, `work-prs-${language}-${theme}`);
    }
  });
});

test("a merged pull request opens its card and draws its parts, with no Merge", async ({ page }) => {
  await openWork(page, async ({ work }) => {
    await work.locator('[data-pr-group="merged"] [data-pr-focus="group"]').click();
    await work.locator('[data-pr-row="37"]').click();
    const card = cardOf(page, 37);
    await expect(card).toBeVisible({ timeout: 30_000 });
    await expect(page.locator('[role="tab"][data-tab-kind="card"] [data-detail-mark]')).toHaveAttribute("data-detail-mark", "merged");
    await expect(card.locator("[data-pr-card-files]")).toBeVisible({ timeout: 30_000 });
    // A merged pull request's timeline ends on `머지됨` with no now row (B6).
    await expect(card.locator("[data-timeline-milestone]").last()).toHaveAttribute("data-timeline-milestone", "merged");
    await expect(card.locator("[data-timeline-now]")).toHaveCount(0);
    await expect(card.locator("[data-pr-card-markdown]")).toBeVisible();
    await expect(card.locator("[data-pr-card-merge]")).toHaveCount(0);
    // A finished pull request's ⋯ keeps only the branch name to copy (D-28).
    await card.locator('[data-pr-card-menu="37"]').click();
    await expect(page.getByRole("menuitem")).toHaveText(["Copy branch name"]);
    await page.keyboard.press("Escape");
  });
});

test("a card read at another head than the list's cannot merge: the write is refused before gh is asked", async ({ page }) => {
  await openWork(page, async ({ gh, work }) => {
    skewCardHead(gh.state, 31, head(gh.state, 31).slice(0, 39) + "a");
    await work.locator('[data-pr-row="31"]').click();
    const card = cardOf(page, 31);
    await expect(card.locator("[data-pr-card-files]")).toBeVisible({ timeout: 30_000 });
    await card.locator("[data-pr-card-merge]").click();
    await card.locator('[data-pr-card-confirm-yes="merge"]').click();
    await expect(card.locator('[data-pr-card-write="failed"]')).toHaveAttribute("data-pr-card-write-reason", "head_moved", { timeout: 30_000 });
    await expect(card.locator("[data-pr-card-merge]")).toBeDisabled();
    expect(writes(gh.state)).toEqual([]);
  });
});
