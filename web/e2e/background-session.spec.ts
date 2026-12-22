// An agent whose conversation Claude Code moved to a background session (`/bg` or `←`), on a real isolated engine and
// daemon. Claude Code runs every background session under the pane that started its supervisor first, so another
// pane's process runs the commands of this one: what such a command opens is to look at on the row of the agent whose
// conversation the session is, and that agent's conversation goes on from the session's record. No cheaper layer
// observes both ends: the session's name goes from the command's environment through the `hide` command and hided to
// the core, and which pane the conversation left is read from Claude Code's own record.
import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startFixture } from "./engine-fixture";
import { sessionIn, setAgentState } from "./fixture-agents";
import { startHided, type Daemon } from "./hided-fixture";
import { claudeProjects, continueFixtureTranscript, writeFixtureTranscript } from "./pane-fixture";
import { enterWorkspace, screenshot, showTasks } from "./wire";

test.describe.configure({ timeout: 180_000 }); // wait-ok: starting the isolated engine and hided and the two fixture agents, as the sibling specs bound it
test.use({ locale: "ko-KR" });

const BACKGROUND = "3b5dbf2a-da06-4498-9da9-4580b261e3cf";

test("a file a background session opens is to look at on the agent whose conversation it is, and that conversation goes on from its record @platform", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  const fixture = await startFixture({ family: true });
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(fixture, "background-session");
    const live = daemon;
    const [moved, other] = fixture.panes;
    fs.writeFileSync(path.join(fixture.root, "fixture", "day3.md"), "# Day 3\n");

    // The agent's turn ends in its own session, then its conversation goes on in the background session.
    await setAgentState(live, moved, "working");
    const session = await sessionIn(live, moved);
    continueFixtureTranscript(fixture, session, { task: "Day 3 강의 덱 제작", progress: "덱 초안을 만들었어요" });
    const record = { type: "continued-in", timestamp: "2026-10-01T09:01:03Z", sessionId: session, continuedInSessionId: BACKGROUND };
    fs.appendFileSync(path.join(claudeProjects(fixture), "e2e", `${session}.jsonl`), `${JSON.stringify(record)}\n`);
    writeFixtureTranscript(claudeProjects(fixture), BACKGROUND, { task: "표지 사진 교체", progress: "표지를 바꿨어요" });
    await setAgentState(live, moved, "idle");

    await page.goto(`${live.origin}/#token=${live.token}`);
    await enterWorkspace(page, "fixture");
    await page.locator(`nav[data-sidebar] [data-pane="${moved}"]`).first().click();
    await expect(page.locator(`[data-pane-connection-pane="${moved}"][data-pane-connection="in_background"]`)).toBeVisible({ timeout: 30_000 }); // wait-ok: the core reading the session's record after the agent rested

    // Its conversation reads the background session's record, whose words the pane's own session does not hold.
    await page.locator(`[data-pane-conversation-toggle="${moved}"]`).click();
    const cover = page.locator(`[data-pane-conversation="${moved}"]`);
    await expect(cover.locator('[data-desk-thread-line="user"]').filter({ hasText: "표지 사진 교체" })).toBeVisible({ timeout: 30_000 }); // wait-ok: the node reading the session record into the thread
    await expect(cover).not.toContainText("Day 3 강의 덱 제작");
    await screenshot(page, "background-session-conversation");

    // The other pane started the supervisor, so its process tree runs the background session's command.
    const opened = await fixture.runAs(other)(["file", "open", "day3.md"], {
      env: { CLAUDE_JOB_DIR: path.join(fixture.root, "jobs", BACKGROUND.slice(0, 8)), CLAUDE_CODE_SESSION_ID: BACKGROUND },
    });
    expect(opened.status, opened.out).toBe(0);
    const tasks = await showTasks(page);
    await expect(tasks.locator(`[data-task-row="${moved}"] [data-look-chip]`)).toContainText("day3.md");
    const listed = await fixture.runAs(other)(["view", "list", "--json"]);
    const view = (JSON.parse(listed.out).result.views as { view_id: string; openers: { pane_id?: string; here: boolean }[] }[])
      .find((one) => one.openers.length > 0);
    expect(view?.openers).toEqual([expect.objectContaining({ pane_id: moved, here: false })]);
    await screenshot(page, "background-session-view");
  } finally {
    daemon?.stop();
    fixture.stop();
  }
});
