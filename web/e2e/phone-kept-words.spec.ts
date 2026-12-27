// Words said with no link (docs/ui-behavior/phone-app/reply.md; mission-186), on the built phone page over its real storage: the app is
// loaded again with the link still gone, as a phone does on its own, and what was said stands there and goes once. `later.test.ts` holds
// every way the link can be cut.
import { expect, type Browser, type BrowserContext, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { startLoopbackRelay } from "./loopback-relay";
import { claudeProjects } from "./pane-fixture";
import { pairPhone, phoneRow } from "./phone-pair";
import { atRest, keptOnDisk, pairRelay, relayTest as test } from "./phone-relay-fixture";
import { screenshot } from "./wire";

test.use({ viewport: { width: 393, height: 852 }, deviceScaleFactor: 2, locale: "ko-KR", hasTouch: true, isMobile: true });

const ROW = '[data-phone-agent="test-device|pane-one"]';
const FIRST = "좋아요, 간단한 쪽으로요";
const SECOND = "끝나면 PR도 올려 줘";
const said = (page: Page, words: string) => page.locator('[data-desk-thread-line="user"]').filter({ hasText: words });
const say = async (page: Page, words: string) => {
  await page.locator("[data-phone-reply]").fill(words);
  await page.locator("[data-phone-send]").tap();
  await expect(page.locator("[data-phone-reply]")).toHaveValue("");
};
/** The network is back, which the phone tries at once rather than at its next retry. */
const online = (page: Page) => page.evaluate(() => { window.dispatchEvent(new Event("online")); });
const open = async (page: Page) => { await page.locator(ROW).tap(); await atRest(page); };

test("words said with no link stand through the app closed and opened, go once in their order, and ask once the agent moved on", async ({ page, relay }) => {
  Object.assign(relay.state, { answer: true, session: "one", inputs: "run-1", spoken: [{ id: 1, who: "agent", text: "고친 방법이 두 가지예요. 간단한 쪽으로 할까요?", truncated: false, at_ms: 1_000 }] });
  await pairRelay(page, relay);
  await open(page);
  await expect(page.getByText("간단한 쪽으로 할까요?")).toBeVisible();
  relay.state.offline = true;
  relay.disconnect();
  await expect(page.locator("[data-phone-detail] [data-phone-link-dot]")).toBeVisible();
  await say(page, FIRST);
  await say(page, SECOND);
  for (const words of [FIRST, SECOND]) await expect(said(page, words).locator('[data-sending="true"]')).toBeVisible();
  await screenshot(page, "phone-kept-words");
  await expect.poll(async () => (await keptOnDisk(page)).lists).toBeGreaterThan(1);
  expect((await keptOnDisk(page)).words).not.toContain(SECOND);

  // The app is opened again with the link still gone.
  await page.reload();
  await open(page);
  for (const words of [FIRST, SECOND]) await expect(said(page, words).locator('[data-sending="true"]')).toBeVisible();
  relay.state.offline = false;
  await online(page);
  await expect.poll(() => relay.appliedInputs).toEqual([FIRST, SECOND]);
  await expect(page.locator('[data-sending="true"]')).toHaveCount(0);

  // The computer wrote it, and the link was lost with its answer.
  relay.state.dropInputReply = true;
  await say(page, "하나 더");
  await expect.poll(() => relay.appliedInputs.at(-1)).toBe("하나 더");
  relay.state.dropInputReply = false;
  relay.state.offline = false;
  await online(page);
  await expect(said(page, "하나 더").locator('[data-sending="false"]')).toBeVisible();
  expect(relay.appliedInputs).toHaveLength(3);

  // While the next one waits the agent says something else.
  relay.state.offline = true;
  relay.disconnect();
  await expect(page.locator("[data-phone-detail] [data-phone-link-dot]")).toBeVisible();
  await say(page, "그걸로 해 주세요");
  relay.state.stand = "two";
  relay.state.offline = false;
  await online(page);
  const asks = said(page, "그걸로 해 주세요").locator("[data-sent-asks]");
  await expect(asks).toBeVisible();
  expect(relay.appliedInputs).toHaveLength(3);
  await screenshot(page, "phone-kept-words-asks");
  await asks.getByRole("button", { name: "보내기" }).tap();
  await expect.poll(() => relay.appliedInputs.at(-1)).toBe("그걸로 해 주세요");
  await expect(asks).toHaveCount(0);
});

/** What the pane's agent was given to read, each of `words` as often as it was typed. */
const typed = (log: string, words: readonly string[]) => { const given = fs.existsSync(log) ? fs.readFileSync(log, "utf8") : ""; return words.map((one) => given.split(one).length - 1); };

// What the rule rests on is the computer's: that an agent nobody spoke to stands where it stood after Hide restarted, that Hide then no
// longer knows the request it had typed, and that an agent that says more moves its conversation though its state is the same.
test("a real computer whose Hide restarted meanwhile types words said with no link once, and one it may have typed before, or that the agent spoke after, is asked about", async ({ browser }: { browser: Browser }) => {
  test.setTimeout(150_000); // wait-ok: the stand-ins, two starts of the daemon and a paired phone precede the checks.
  const fixture = await startFixture();
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  let context: BrowserContext | null = null;
  try {
    daemon = await startHided(fixture, "phone-kept-words", undefined, relay.env);
    const paired = await pairPhone(browser, daemon, relay, { locale: "ko-KR", viewport: { width: 393, height: 852 } });
    context = paired.context;
    const phone = paired.phone;
    await (await phoneRow(phone, fixture.panes[0])).tap();
    await atRest(phone);
    await expect(phone.locator("[data-phone-conversation]")).toBeVisible();
    const away = phone.locator("[data-phone-detail] [data-phone-link-dot]");
    let back = relay.cutPhones();
    await expect(away).toBeVisible();
    await say(phone, "first words");
    await say(phone, "second words");
    daemon = await daemon.restart();
    expect(typed(fixture.inputLogs[0], ["first words", "second words"])).toEqual([0, 0]);
    await expect.poll(relay.rooms).toBe(1);
    back();
    await online(phone);
    await expect.poll(() => typed(fixture.inputLogs[0], ["first words", "second words"])).toEqual([1, 1]);
    await expect(phone.locator('[data-sending="true"], [data-sent-asks]')).toHaveCount(0);

    // Typed, and neither the answer nor the memory of it is left.
    const release = relay.holdAnswers();
    await say(phone, "third words");
    await expect.poll(() => typed(fixture.inputLogs[0], ["third words"])).toEqual([1]);
    back = relay.cutPhones();
    release();
    daemon = await daemon.restart();
    await expect.poll(relay.rooms).toBe(1);
    back();
    await online(phone);
    await expect(said(phone, "third words").locator('[data-sent-asks="unsure"]')).toBeVisible();
    expect(typed(fixture.inputLogs[0], ["third words"])).toEqual([1]);

    // A Hide that just started lists no agent for a moment, and the field is off while the list has none.
    await expect(phone.locator("[data-phone-reply]")).toBeEnabled();
    // The agent goes on while the phone is away, in the state it was in.
    back = relay.cutPhones();
    await expect(away).toBeVisible();
    await say(phone, "fourth words");
    const more = { sessionId: "fixture-one", timestamp: new Date().toISOString(), type: "assistant", message: { role: "assistant", id: "msg_more", content: [{ type: "text", text: "Shall I delete the database?" }] } };
    fs.appendFileSync(path.join(claudeProjects(fixture), "e2e", "fixture-one.jsonl"), `${JSON.stringify(more)}\n`);
    back();
    await online(phone);
    await expect(said(phone, "fourth words").locator('[data-sent-asks="true"]')).toBeVisible();
    await expect(phone.getByText("Shall I delete the database?")).toBeVisible();
    expect(typed(fixture.inputLogs[0], ["fourth words"])).toEqual([0]);
  } finally {
    await context?.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});
