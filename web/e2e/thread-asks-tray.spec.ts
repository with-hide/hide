import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { installAgentRunner } from "./agent-pane";
import { focusPane, showTabOf, withControl } from "./daemon-actions";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { type FixtureLabel } from "./pane-fixture";
import { startWork, workFixture, workRepositoryReady } from "./session-work-fixture";
import { enterWorkspace, screenshot } from "./wire";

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

// mission-135 tray-views (Doop page `볼 것 더 잘 보이게 (12-07)`, candidate B ⑤ ⑥): the Views a session's agent opened
// that the operator has not looked at stand in the same tray as 볼 것, under the question, read from the pane head's
// `뷰 N` list; a press on one opens it as that list's row does, and it leaves the line, the head chip staying.
test("a session's conversation lists its agent's Views not looked at as 볼 것 under its question, opens one from its row and lets it leave (mission-135 tray-views) @platform", async ({ page }) => {
  // e2e: the View an agent opens is the core's, its 볼 것 the operator's look at it, which only the page, hided and the core cross.
  test.setTimeout(180_000); // wait-ok: a fixture with an agent pane, a daemon and a labelled turn, started and stopped whole
  await page.setViewportSize({ width: 1440, height: 900 });
  const engine = await startFixture({});
  let daemon: Daemon | undefined;
  try {
    const github = workFixture(engine);
    daemon = await startHided(engine, "thread-views-tray", undefined, github.env);
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await workRepositoryReady(daemon.stateDir);
    await enterWorkspace(page, "fixture");
    const at = Date.now();
    github.clock(at, at);
    const fixture = path.join(engine.root, "fixture");
    fs.writeFileSync(path.join(fixture, "01-hometax-data.md"), "# 홈택스 데이터\n");
    fs.writeFileSync(path.join(fixture, "02-vat-draft.md"), "# 부가세 초안\n");
    const question = "PR #3711을 지금 머지할지 정해 주세요.";
    const label: FixtureLabel = { task: "세무 자료 정리", at, cwd: fixture, end: "question", reply: question, request: "세무 자료 정리 요청", work: { missed: [{ kind: "ask", text: question, quote: question }], resolved: [] } };
    // The agent Hide starts runs `hide` commands as itself, as a real agent's open does.
    const runAs = installAgentRunner(engine, daemon.stateDir);
    const { pane } = await startWork(engine, daemon, label);
    const agent = runAs(pane);
    await withControl(daemon, (control) => showTabOf(control, pane));
    const conversation = page.locator(`[data-pane-conversation="${pane}"]`);
    await page.locator(`[data-pane-conversation-toggle="${pane}"]`).click();
    const tray = conversation.locator("[data-desk-thread-asks]");
    const ask = tray.locator("[data-desk-thread-ask-row]");
    await expect(ask).toBeVisible({ timeout: 60_000 }); // wait-ok: the core's label worker read the turn and laid the question on the row
    await screenshot(page, "tray-ask");

    // The agent opens two Views while the operator's keyboard is in the other pane.
    const other = engine.panes.find((one) => one !== pane)!;
    await withControl(daemon, (control) => focusPane(control, other));
    for (const file of ["01-hometax-data.md", "02-vat-draft.md"]) {
      const answer = await agent(["file", "open", file]);
      expect(answer.status, answer.out).toBe(0);
    }
    await withControl(daemon, (control) => showTabOf(control, pane));
    const chip = page.locator(`[data-pane-views="${pane}"]`);
    await expect(chip).toHaveAttribute("data-pane-views-unseen", "true");
    await chip.click();
    await expect(page.locator(`[data-pane-views-list="${pane}"] [data-desk-view-unseen]`)).toHaveCount(2);
    await screenshot(page, "pane-views-menu");
    await page.keyboard.press("Escape");

    // 볼 것 stands between the questions and the box, its newest View named with the rest counted.
    const head = tray.locator("[data-tray-views-head]");
    await expect(head).toHaveText("To look at 2·02-vat-draft.md +1 more");
    expect((await ask.boundingBox())!.y).toBeLessThan((await head.boundingBox())!.y);
    await screenshot(page, "tray-views-folded");
    await head.click();
    const rows = tray.locator("[data-tray-views-list] [data-desk-view-row]");
    await expect(rows).toHaveCount(2);
    await screenshot(page, "tray-views-open");

    // A press opens the View as the chip's row does; seen, it leaves the line, and the head chip still counts it.
    await rows.filter({ hasText: "01-hometax-data.md" }).click();
    await expect(page.locator('[data-view-tab-bar] [role="tab"][aria-selected="true"]')).toHaveAttribute("aria-label", /01-hometax-data\.md/);
    // The last one is its own row with nothing to fold (mission-135 tray-hierarchy, one-regular.html ①): a press opens it.
    await expect(head).toHaveText("To look at·02-vat-draft.md");
    await expect(head).toHaveAttribute("data-tray-head", "fixed");
    await expect(rows).toHaveCount(0);
    await expect(chip).toHaveText(/2 views/);
    await screenshot(page, "tray-views-opened-one");
    await head.click();
    await expect(tray.locator("[data-tray-views]")).toHaveCount(0);
    await expect(chip).not.toHaveAttribute("data-pane-views-unseen", "true");
    await screenshot(page, "tray-views-gone");
  } finally {
    daemon?.stop();
    engine.stop();
  }
});
