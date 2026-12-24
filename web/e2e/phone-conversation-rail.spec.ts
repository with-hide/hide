// The phone draws an agent's conversation with the desktop's messages and activity rail (mission-131 phone-rail): on a
// 402-point phone a finished turn's one line opens to its run, its words between calls, a new session, a letter out
// and its answer in and that session's end on one rail (frame dqk_SRhC8M), with nothing clipped, nothing on top of
// anything, and every press in it at least a finger's height. A component test draws the same parts but has no layout to measure.
import { expect, test, type BrowserContext, type Locator } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { agentIn, withControl } from "./daemon-actions";
import { startFixture } from "./engine-fixture";
import { startLoopbackRelay } from "./loopback-relay";
import { startHided, type Daemon } from "./hided-fixture";
import { claudeProjects } from "./pane-fixture";
import { pairPhone, phoneRow } from "./phone-pair";
import { screenshot } from "./wire";

/** An iPhone 16 Pro's screen, the narrowest the phone app is drawn for now. */
const PHONE = { width: 402, height: 874 };
/** `--size-touch-target`. */
const TOUCH = 44;

/**
 * One finished turn of the first agent's Claude session, as Claude Code records it: each record a second after the one
 * before. Its spawn printed `child`, the fixture's second agent, as the session it started.
 */
function turn(child: string): object[] {
  let at = Date.parse("2026-12-05T09:00:00Z");
  const record = (body: object) => ({ sessionId: "fixture-one", timestamp: new Date((at += 1000)).toISOString(), ...body });
  const said = (content: unknown[]) => record({ type: "assistant", message: { role: "assistant", content } });
  const call = (id: string, name: string, input: object, result: string) => [
    said([{ type: "tool_use", id, name, input }]),
    record({ type: "user", message: { role: "user", content: [{ type: "tool_result", tool_use_id: id, content: result }] } }),
  ];
  const told = (text: string) => record({ type: "user", message: { role: "user", content: text } });
  return [
    record({ type: "user", origin: { kind: "human" }, message: { role: "user", content: "로그인 만료 버그 고쳐 주고, 고치면 리뷰 세션 하나 띄워서 봐 달라고 해 줘" } }),
    said([{ type: "thinking", thinking: "만료 시간을 어디서 읽는지부터 본다.", signature: "" }]),
    ...call("t1", "Grep", { pattern: "expires_at" }, "web/src/auth.ts"),
    ...call("t2", "Read", { file_path: "web/src/auth.ts" }, "export const expiry = …"),
    ...call("t3", "Edit", { file_path: "web/src/auth.ts", old_string: "expires_at", new_string: "expires_at * 1000" }, "ok"),
    ...call("t4", "Bash", { command: "pnpm --dir web test auth" }, "1 passed"),
    said([{ type: "text", text: "원인을 찾았어요. 세션 만료 시간을 초가 아니라 밀리초로 읽고 있었어요. 고쳤고 테스트도 통과했어요." }]),
    ...call("h1", "Bash", { command: "hide agent spawn --parent here --name agent-two --intent review --kind claude" }, JSON.stringify({ ok: true, value: { agent_id: child } })),
    ...call("h2", "Bash", { command: 'hide letter send agent-two --intent review --kind request --body "auth.ts 만료 계산 고친 거 리뷰해 줘. 테스트는 통과했어요."' }, "sent"),
    told("Hide letter letter-9 from agent-two (claude) [report]\n리뷰 끝났어요. 만료가 0일 때 바로 로그아웃되는 경우 하나만 고치면 돼요.\nFull letter: hide letter show letter-9\n"),
    told("🦉 Hide 진행: ✓ agent-two"),
    ...call("t5", "Edit", { file_path: "web/src/auth.ts", old_string: "ttl", new_string: "ttl || refresh()" }, "ok"),
    ...call("t6", "Bash", { command: "pnpm --dir web test auth" }, "2 passed"),
    said([{ type: "text", text: "리뷰 지적까지 반영했어요. 만료가 0이면 이제 새 토큰을 받아요. PR을 열어 둘게요." }]),
    record({ type: "system", subtype: "turn_duration", isSidechain: false, isMeta: false }),
  ];
}

/** Whether two boxes share any area. */
// The conversation stands each row at a whole pixel of its measured height (the desktop's `ThreadView`), so a step may reach
// under a pixel into the next row's; anything past a pixel is a step standing on another.
const SUBPIXEL = 1;
const overlap = (a: Box, b: Box) => a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height - SUBPIXEL && b.y < a.y + a.height - SUBPIXEL;
type Box = { x: number; y: number; width: number; height: number };
const boxOf = async (locator: Locator): Promise<Box> => (await locator.boundingBox())!;

test("the phone draws a conversation on the desktop's rail at 402 points, unclipped and pressable", async ({ browser }) => {
  test.setTimeout(150_000); // wait-ok: the stand-ins, the daemon's startup and a paired phone precede the checks.
  const fixture = await startFixture({ family: true });
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  let context: BrowserContext | null = null;
  try {
    daemon = await startHided(fixture, "phone-conversation-rail", undefined, relay.env);
    const [pane, second] = fixture.panes;
    const shown = await fixture.runAs(second)(["agent", "show", "here"]);
    const child = (JSON.parse(shown.out.trim().split("\n").at(-1) ?? "null") as { value?: { id?: string } } | null)?.value?.id;
    expect(child, shown.out).toMatch(/^agent-/);
    fs.appendFileSync(path.join(claudeProjects(fixture), "e2e", "fixture-one.jsonl"), turn(child!).map((record) => `${JSON.stringify(record)}\n`).join(""));
    await withControl(daemon, (control) => control.until((rest) => agentIn(rest, pane)?.session_id === "fixture-one" || undefined, "the first agent's session"));
    const paired = await pairPhone(browser, daemon, relay, { locale: "ko-KR", viewport: PHONE });
    context = paired.context;
    const phone = paired.phone;
    await (await phoneRow(phone, pane)).tap();
    const conversation = phone.locator("[data-phone-conversation]");
    const steps = conversation.locator("[data-rail-mark]");
    // My words, then the agent's one message: its run, its words between calls, the new session, the letter out, the
    // answer in and that session's end on one rail (frame dqk_SRhC8M); its closing words stand off it.
    const expected = ["step down", "step up down", "new up down", "letter up down", "letter up down", "done up"];
    // The turn has reached the phone once its closing words are drawn; finished, its steps stand folded in one line,
    // which a tap opens.
    await expect(conversation.getByText("PR을 열어 둘게요")).toBeVisible();
    await conversation.locator('[data-conversation-turn-trail="folded"] button').first().tap();
    expect(await steps.evaluateAll((all) => all.map((step) => `${step.getAttribute("data-rail-mark")} ${step.getAttribute("data-rail-link")}`))).toEqual(expected);
    // The ask is a message of mine (the fixture's session had words before it), and the agent's answer is one message under
    // one head.
    await expect(conversation.locator('[data-desk-message="me"]', { hasText: "로그인 만료 버그" })).toHaveCount(1);
    const after = await conversation.locator("[data-thread-row]").evaluateAll((rows) => {
      const ask = rows.findIndex((row) => row.textContent?.includes("로그인 만료 버그"));
      return rows.slice(ask + 1).map((row) => `${row.querySelector("[data-desk-message]")?.getAttribute("data-desk-message")}${row.querySelector("[data-desk-message-head]") ? " head" : ""}`);
    });
    expect(after.filter((row) => row.endsWith("head"))).toEqual(["agent head"]);
    expect(after[0]).toBe("agent head");
    // Nothing reaches past the screen's sides, and the page never scrolls sideways.
    expect(await phone.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0);
    // The conversation draws each row where its measured height puts it, so the steps are read once every row has been
    // measured and none stands on the one before.
    await expect.poll(() => steps.evaluateAll((all) => all.map((step) => step.getBoundingClientRect()).some((box, at, boxes) => at > 0 && box.top < boxes[at - 1]!.bottom - 1))).toBe(false);
    // Every step and its mark are read in one frame, so a list still settling cannot set one against the other.
    const placed = await steps.evaluateAll((all) => all.map((step) => {
      const rect = (element: Element) => { const { x, y, width, height } = element.getBoundingClientRect(); return { x, y, width, height }; };
      return { box: rect(step), gutter: rect(step.querySelector("[data-rail-gutter]")!) };
    }));
    const boxes = placed.map(({ box }) => box);
    for (const [index, box] of boxes.entries()) {
      expect(box.x, `step ${index} starts on the screen`).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width, `step ${index} ends on the screen`).toBeLessThanOrEqual(PHONE.width);
      // Each step stands below the one before, never on it.
      if (index > 0) expect(overlap(boxes[index - 1]!, box), `step ${index} clear of step ${index - 1}`).toBe(false);
    }
    // A step's words are not cut: each line of the rail is as wide as its words need.
    const cut = await steps.evaluateAll((all) => all.flatMap((step) => Array.from(step.querySelectorAll<HTMLElement>("p, span")).filter((part) => part.scrollWidth > part.clientWidth + 1 && getComputedStyle(part).textOverflow !== "ellipsis").map((part) => part.textContent)));
    expect(cut).toEqual([]);
    // Each mark sits in its gutter, beside its words and inside its step.
    for (const { box: outer, gutter } of placed) {
      expect(gutter.x).toBeGreaterThanOrEqual(outer.x);
      expect(gutter.y + gutter.height).toBeLessThanOrEqual(outer.y + outer.height + 0.5);
    }

    // Every press in the conversation is at least a finger's height: the letters that open in place, the new session
    // and the session names that open that session's conversation.
    const presses = conversation.locator("button");
    expect(await presses.count()).toBeGreaterThanOrEqual(5);
    for (const press of await presses.all()) {
      const box = await boxOf(press);
      expect(box.height, `${await press.getAttribute("aria-label") ?? await press.textContent()} is a finger's height`).toBeGreaterThanOrEqual(TOUCH - 0.5);
    }
    // The pictures keep this turn, from my ask to the end of the conversation: the fixture's session had words of its own
    // before it, which are not this turn's. The page is drawn tall enough for the whole turn, after the measures
    // at the phone's own height.
    await phone.setViewportSize({ width: PHONE.width, height: PHONE.height * 2 });
    // The turn's top and bottom are read in one frame, once the last row is scrolled into the taller page.
    const [top, bottom] = await conversation.locator("[data-thread-row]").evaluateAll(async (rows) => {
      rows.at(-1)!.scrollIntoView({ block: "end" });
      await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      const ask = rows.find((row) => row.textContent?.includes("로그인 만료 버그"))!.getBoundingClientRect();
      return [ask.top, rows.at(-1)!.getBoundingClientRect().bottom];
    });
    const turnClip = { x: 0, y: top!, width: PHONE.width, height: bottom! - top! };
    for (const colorScheme of ["light", "dark"] as const) {
      await phone.emulateMedia({ colorScheme });
      // The colours ease to the new scheme from the next frame; the picture waits until they arrive.
      await phone.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
      await phone.waitForFunction(() => document.getAnimations().every((animation) => animation.playState !== "running"));
      await screenshot(phone, `phone-conversation-rail-${colorScheme}`, turnClip);
    }

    // A letter opens in place, and the new session's line opens that session's conversation.
    const letter = conversation.locator('[data-conversation-letter="sent"]');
    await letter.locator("button[aria-expanded]").tap();
    await expect(letter.locator("[data-letter-text]")).toContainText("테스트는 통과했어요");
    await conversation.locator('[data-desk-hide-part="spawn"] button').tap();
    await expect(phone.locator(`[data-phone-detail$="|${second}"]`)).toBeVisible();
  } finally {
    await context?.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});
