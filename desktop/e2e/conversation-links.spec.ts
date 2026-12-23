// A link in a session's conversation opens as a link in its terminal does (docs/ui-behavior/terminal.md, Terminal
// links): a plain click as a browser display of the Workspace in front, ⌘-click (Ctrl off macOS) in the system's
// browser by the window's one way out (`window.open`, which the host hands to the system's browser), and a drag that
// selects it opens nothing. Only the native shell proves the press reaches the host through the conversation's own
// handling of a press.
import { expect, type ElectronApplication, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { agentIn, withControl } from "../../web/e2e/daemon-actions";
import { claudeProjects, type FixtureRoot } from "../../web/e2e/pane-fixture";
import { compositorPresents, unchangedForFrames } from "../../web/e2e/wait";
import { enterWorkspace, sendEvent } from "../../web/e2e/wire";
import { captureElectronWindow } from "./electron-window";
import { fitWindow, launchShell, startStack, test } from "./fixture";
import { finishNative } from "./native-teardown";

const ADDRESS = "https://mail.naver.com/v2/read/0/108577";
/** An address a plain click opens inside Hide: loopback, where nothing listens, so the page loads nothing from outside. */
const INSIDE = "http://127.0.0.1:9/plain";
/** A second such address, which the modifier opens inside Hide once the default browser is chosen. */
const SWAPPED = "http://127.0.0.1:9/swapped";

/** One more finished turn of the fixture's Claude session: the operator's words and the agent's answer in Markdown. */
function appendTurn(fixture: FixtureRoot, sessionId: string, ask: string, answer: string): void {
  const records = [
    { type: "user", sessionId, timestamp: "2026-10-01T09:05:00Z", origin: { kind: "human" }, message: { role: "user", content: ask } },
    { type: "assistant", sessionId, timestamp: "2026-10-01T09:05:01Z", message: { role: "assistant", content: [{ type: "text", text: answer }] } },
    { type: "system", subtype: "turn_duration", isSidechain: false, isMeta: false, sessionId, timestamp: "2026-10-01T09:05:02Z" },
  ];
  fs.appendFileSync(path.join(claudeProjects(fixture), "e2e", `${sessionId}.jsonl`), records.map((record) => `${JSON.stringify(record)}\n`).join(""));
}

/** Chooses the default browser in Settings, where the choice shown is the core's own: once it reads so, the page's links follow it (with-hide/hide#4067). */
async function openInDefaultBrowser(page: Page): Promise<void> {
  await page.locator("[data-open-settings]").click();
  await page.locator('[data-settings-tab="general"]').click();
  await page.locator('[data-link-open-option="browser"]').click();
  await expect(page.locator('[data-link-open-choice="browser"]')).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator('[data-settings="true"]')).toHaveCount(0);
}

// @platform: how a press meets the page's selection, and how the host lets a link out, are each system's own.
test("a conversation's links open in Hide on a plain click and in the browser on the modifier, and a drag-select opens none", { tag: "@platform" }, async () => {
  const stack = await startStack("conversation-links");
  let app: ElectronApplication | undefined;
  const failures: unknown[] = [];
  try {
    const { fixture, run, daemon } = stack;
    const paneId = fixture.panes[0]!;
    appendTurn(fixture, "fixture-one", "메일 링크 보여줘", ["메일 세 통을 찾았습니다.", "", `- 주소만: ${ADDRESS}?bare`, `- 꺾쇠: <${ADDRESS}?angle>`, `- 글: [${ADDRESS}?words](${ADDRESS}?words)`, `- 굵게: [**${ADDRESS}?shown**](${ADDRESS}?target)`, "- 참조: [보낸 메일][sent]", "- www: www.example.com/w", "- 메일: mail.naver@example.com", `- 로컬: ${INSIDE}`, `- 바꿈: ${SWAPPED}`, "", `[sent]: ${ADDRESS}?reference`].join("\n"));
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

    // A drag over a link selects its words and opens nothing. The conversation opens at its end, which can stand the
    // link at the list's top edge, where Chromium scrolls the list under a drag that selects (20 px from an edge), so
    // it is brought to the middle first; on a narrow window it wraps, so the drag runs along its first line, not the
    // middle of the box around all of them, which is the gap between two lines.
    // The list moves for a moment as its messages measure themselves, and a press on where the link stood before misses
    // its words (with-hide/hide#4067), so the link stands still before it is brought there and before it is measured.
    const standsStill = () => unchangedForFrames(page, () => link("bare").boundingBox());
    await standsStill();
    await link("bare").evaluate((element) => element.scrollIntoView({ block: "center" }));
    await standsStill();
    const bare = (await link("bare").boundingBox())!;
    const line = await link("bare").evaluate((element) => [...element.getClientRects()].map(({ x, width, y, height }) => ({ x, width, y: y + height / 2 })).find(({ width }) => width > 0)!);
    await page.mouse.move(line.x + 2, line.y);
    await page.mouse.down();
    await page.mouse.move(line.x + line.width - 2, line.y, { steps: 6 });
    await page.mouse.up();
    expect(await page.evaluate(() => document.getSelection()?.toString() ?? "")).toContain("mail.naver.com");
    // A drag that starts on a link inside words already selected opens nothing either, even where the release lands on
    // the same link and the browser lets the selection go: it moved.
    await page.mouse.move(line.x + line.width / 3, line.y);
    await page.mouse.down();
    await page.mouse.move(line.x + (line.width * 2) / 3, line.y);
    await page.mouse.up();

    // A press beside a link's words, on its row, opens nothing: past its end, and just above and below its letters.
    for (const [x, y] of [[bare.x + bare.width + 24, bare.y + bare.height / 2], [bare.x + bare.width / 2, bare.y - 2], [bare.x + bare.width / 2, bare.y + bare.height + 2]] as const) {
      await page.mouse.click(x, y);
    }

    // ⌘-click (Ctrl off macOS) on each form hands what it names to the system once, in order: an open from the drag or
    // a press beside would stand first.
    const forms: [string, string][] = [
      [`${ADDRESS}?bare`, `${ADDRESS}?bare`],
      [`${ADDRESS}?angle`, `${ADDRESS}?angle`],
      [`${ADDRESS}?words`, `${ADDRESS}?words`],
      [`${ADDRESS}?shown`, `${ADDRESS}?target`],
      ["보낸 메일", `${ADDRESS}?reference`],
      ["www.example.com/w", "https://www.example.com/w"],
      ["mail.naver@example.com", "mailto:mail.naver@example.com"],
    ];
    const want: string[] = [];
    for (const [shown, address] of forms) {
      const words = cover.locator(".cm-md-link", { hasText: shown }).first();
      expect(await words.evaluate((element) => [getComputedStyle(element).cursor, getComputedStyle(element).textDecorationLine])).toEqual(["pointer", "underline"]);
      await words.click({ modifiers: ["ControlOrMeta"] });
      want.push(address);
      await expect.poll(opened).toEqual(want);
    }
    await expect(page.locator("[data-browser-display]")).toHaveCount(0);

    // A plain click opens the address inside Hide, as a browser display of the Workspace in front, and nothing more
    // reaches the system.
    await cover.locator(".cm-md-link", { hasText: INSIDE }).click();
    await expect(page.locator("[data-browser-address]")).toHaveValue(INSIDE.replace(/^https?:\/\//, ""));
    await expect(page.locator("[data-browser-display]")).toHaveCount(1);
    expect(await opened()).toEqual(want);

    // A mail address goes to the system's mail app on a plain click too: no View shows it.
    await cover.locator(".cm-md-link", { hasText: "mail.naver@example.com" }).click();
    want.push("mailto:mail.naver@example.com");
    await expect.poll(opened).toEqual(want);

    // Settings > General > Opening on the default browser swaps the two for a web address: a plain click goes to the
    // system's browser, and the modifier opens it in Hide; a mail address still goes to the mail app.
    await openInDefaultBrowser(page);
    await link("words").click();
    want.push(`${ADDRESS}?words`);
    await expect.poll(opened).toEqual(want);
    await cover.locator(".cm-md-link", { hasText: "mail.naver@example.com" }).click({ modifiers: ["ControlOrMeta"] });
    want.push("mailto:mail.naver@example.com");
    await expect.poll(opened).toEqual(want);
    await cover.locator(".cm-md-link", { hasText: SWAPPED }).click({ modifiers: ["ControlOrMeta"] });
    await expect(page.locator("[data-browser-address]")).toHaveValue(SWAPPED.replace(/^https?:\/\//, ""));
    await expect(page.locator("[data-browser-display]")).toHaveCount(1);
    expect(await opened()).toEqual(want);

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
