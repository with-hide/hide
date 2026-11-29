import { expect, test } from "@playwright/test";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fixtureExecutable } from "./platform-fixture";
import { openProject, runInPaneKeepingFocus, withControl } from "./daemon-actions";
import { startFixture, type AgentFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace, projectOpener, showDocuments, showProjectRow } from "./wire";
import { toPage } from "../../desktop/src/main/wirePath";

test.describe.configure({ timeout: 90_000 });

type CliView = { view_id: string; area_id: string; kind: string; target: string };
type CliAnswer = {
  ok: boolean;
  error?: { code: string; message?: string };
  value: {
    context: { checkout_path: string };
    capabilities?: string[];
    view_id?: string;
    views?: CliView[];
  };
};

async function fromPane(engine: AgentFixture, daemon: Daemon, args: string[], sequence: number, expectedStatus = 0): Promise<CliAnswer> {
  const hide = path.resolve("..", "target", "debug", fixtureExecutable("hide"));
  const ran = await runInPaneKeepingFocus(engine, daemon, engine.panes[0], `cli-${sequence}`, { env: { HIDE_STATE_DIR: daemon.stateDir }, argv: [hide, ...args], stdout: true });
  expect(ran.status, ran.stderr).toBe(expectedStatus);
  return JSON.parse(ran.stdout) as CliAnswer;
}

test("pane CLI opens its own file and diff while another Workspace remains in front", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  const engine = await startFixture({ agents: false });
  let daemon: Daemon | null = null;
  try {
    const first = path.join(engine.root, "fixture");
    // The CLI answers in the wire spelling (`/` between names).
    const checkout = toPage(fs.realpathSync(first));
    const file = path.join(first, "보고서.md");
    const changed = path.join(first, "changed.txt");
    const expectedFile = `${checkout}/보고서.md`;
    const expectedChanged = `${checkout}/changed.txt`;
    fs.writeFileSync(file, "한글 report\n");
    fs.writeFileSync(changed, "baseline\n");
    const git = (args: string[]) => {
      const result = spawnSync("git", ["-C", first, ...args], { encoding: "utf8" });
      expect(result.status, result.stderr).toBe(0);
    };
    git(["init", "-q"]);
    git(["add", "changed.txt"]);
    git(["-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "commit", "-qm", "baseline"]);
    fs.writeFileSync(changed, "modified\n");
    const beta = path.join(engine.root, "beta");
    fs.mkdirSync(beta);
    fs.writeFileSync(path.join(beta, "README.md"), "Second Workspace\n");
    for (const args of [
      ["init", "-q"],
      ["add", "README.md"],
      ["-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "commit", "-qm", "baseline"],
    ]) {
      const result = spawnSync("git", ["-C", beta, ...args], { encoding: "utf8" });
      expect(result.status, result.stderr).toBe(0);
    }

    daemon = await startHided(engine, "workspace-cli");
    await withControl(daemon, (control) => openProject(control, beta, "beta"));
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    await enterWorkspace(page);
    // Neither project has an agent; which one starts in front is the catalog's order, so
    // beta is opened the way the operator would, through its project row. Its main
    // checkout's row is drawn once it is in front.
    const betaProject = page.locator("nav[data-sidebar] [data-project]", { hasText: "beta" });
    const betaRow = betaProject.locator("[data-checkout]").first();
    // A project already in front folds when its row is pressed again, so beta is pressed only when it is not.
    if ((await betaRow.getAttribute("aria-current", { timeout: 1_000 }).catch(() => null)) !== "true") await (await showProjectRow(page, betaProject.locator("[data-project-row]"))).click({ position: { x: 12, y: 8 } });
    await expect(betaRow).toHaveAttribute("aria-current", "true");
    const foregroundPaneLocator = page.locator('[data-pane-view][data-focused="true"]');
    await expect(foregroundPaneLocator).toHaveAttribute("data-pane-view", /./);
    const foregroundPane = await foregroundPaneLocator.getAttribute("data-pane-view");

    const info = await fromPane(engine, daemon, ["checkout", "show"], 1);
    expect(info.ok).toBe(true);
    expect(info.value.context.checkout_path).toBe(checkout);
    expect(info.value.capabilities).toContain("file.open");
    expect(info.value.capabilities).not.toContain("browser.open");
    const unsupported = await fromPane(engine, daemon, ["browser", "open", "https://example.com/"], 20, 2);
    expect(unsupported).toMatchObject({ ok: false, error: { code: "browser_unsupported" } });
    const opened = await fromPane(engine, daemon, ["file", "open", "보고서.md"], 2);
    expect(opened.ok).toBe(true);
    expect(opened.value.context.checkout_path).toBe(checkout);
    expect(opened.value.view_id).toBeTruthy();
    const diff = await fromPane(engine, daemon, ["diff", "open", "changed.txt"], 3);
    expect(diff.ok).toBe(true);
    const views = await fromPane(engine, daemon, ["view", "list"], 4);
    expect(views.ok).toBe(true);
    expect(views.value.views).toEqual(expect.arrayContaining([
      expect.objectContaining({ view_id: opened.value.view_id, kind: "file", target: expectedFile }),
      expect.objectContaining({ view_id: diff.value.view_id, kind: "diff", target: expectedChanged }),
    ]));
    const fileView = views.value.views!.find((view) => view.view_id === opened.value.view_id);
    expect(fileView).toBeDefined();
    const retryId = `${Date.now()}-fixture-split`;
    const command = ["view", "split", fileView!.view_id, "--area", fileView!.area_id, "--edge", "right", "--request-id", retryId];
    const split = await fromPane(engine, daemon, command, 5);
    expect(split.ok).toBe(true);
    expect(await fromPane(engine, daemon, command, 6)).toEqual(split);
    await expect(betaRow).toHaveAttribute("aria-current", "true");
    await expect(page.locator('[data-pane-view][data-focused="true"]')).toHaveAttribute("data-pane-view", foregroundPane!);
    if (process.env.HIDE_E2E_SCREENSHOT_DIR) {
      await page.screenshot({ path: path.join(process.env.HIDE_E2E_SCREENSHOT_DIR, "workspace-cli-background.png") });
    }
    const firstProject = page.locator("[data-project]", { hasText: "fixture" });
    await (await showProjectRow(page, projectOpener(firstProject))).click({ position: { x: 12, y: 8 } });
    // Opened, the project's main checkout is its row, which the focus keeps drawn.
    await expect(firstProject.locator("button[data-checkout]").first()).toHaveAttribute("aria-current", "true");
    // Background opens kept beta intact and left the caller's lane alone
    // (PRD right-lane B17): its documents button counts the prepared views,
    // and pressing it shows them.
    await expect(page.locator("[data-workspace-screen]")).toHaveAttribute("data-lane-mode", "closed");
    await expect(page.locator('[data-lane-tool="documents"]')).toHaveAttribute("aria-description", "2 views open");
    await showDocuments(page);
    await expect(page.locator(`[data-view-tab-bar] [data-display="${opened.value.view_id}"]`)).toHaveAttribute("data-tab-kind", "file");
    await expect(page.locator(`[data-view-tab-bar] [data-display="${diff.value.view_id}"]`)).toHaveAttribute("data-tab-kind", "diff");
    await expect(page.locator('[data-view-tab-bar] [role="tab"][aria-label*="/보고서.md"]')).toHaveCount(1);
    await expect(page.locator('[data-view-tab-bar] [role="tab"][aria-label*="/changed.txt"]')).toHaveCount(1);
    await expect(page.locator("[data-view-area-id]")).toHaveCount(2);
    const diffArea = page.locator("[data-view-area-id]").filter({ has: page.locator('[data-tab-kind="diff"]') });
    await expect(diffArea).toContainText("modified", { timeout: 10_000 });
    if (process.env.HIDE_E2E_SCREENSHOT_DIR) {
      await page.screenshot({ path: path.join(process.env.HIDE_E2E_SCREENSHOT_DIR, "workspace-cli-views.png") });
    }
  } finally {
    daemon?.stop();
    engine.stop();
  }
});
