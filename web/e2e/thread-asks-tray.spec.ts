import { expect, test } from "@playwright/test";
import path from "node:path";
import { showTabOf, withControl } from "./daemon-actions";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { type FixtureLabel } from "./pane-fixture";
import { startWork, workFixture, workRepositoryReady } from "./session-work-fixture";
import { enterWorkspace } from "./wire";

// mission-123 asks-tray: the questions Hide found stand as a tray behind a
// session conversation's input box, each in the one sentence Hide AI wrote for
// it, the agent's own sentence without its Markdown marks on hover. The daemon labels the session's turn (the scripted
// provider answers with the ask the turn carries) and lays the question on its
// row, so the tray is drawn from the core's own `open_asks`.
test("a terminal session's conversation stands its question as a tray behind the input box, in Hide AI's sentence with the agent's own words on hover (mission-123 asks-tray) @platform", async ({ page }) => {
  // e2e: the tray's place against the box is the drawn layout of the real window, which jsdom does not lay out.
  test.setTimeout(180_000); // wait-ok: a fixture with an agent pane, a daemon and a labelled turn, started and stopped whole
  const engine = await startFixture({});
  let daemon: Daemon | undefined;
  try {
    const github = workFixture(engine);
    daemon = await startHided(engine, "thread-asks-tray", undefined, github.env);
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await workRepositoryReady(daemon.stateDir);
    await enterWorkspace(page, "fixture");
    const at = Date.now();
    github.clock(at, at);
    const question = "**시간 선택지:** `1일`로 할지 [문서](https://example.com/doc)를 볼지 정해 주세요.";
    const sentence = "만료 시간이 정해지지 않았어요. 1일로 할지 문서를 볼지 정해 주세요.";
    const label: FixtureLabel = { task: "시간 선택지 정리", at, cwd: path.join(engine.root, "fixture"), end: "question", reply: question, request: "시간 선택지 정리 요청", work: { missed: [{ kind: "ask", text: sentence, quote: question }], resolved: [] } };
    const { pane } = await startWork(engine, daemon, label);
    await withControl(daemon, (control) => showTabOf(control, pane));
    await page.locator(`[data-pane-conversation-toggle="${pane}"]`).click();
    const conversation = page.locator(`[data-pane-conversation="${pane}"]`);
    const tray = conversation.locator("[data-desk-thread-asks]");
    await expect(tray).toBeVisible({ timeout: 60_000 }); // wait-ok: the core's label worker read the turn and laid the question on the row
    const words = tray.locator("[data-desk-thread-ask-words]");
    await expect(words).toHaveText(sentence);
    await expect(words).toHaveAttribute("title", "시간 선택지: 1일로 할지 문서를 볼지 정해 주세요.");
    const [shown, box] = [(await tray.boundingBox())!, (await conversation.locator("[data-desk-composer-frame]").boundingBox())!];
    // As wide as the box, its bottom tucked under the box's top edge.
    expect([Math.round(shown.x), Math.round(shown.width)]).toEqual([Math.round(box.x), Math.round(box.width)]);
    expect(shown.y + shown.height).toBeGreaterThan(box.y);
    expect(shown.y + shown.height).toBeLessThan(box.y + box.height);
  } finally {
    daemon?.stop();
    engine.stop();
  }
});
