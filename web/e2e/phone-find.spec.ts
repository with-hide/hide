// The find over a session's conversation on the phone (docs/ui-behavior/phone-app.md) against a real computer: it searches the
// agent's whole record, a hit far behind the page the phone holds brings the conversation around it, older pages go on from there,
// and 최신으로 comes back to where the session is. A picture pasted into the agent's own input, which only that record holds, is
// drawn in the same conversation, and what it says while the phone shows the terminal is told new on the way back. What each press shows is held by the unit tests (`find.test.tsx`, `sessionFind.test.ts`).
import { expect, test, type BrowserContext } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { agentIn, withControl } from "./daemon-actions";
import { startFixture } from "./engine-fixture";
import { startLoopbackRelay } from "./loopback-relay";
import { startHided, type Daemon } from "./hided-fixture";
import { claudeProjects } from "./pane-fixture";
import { pairPhone, phoneRow } from "./phone-pair";
import { screenshot } from "./wire";
import { pressHeadRow } from "./phone-head";

/** A one-pixel PNG. */
const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const FIRST = "세션 만료는 자정이에요.";
const LAST = "만료 계산을 고쳤어요.";

/** A record of 400 answers as Claude Code writes it: the words found are in the third and the last, and a pasted picture stands before the last. */
function record(): string {
  let at = Date.parse("2026-12-05T09:00:00Z");
  const line = (body: object) => JSON.stringify({ sessionId: "fixture-one", timestamp: new Date((at += 1000)).toISOString(), ...body });
  const said = (text: string, index: number) => line({ type: "assistant", message: { role: "assistant", id: `msg_${index}`, content: [{ type: "text", text }] } });
  const answers = Array.from({ length: 400 }, (_, index) => said(index === 3 ? FIRST : `답 ${index} ${"가".repeat(200)}`, index));
  const pasted = line({ type: "user", origin: { kind: "human" }, message: { role: "user", content: [{ type: "image", source: { type: "base64", media_type: "image/png", data: PIXEL } }, { type: "text", text: "이 화면 봐 줘" }] } });
  return [...answers, pasted, said(LAST, 400), line({ type: "system", subtype: "turn_duration", isSidechain: false, isMeta: false })].map((one) => `${one}\n`).join("");
}

test("the phone finds words anywhere in a session's record and draws a picture pasted into it", async ({ browser }) => {
  test.setTimeout(150_000); // wait-ok: the stand-ins, the daemon's startup and a paired phone precede the checks.
  const fixture = await startFixture();
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  let context: BrowserContext | null = null;
  try {
    daemon = await startHided(fixture, "phone-find", undefined, relay.env);
    const [pane] = fixture.panes;
    fs.appendFileSync(path.join(claudeProjects(fixture), "e2e", "fixture-one.jsonl"), record());
    await withControl(daemon, (control) => control.until((rest) => agentIn(rest, pane)?.session_id === "fixture-one" || undefined, "the first agent's session"));
    const paired = await pairPhone(browser, daemon, relay, { locale: "ko-KR", viewport: { width: 393, height: 852 } });
    context = paired.context;
    const phone = paired.phone;
    await (await phoneRow(phone, pane)).tap();
    const conversation = phone.locator("[data-phone-conversation]");
    await expect(conversation).toContainText(LAST);
    await expect(conversation.locator("[data-desk-thread-image]")).toBeVisible();
    await screenshot(phone, "phone-pasted-picture");

    await pressHeadRow(phone, "[data-phone-find-open]");
    await expect(phone.locator("[data-phone-find-term]")).toBeFocused();
    await phone.locator("[data-phone-find-term]").fill("만료");
    await phone.locator("[data-phone-find-term]").press("Enter");
    const count = phone.locator("[data-phone-find-count]");
    const lit = conversation.locator("[data-markdown-lit]");
    await expect(count).toHaveText("1/2");
    await expect(lit).toBeInViewport();
    await screenshot(phone, "phone-find");
    await phone.locator('[data-phone-find-step="older"]').tap();
    await expect(count).toHaveText("2/2");
    await expect(conversation).toContainText(FIRST);
    await expect(conversation).not.toContainText(LAST);
    await expect(lit).toBeInViewport();
    await screenshot(phone, "phone-find-older");

    // The bar closed, the words found stay, and one press comes back to the newest.
    await phone.locator("[data-phone-find-close]").tap();
    await expect(conversation).toContainText(FIRST);
    await phone.locator("[data-thread-latest]").tap();
    await expect(conversation).toContainText(LAST);
    await expect(phone.locator("[data-thread-latest]")).toHaveCount(0);

    // What was said while the terminal's tab stood, which the computer reads only once the conversation is back, stands under the line
    // over the new words (mission-186).
    await phone.locator('[data-phone-view="terminal"]').tap();
    await expect(phone.locator("[data-phone-scrollback]")).toBeVisible();
    fs.appendFileSync(path.join(claudeProjects(fixture), "e2e", "fixture-one.jsonl"), `${JSON.stringify({ sessionId: "fixture-one", timestamp: "2026-12-05T10:00:00Z", type: "assistant", message: { role: "assistant", id: "msg_501", content: [{ type: "text", text: "터미널을 보는 동안 한 말" }] } })}\n`);
    await phone.locator('[data-phone-view="conversation"]').tap();
    await expect(conversation).toContainText("터미널을 보는 동안 한 말");
    await expect(conversation.locator("[data-conversation-new-words]")).toHaveCount(1);
  } finally {
    await context?.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});
