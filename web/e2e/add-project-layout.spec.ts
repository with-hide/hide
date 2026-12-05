// Add a project's head and foot lines (Doop page 프로젝트 추가 리디자인 12-05,
// docs/ui-behavior/projects.md, Adding a project) against a private engine and
// hided on a temporary HOME: every view past the first is one head line, ← its
// title and the machine, and ends in one foot line, where the project would land
// as the machine's node answered it and the view's one primary action; Back puts
// the keyboard on the way it came from; and Create, Clone and Browse folder still
// do what they did, the foot's Add registering the typed folder.
import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startEngine } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { screenshot } from "./wire";

test("each Add a project view is one head line and one foot line, and Create, Clone and Browse folder work from them", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 860 });
  const engine = await startEngine();
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(engine, "add-project-layout");
    const home = fs.realpathSync(daemon.home);
    fs.mkdirSync(path.join(home, "projects", "typed-project"), { recursive: true });
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await page.locator("[data-sidebar-new-workspace]").click();
    const dialog = page.locator("[data-add-project]");
    const first = dialog.locator('[data-add-project-head="first"]');
    const head = dialog.locator('[data-add-project-head="view"]');
    const foot = dialog.locator("[data-add-project-foot]");

    // The first view: the title and the machine on one line, the keyboard on Browse folder.
    await expect(first.getByRole("heading", { name: "Add a project" })).toBeVisible();
    await expect(first.locator("[data-add-project-host]")).toBeVisible();
    await expect(dialog.locator("[data-add-project-browse]")).toBeFocused();

    // Create: the path the node answered for the name follows it in the foot, Create beside it.
    await dialog.locator('[data-add-project-way="create"]').click();
    await expect(head.getByRole("heading", { name: "Create a new project" })).toBeVisible();
    await expect(head.locator("[data-device-chip]")).toBeVisible();
    await dialog.locator("[data-create-project-name]").fill("fresh");
    await expect(foot.locator("[data-create-project-path]")).toHaveAttribute("data-create-project-path", /[\\/]fresh$/);
    await expect(foot.locator("[data-create-project-submit]")).toBeEnabled();
    await screenshot(page, "add-project-layout-create");
    await head.locator("[data-create-project-back]").click();
    await expect(dialog.locator('[data-add-project-way="create"]')).toBeFocused();

    // Clone: a URL names its folder, the foot says where it lands as the node found it free, Clone beside it.
    await dialog.locator('[data-add-project-way="clone"]').click();
    await expect(head.getByRole("heading", { name: "Clone from URL" })).toBeVisible();
    await dialog.locator("[data-clone-url]").fill("https://example.invalid/team/weather-cli.git");
    await expect(foot.locator("[data-clone-target]")).toHaveAttribute("data-clone-target", /[\\/]weather-cli$/);
    await expect(foot.locator("[data-clone-submit]")).toBeEnabled();
    await head.locator("[data-add-project-back]").click();
    await expect(dialog.locator('[data-add-project-way="clone"]')).toBeFocused();

    // Browse folder: a browser tab lists this machine's folders in the dialog; the foot's Add registers the typed one.
    await dialog.locator("[data-add-project-browse]").click();
    await expect(head.getByRole("heading", { name: "Browse folder" })).toBeVisible();
    const field = dialog.locator("[data-folder-browser-field]");
    await expect(field).toBeFocused();
    await field.fill("~/projects/typed-project");
    await expect(foot).toHaveAttribute("data-folder-browser-target", path.join(daemon.home, "projects", "typed-project"));
    await screenshot(page, "add-project-layout-browse");
    await foot.locator("[data-folder-browser-submit]").click();
    await expect(dialog).toHaveCount(0, { timeout: 20_000 }); // wait-ok: the core registers the folder and the dialog closes on the project
    await expect(page.locator("[data-project]", { hasText: "typed-project" })).toBeVisible({ timeout: 20_000 }); // wait-ok: the registered project's row
  } finally {
    daemon?.stop();
    engine.stop();
  }
});
