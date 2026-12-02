import path from "node:path";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { startFixture } from "./engine-fixture";
import { labelAgentPane, startAgentIn } from "./fixture-agents";
import { startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace } from "./wire";

// A session's one name (docs/ui-behavior/sidebar.md, agent-panes.md and
// workspace.md): an agent row's and a pane head's `Rename…` and an Agent
// tab's Rename each turn the name in its place into a field, Enter names the
// session, and its row, its pane head and its tab all show that name.

/** A crop around `parts` for the pull request's evidence, written only when the run asks for screenshots. */
async function shot(page: Page, name: string, ...parts: Locator[]): Promise<void> {
  const dir = process.env.HIDE_E2E_SCREENSHOT_DIR;
  if (!dir) return;
  const boxes = (await Promise.all(parts.map((part) => part.boundingBox()))).filter((box): box is NonNullable<typeof box> => box !== null);
  const left = Math.max(0, Math.min(...boxes.map((box) => box.x)) - 8);
  const top = Math.max(0, Math.min(...boxes.map((box) => box.y)) - 8);
  const right = Math.max(...boxes.map((box) => box.x + box.width)) + 8;
  const bottom = Math.max(...boxes.map((box) => box.y + box.height)) + 8;
  await page.screenshot({ path: path.join(dir, `${name}.png`), clip: { x: left, y: top, width: right - left, height: bottom - top } });
}

test("a session renamed from its row, its pane head and its tab shows that name in each", async ({ page }) => {
  test.setTimeout(120_000);
  const fixture = await startFixture({ agents: false });
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(fixture, "session-rename");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    const [first, second] = fixture.panes;
    for (const [pane, task] of [[first, "결제 화면 오류 고치기"], [second, "로그인 테스트 정리"]] as const) {
      await startAgentIn(fixture, daemon, pane);
      await labelAgentPane(fixture, daemon, pane, { task });
    }
    await page.locator(`[data-pane-view="${first}"]`).click({ position: { x: 30, y: 60 } });
    const row = page.locator(`nav[data-sidebar] li[data-pane="${first}"]`).first();
    const head = page.locator(`[data-pane-view="${first}"] header`);
    const tab = page.locator(`[data-tab="${fixture.tab}"]`);
    const menuItem = (id: string) => page.locator(`[role="menu"] [data-menu-item="${id}"]`);
    const shown = async (name: string) => {
      for (const place of [row, head, tab]) await expect(place).toContainText(name, { timeout: 15_000 });
    };
    const enter = async (field: Locator, name: string, crop: string, ...parts: Locator[]) => {
      await expect(field).toBeFocused();
      await field.fill(name);
      await shot(page, crop, ...parts);
      await field.press("Enter");
      await expect(field).toHaveCount(0);
      await shown(name);
    };
    await shown("결제 화면 오류 고치기");

    await row.click({ button: "right" });
    await expect(menuItem("rename_session")).not.toHaveAttribute("data-disabled");
    await shot(page, "1-row-menu", row, page.getByRole("menu"));
    await menuItem("rename_session").click();
    await enter(row.locator("[data-session-renaming]"), "결제 버그 고치기", "1-row-field", row);

    await page.locator(`[data-pane-menu="${first}"]`).click();
    await shot(page, "2-head-menu", head, page.getByRole("menu"));
    await menuItem("rename_session").click();
    await expect(head.locator("[data-session-renaming]")).toHaveValue("결제 버그 고치기");
    await enter(head.locator("[data-session-renaming]"), "결제 버그 마무리", "2-head-field", head);

    await tab.click({ button: "right" });
    await menuItem("rename_tab").click();
    await enter(page.locator('[data-renaming="true"]'), "결제 배포 준비", "3-tab-field", tab);
    await shot(page, "4-result", row, head, tab);
    await expect(page.locator(`nav[data-sidebar] li[data-pane="${second}"]`).first()).toContainText("로그인 테스트 정리");
    await page.reload();
    await shown("결제 배포 준비");

    // An empty name takes the session back to its automatic name.
    await row.click({ button: "right" });
    await menuItem("rename_session").click();
    await row.locator("[data-session-renaming]").fill("");
    await row.locator("[data-session-renaming]").press("Enter");
    await shown("결제 화면 오류 고치기");
  } finally {
    daemon?.stop();
    fixture.stop();
  }
});
