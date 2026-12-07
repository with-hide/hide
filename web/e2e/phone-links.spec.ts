// A web link in an agent's words opens outside the phone page: a tap reaches the browser, which opens it in a new tab
// while the phone page stays. A component test draws the anchor but cannot see the tab open.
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

/** A web page the agent's words link to; its tab is answered here, never from the network. */
const PAGE = "https://example.com/read/0/108577";

test("a tap on a web link in the phone's conversation opens it in a new tab, its words kept", async ({ browser }) => {
  test.setTimeout(120_000); // wait-ok: the stand-ins, the daemon's startup and a paired phone precede the taps.
  const fixture = await startFixture();
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  let context: BrowserContext | null = null;
  try {
    daemon = await startHided(fixture, "phone-links", undefined, relay.env);
    const pane = fixture.panes[0]!;
    // One more finished turn of the first agent's Claude session, its answer holding the three forms of a web link.
    const answer = ["메일 세 통을 찾았습니다.", "", `- 주소만: ${PAGE}?bare`, `- 꺾쇠: <${PAGE}?angle>`, `- 글: [${PAGE}?words](${PAGE}?words)`].join("\n");
    const records = [
      { type: "user", sessionId: "fixture-one", timestamp: "2026-10-01T09:05:00Z", origin: { kind: "human" }, message: { role: "user", content: "메일 링크 보여줘" } },
      { type: "assistant", sessionId: "fixture-one", timestamp: "2026-10-01T09:05:01Z", message: { role: "assistant", content: [{ type: "text", text: answer }] } },
      { type: "system", subtype: "turn_duration", isSidechain: false, isMeta: false, sessionId: "fixture-one", timestamp: "2026-10-01T09:05:02Z" },
    ];
    fs.appendFileSync(path.join(claudeProjects(fixture), "e2e", "fixture-one.jsonl"), records.map((record) => `${JSON.stringify(record)}\n`).join(""));
    await withControl(daemon, (control) => control.until((rest) => agentIn(rest, pane)?.session_id === "fixture-one" || undefined, "the first agent's session"));
    const paired = await pairPhone(browser, daemon, relay);
    context = paired.context;
    const phone = paired.phone;
    await (await phoneRow(phone, pane)).tap();
    const links = phone.locator("[data-phone-conversation]").locator('[data-desk-thread-line="agent"] .cm-md-link-opens');
    await expect(links).toHaveText([`${PAGE}?bare`, `${PAGE}?angle`, `${PAGE}?words`]);
    const here = phone.url();
    await context.route(`${PAGE}**`, (route) => route.fulfill({ contentType: "text/plain", body: "opened" }));
    // A long address wraps onto a second line wherever the system's font runs wide (Linux's), and a tap at the middle of
    // its box then lands between its two lines, off its words: a finger taps the words, here the middle of its first line,
    // through the locator's own tap, which waits for the link to stand still and to be what the finger reaches.
    const tapWords = async (form: string) => {
      const link = links.filter({ hasText: `?${form}` });
      const first = await link.evaluate((words) => {
        const box = words.getBoundingClientRect();
        const line = words.getClientRects()[0]!;
        return { x: line.x - box.x + line.width / 2, y: line.y - box.y + line.height / 2 };
      });
      await link.tap({ position: first });
    };
    for (const form of ["bare", "angle", "words"]) {
      const [tab] = await Promise.all([context.waitForEvent("page"), tapWords(form)]);
      await expect.poll(() => tab.url()).toBe(`${PAGE}?${form}`);
      await tab.close();
    }
    expect(phone.url()).toBe(here);
    for (const colorScheme of ["light", "dark"] as const) {
      await phone.emulateMedia({ colorScheme });
      await screenshot(phone, `phone-links-${colorScheme}`);
    }
  } finally {
    await context?.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});
