// A link in a session's conversation opens in the system's browser on a plain click, by the window's one way out
// (`window.open`, which the host hands to the system's browser), and a drag that selects it or a copy opens nothing.
// Only the native shell proves the press reaches the host through the conversation's own handling of a press.
import { expect, type ElectronApplication } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { agentIn, withControl } from "../../web/e2e/daemon-actions";
import { claudeProjects, type FixtureRoot } from "../../web/e2e/pane-fixture";
import { compositorPresents } from "../../web/e2e/wait";
import { enterWorkspace, sendEvent } from "../../web/e2e/wire";
import { captureElectronWindow } from "./electron-window";
import { fitWindow, launchShell, startStack, test } from "./fixture";
import { finishNative } from "./native-teardown";

const ADDRESS = "https://mail.naver.com/v2/read/0/108577";

/** One more finished turn of the fixture's Claude session: the operator's words and the agent's answer in Markdown. */
function appendTurn(fixture: FixtureRoot, sessionId: string, ask: string, answer: string): void {
  const records = [
    { type: "user", sessionId, timestamp: "2026-10-01T09:05:00Z", origin: { kind: "human" }, message: { role: "user", content: ask } },
    { type: "assistant", sessionId, timestamp: "2026-10-01T09:05:01Z", message: { role: "assistant", content: [{ type: "text", text: answer }] } },
    { type: "system", subtype: "turn_duration", isSidechain: false, isMeta: false, sessionId, timestamp: "2026-10-01T09:05:02Z" },
  ];
  fs.appendFileSync(path.join(claudeProjects(fixture), "e2e", `${sessionId}.jsonl`), records.map((record) => `${JSON.stringify(record)}\n`).join(""));
}

test("a conversation's links open in the browser on a plain click, and a drag-select or a copy opens none", async () => {
  const stack = await startStack("conversation-links");
  let app: ElectronApplication | undefined;
  const failures: unknown[] = [];
  try {
    const { fixture, run, daemon } = stack;
    const paneId = fixture.panes[0]!;
    appendTurn(fixture, "fixture-one", "메일 링크 보여줘", ["메일 세 통을 찾았습니다.", "", `- 주소만: ${ADDRESS}?bare`, `- 꺾쇠: <${ADDRESS}?angle>`, `- 글: [${ADDRESS}?words](${ADDRESS}?words)`].join("\n"));
    await withControl(daemon, (control) => control.until((rest) => agentIn(rest, paneId)?.session_id === "fixture-one" || undefined, "a ready thread reader"));
    const shell = await launchShell(run.env);
    app = shell.app;
    const page = shell.page;
    await fitWindow(app, { width: 1280, height: 900 });
    await app.evaluate(({ shell: system }) => {
      const urls: string[] = [];
      (globalThis as { opened?: string[] }).opened = urls;
      system.openExternal = async (url: string) => {
        urls.push(url);
      };
    });
    const opened = () => app!.evaluate(() => (globalThis as { opened?: string[] }).opened ?? []);
    await enterWorkspace(page, "fixture");
    await page.locator(`[data-pane-conversation-toggle="${paneId}"]`).click();
    const cover = page.locator(`[data-pane-conversation="${paneId}"]`);
    const link = (form: string) => cover.locator(".cm-md-link", { hasText: `${ADDRESS}?${form}` });
    // `[address](address)` keeps its words.
    await expect(link("words")).toHaveText(`${ADDRESS}?words`);

    // A drag over a link selects its words and a copy takes them; neither opens it.
    const bare = (await link("bare").boundingBox())!;
    await page.mouse.move(bare.x + 2, bare.y + bare.height / 2);
    await page.mouse.down();
    await page.mouse.move(bare.x + bare.width - 2, bare.y + bare.height / 2, { steps: 6 });
    await page.mouse.up();
    expect(await page.evaluate(() => document.getSelection()?.toString() ?? "")).toContain("mail.naver.com");
    await page.keyboard.press("ControlOrMeta+c");

    // A plain click on each form opens it once, in order: an open from the drag or the copy would stand first.
    const want: string[] = [];
    for (const form of ["bare", "angle", "words"]) {
      expect(await link(form).evaluate((element) => getComputedStyle(element).cursor)).toBe("pointer");
      await link(form).click();
      want.push(`${ADDRESS}?${form}`);
      await expect.poll(opened).toEqual(want);
    }

    const facts = { paneId, home: run.env.HOME, state: run.env.HIDE_STATE_DIR, opened: want, provider: "synthetic Claude record" };
    for (const theme of ["light", "dark"] as const) {
      await sendEvent(page, daemon, "theme_set", { theme });
      await expect(page.locator("html")).toHaveClass(new RegExp(`\\b${theme}\\b`));
      await link("words").hover();
      await compositorPresents(page);
      await captureElectronWindow(app, `conversation-links-${theme}`, facts);
    }
  } catch (error) {
    failures.push(error);
  }
  await finishNative(failures, [
    ["close the app", () => app?.close()],
    ["stop the stack", () => stack.stop()],
  ]);
});
