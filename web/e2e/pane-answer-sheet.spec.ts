import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { showTabOf, withControl } from "./daemon-actions";
import { paneInputLog, startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { type FixtureLabel } from "./pane-fixture";
import { startWork, workFixture, workRepositoryReady } from "./session-work-fixture";
import { enterWorkspace, screenshot } from "./wire";

// docs/ui-behavior/pane-asks.md, The sheet: a session's turn ends on three questions; two are answered on the sheet the
// pane's own row opens and sent as one message, which the agent's terminal receives once, and the third still waits.
// The daemon labels the turn, lays the questions on the row, reads why each was asked from the session's own record
// and types the message, so every step crosses the page, hided and the core.
test("answers two of a session's three questions on the pane's sheet in one message, and the third still waits @platform", async ({ page }) => {
  // e2e: what the terminal receives and which question is left are the core's, after a real field's keys and a real press.
  test.setTimeout(180_000); // wait-ok: a fixture with an agent pane, a daemon and a labelled turn, started and stopped whole
  const engine = await startFixture({});
  let daemon: Daemon | undefined;
  try {
    const github = workFixture(engine);
    daemon = await startHided(engine, "pane-answer-sheet", undefined, github.env);
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await workRepositoryReady(daemon.stateDir);
    await enterWorkspace(page, "fixture");
    const at = Date.now();
    github.clock(at, at);
    const asks = [
      { text: "결제는 토스와 카카오페이 중 무엇을 먼저 붙일까요?", quote: "어느 쪽을 먼저 할까요?" },
      { text: "상품 사진이 없는데 임시 그림으로 채울까요?", quote: "나머지는 임시 그림으로 채울까요?" },
      { text: "첫 화면을 이대로 공개해도 될까요?", quote: "이대로 공개할까요?", ask_type: "human_only" as const },
    ];
    const reply = `토스는 카드와 계좌이체가 한 번에 돼요. ${asks[0]!.quote}\n\n사진이 있는 상품은 9개예요. ${asks[1]!.quote}\n\n첫 화면이 됐어요. ${asks[2]!.quote}`;
    const label: FixtureLabel = { task: "쇼핑몰 만들기", at, cwd: path.join(engine.root, "fixture"), end: "question", reply, request: "쇼핑몰 첫 버전 만들기", work: { missed: asks.map((ask) => ({ kind: "ask" as const, ...ask })), resolved: [] } };
    const { pane } = await startWork(engine, daemon, label);
    await withControl(daemon, (control) => showTabOf(control, pane));
    const row = page.locator(`[data-pane-ask-open="${pane}"]`);
    await expect(row).toBeVisible({ timeout: 60_000 }); // wait-ok: the core's label worker read the turn and laid the questions on the row
    const lead = page.locator("[data-pane-ask-lead]");
    await expect(lead).toHaveText("To check 3");
    const log = paneInputLog(engine.root, pane);
    const before = fs.readFileSync(log, "utf8").length;
    const typed = () => fs.readFileSync(log, "utf8").slice(before);

    await row.click();
    const sheet = page.locator(`[data-pane-ask-sheet="${pane}"]`);
    const field = sheet.locator("[data-pane-answer-field]");
    await expect(field).toBeFocused();
    await expect(sheet.locator("[data-pane-ask-why-words]")).toHaveText(`토스는 카드와 계좌이체가 한 번에 돼요. ${asks[0]!.quote}`);
    await screenshot(page, "answer-sheet-open");
    await page.keyboard.insertText("토스 먼저요");
    await page.keyboard.press("Enter");
    await expect(field).toBeFocused();
    await expect(field).toHaveValue("");
    await sheet.locator("[data-pane-answer-leave]").click();
    await expect(sheet.locator("[data-pane-answer-words]")).toHaveText(["토스 먼저요", "Please decide this yourself"]);
    await expect(sheet.locator("[data-pane-answer-leave]"), "only a person can say whether to publish").toHaveCount(0);
    expect(typed(), "nothing reaches the terminal before Send").toBe("");
    await screenshot(page, "answer-sheet-two");
    await sheet.locator("[data-pane-answer-send]").click();

    await expect(sheet).toHaveCount(0);
    await expect.poll(typed).toContain("Please decide this yourself");
    const count = (words: string) => typed().split(words).length - 1;
    expect([count(asks[0]!.text), count("토스 먼저요"), count(asks[1]!.text), count(asks[2]!.text)]).toEqual([1, 1, 1, 0]);
    // The third question alone still asks, and the sheet opens on it.
    await expect(lead).toHaveText("To check");
    await expect(page.locator("[data-pane-ask-text]")).toHaveText(asks[2]!.text);
    await screenshot(page, "answer-sheet-left");
  } finally {
    daemon?.stop();
    engine.stop();
  }
});
