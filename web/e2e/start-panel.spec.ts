// The start panel (PRD home-device-rail B23-B33, B35) on an isolated engine
// and hided with the fixture's `claude` shim: ⌘K's `Start an agent…`
// opens it on any screen with the keyboard in the text box; the target is the
// checkout in front; a start with a model and an effort runs the agent with
// `--model <id> --effort <level>` and hands it the first prompt; the next open
// preselects the kind, model and effort; the default names what it runs;
// Esc keeps what was written until a start spends it.

import fs from "node:fs";
import path from "node:path";
import { composeKorean } from "./ime";
import { git } from "./work-prs-fixture";
import { expect, test, type Page } from "@playwright/test";
import { corePaneFocus, withControl } from "./daemon-actions";
import { paneArguments, startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { countSent, enterWorkspace, enterWorkspaceWithLane, screenshot } from "./wire";
import { chord } from "./chords";

test.describe.configure({ timeout: 150_000 });

async function openFromPalette(page: Page) {
  await page.keyboard.press(chord("search"));
  const input = page.locator('[data-palette="Search"] [data-palette-input]');
  await expect(input).toBeFocused();
  await page.keyboard.type("Start an agent");
  await page.locator('[data-palette-row="command:start-agent"]').click();
  await expect(page.locator("[data-start-panel]")).toBeVisible();
  await expect(page.locator("[data-start-text]")).toBeFocused();
}

test("⌘K Start an agent… starts an agent in the checkout in front with the chosen model and first prompt", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const fixture = await startFixture();
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(fixture, "start-panel", undefined, { HIDE_E2E_MODEL_LABELS: "1" });
    const last = new Map<string, Record<string, unknown>>();
    countSent(page, last);
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");

    // B33: the command is in ⌘K, and it opens the panel with the keyboard in its text box.
    await openFromPalette(page);
    const panel = page.locator("[data-start-panel]");
    // B23: no backdrop dims the screen behind it.
    await expect(page.locator('[data-slot="dialog-overlay"]')).toHaveCount(0);
    // B25: the checkout in front is the target.
    await expect(panel.locator("[data-start-target]")).toHaveAttribute("data-start-target", new RegExp(`^checkout:${daemon.node}:.*/fixture$`));
    // B24: text box, target, kind, model and 시작 ⏎; the ⏎ is drawn, not read.
    await expect(panel.locator("[data-agent-kind]")).toHaveAttribute("data-agent-kind", "claude");
    await expect(panel.locator("[data-agent-model-kind]")).toBeVisible();
    await expect(panel.locator("[data-start-submit]")).toHaveText("Start⏎");
    await expect(panel.locator("[data-start-submit]")).toHaveAccessibleName("Start");
    await screenshot(page, "start-panel-open");

    // The kind list draws each agent's mark beside its name, as a menu item does (issue 1279).
    await panel.locator("[data-agent-kind]").click();
    const codex = await page.locator('[data-agent-kind-option="codex"]').evaluate((option) => {
      const mark = option.querySelector("[data-agent-mark]")!.getBoundingClientRect();
      const walker = document.createTreeWalker(option, NodeFilter.SHOW_TEXT);
      let text = walker.nextNode();
      while (text && !text.textContent?.trim()) text = walker.nextNode();
      const range = document.createRange();
      range.selectNodeContents(text!);
      const name = range.getBoundingClientRect();
      return { beside: name.left >= mark.right, oneLine: name.top < mark.bottom && mark.top < name.bottom };
    });
    expect(codex).toEqual({ beside: true, oneLine: true });
    await page.keyboard.press("Escape");
    await expect(page.locator("[data-agent-kind-option]")).toHaveCount(0);
    await expect(panel).toBeVisible();

    // B27: the model menu is the chosen kind's catalog; B28 waits for it (Claude's is its aliases).
    const model = panel.locator("[data-agent-model-kind]");
    await expect(model).toBeEnabled({ timeout: 20_000 });
    // The default says what the CLI said it runs, and the effort's follows the model chosen.
    const effort = panel.locator("[data-agent-effort]");
    await expect(model).toHaveText("Opus 5.5");
    await expect(effort).toHaveText("high");
    await model.click();
    await expect(page.locator("[data-agent-model-option]")).toHaveText(["Opus 5.5", "Sonnet 5.5"]);
    await page.locator('[data-agent-model-option="sonnet"]').click();
    await expect(effort).toHaveText("medium");
    await effort.click();
    await page.locator('[data-agent-effort-option="xhigh"]').click();
    await expect(effort).toHaveText("xhigh");
    await model.click();
    // The default keeps its mark beside the chosen one, and a press on it chooses nothing again.
    await expect(page.locator('[data-agent-model-option="opus"] [data-default-mark]')).toBeVisible();
    await page.locator('[data-agent-model-option="opus"]').click();
    await expect(model).toHaveAttribute("data-agent-model", "");
    await expect(model).toHaveText("Opus 5.5");
    await model.click();
    await page.locator('[data-agent-model-option="sonnet"]').click();
    await expect(model).toHaveAttribute("data-agent-model", "sonnet");
    await screenshot(page, "start-panel-effort");
    // The closed menu hands the keyboard back to its trigger a moment later;
    // typing before that lands puts the next ⏎ on the trigger, which reopens it.
    await expect(model).toBeFocused();

    await page.locator("[data-start-text]").fill("첫 지시 확인용 문장");
    const known = new Set<string>(fixture.panes);
    await page.keyboard.press("Enter");

    // The panel is done: closed, and its text spent.
    await expect(panel).toHaveCount(0, { timeout: 30_000 });
    expect(last.get("agent_start_in_checkout")).toMatchObject({ provider: "claude", model: "sonnet", effort: "xhigh", prompt: "첫 지시 확인용 문장" });
    expect(String(last.get("agent_start_in_checkout")?.request_id)).toMatch(/^start-[A-Za-z0-9_-]+$/);

    // B24: the center went to the new pane, which runs the agent with the model, the default 전부 허용 option and
    // the prompt. Its arguments are read rather than the screen, where a narrow pane wraps the prompt mid-word.
    let pane = "";
    await expect.poll(async () => {
      pane = await page.locator('[data-pane-view][data-focused="true"]').getAttribute("data-pane-view") ?? "";
      return pane !== "" && !known.has(pane);
    }, { timeout: 30_000 }).toBe(true);
    expect(known.has(pane)).toBe(false);
    // The core holds the keyboard in the new pane too, not only the page.
    await withControl(daemon, (control) => control.until((rest) => corePaneFocus(rest) === pane || undefined, `the focus of ${pane}`, 30_000));
    // The prompt reaches the agent from a file its start line reads, so the arguments are read from what the
    // stand-in was given, not from the line the shell echoes.
    await expect
      .poll(() => paneArguments(fixture.root, pane).at(-1), { timeout: 30_000 })
      .toEqual(["--dangerously-skip-permissions", "--settings", '{"skipDangerousModePermissionPrompt":true}', "--model", "sonnet", "--effort", "xhigh", "--", "첫 지시 확인용 문장"]);

    // B29: the next open preselects the kind with its model and effort, with no 최근 mark, and the text is empty.
    await openFromPalette(page);
    await expect(panel.locator("[data-agent-kind]")).toHaveAttribute("data-agent-kind", "claude");
    await expect(panel.locator("[data-agent-model-kind]")).toHaveAttribute("data-agent-model", "sonnet", { timeout: 20_000 });
    await expect(panel.locator("[data-agent-effort]")).toHaveAttribute("data-agent-effort", "xhigh");
    await expect(panel).not.toContainText("최근");
    await expect(page.locator("[data-start-text]")).toHaveValue("");

    // B30: Esc closes and the draft is still there at the next open.
    await page.locator("[data-start-text]").fill("아직 안 보낸 글");
    await page.keyboard.press("Escape");
    await expect(panel).toHaveCount(0);
    await openFromPalette(page);
    await expect(page.locator("[data-start-text]")).toHaveValue("아직 안 보낸 글");
    // An outside press closes it too, keeping the draft.
    const main = (await page.locator("[data-main], main").first().boundingBox())!;
    await page.mouse.click(main.x + 5, main.y + 5);
    await expect(panel).toHaveCount(0);
  } finally {
    daemon?.stop();
    fixture.stop();
  }
});

// Only the browser sees the window's Escape owner, the native textarea and the portalled menu together.
// @platform: the index must skip directory junctions on Windows and symbolic links on Unix.
test("the first instruction keeps picked paths in the draft and starts on an unmatched @ word", { tag: "@platform" }, async ({ page }) => {
  const fixture = await startFixture({ agents: false });
  let daemon: Daemon | null = null;
  try {
    const root = path.join(fixture.root, "fixture");
    git(root, ["init", "-q", "-b", "main"]);
    fs.mkdirSync(path.join(root, "src"));
    fs.writeFileSync(path.join(root, "src", "login form.ts"), "file contents stay out of the prompt");
    fs.writeFileSync(path.join(root, "src", "other.ts"), "");
    for (let i = 0; i < 90; i++) fs.writeFileSync(path.join(root, "src", `zz-${i}.txt`), "");
    fs.mkdirSync(path.join(root, "src", "z pages"));
    fs.writeFileSync(path.join(root, "src", "z pages", "guide.md"), "");
    fs.writeFileSync(path.join(root, "README.md"), "");
    fs.writeFileSync(path.join(root, ".gitignore"), "secret/\n");
    fs.mkdirSync(path.join(root, "secret"));
    fs.writeFileSync(path.join(root, "secret", "login.txt"), "");
    fs.symlinkSync(path.join(root, "src"), path.join(root, "alias"), "junction");
    git(root, ["add", ".gitignore", "README.md", "src"]);
    git(root, ["commit", "-qm", "fixture"]);
    daemon = await startHided(fixture, "start-paths");
    const last = new Map<string, Record<string, unknown>>();
    countSent(page, last);
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    await enterWorkspaceWithLane(page, "fixture");
    await page.locator("[data-explorer-filter]").fill("other");
    await expect(page.locator('[data-explorer-row$="/src/other.ts"]')).toBeVisible();
    await openFromPalette(page);
    const field = page.locator("[data-start-text]");
    const menu = page.locator("[data-desk-mention-menu]");
    const row = (name: string) => page.locator(`[data-desk-mention-file="${name}"]`);
    await composeKorean(page, [["ㅎ", "하", "한"]]);
    for (const event of [{ isComposing: true }, { keyCode: 229 }]) await field.dispatchEvent("keydown", { key: "Enter", ...event });
    await expect(field).toHaveValue("한");
    expect(last.has("agent_start_in_checkout")).toBe(false);
    await field.press("Shift+Enter");
    await page.keyboard.insertText("@");
    await expect(field).toHaveValue("한\n@");
    await expect(row("src/")).toHaveAttribute("data-selected", "true");
    await expect(menu.locator("[data-desk-mention-file]")).toHaveCount(3);
    await field.press("ArrowDown");
    await expect(row(".gitignore")).toHaveAttribute("data-selected", "true");
    for (const key of ["ArrowUp", "Enter", "Escape"]) await field.dispatchEvent("keydown", { key, isComposing: true });
    await expect(row(".gitignore")).toHaveAttribute("data-selected", "true");
    await field.press("ArrowUp");
    await field.press("Tab");
    await expect(field).toHaveValue("한\n@src/");
    await expect(row("src/other.ts")).toBeVisible();
    await expect(menu).toContainText("Partial results");
    await expect(row("src/z pages/")).toBeVisible();
    await page.keyboard.insertText("zz-89");
    await expect(row("src/zz-89.txt")).toBeVisible();
    await field.fill("한\n@SRC/lo");
    await expect(row("src/login form.ts")).toHaveAttribute("data-selected", "true");
    await expect(row("src/other.ts")).toHaveCount(0);
    await field.press("Enter");
    await expect(field).toHaveValue('한\n@"src/login form.ts" ');
    await field.dispatchEvent("keydown", { key: "Enter", repeat: true });
    await page.keyboard.insertText("@src");
    await row("src/").click();
    await expect(field).toBeFocused();
    // Returning to a picked folder works just like returning to a typed path.
    await field.press("ArrowLeft");
    await expect(row("src/other.ts")).toBeVisible();
    await field.press("ArrowRight");
    await expect(menu).toHaveCount(0);
    await page.keyboard.insertText("@no-match");
    await expect(menu).toContainText("Nothing matches");
    await field.press("Escape");
    await expect(menu).toHaveCount(0);
    const prompt = '한\n@"src/login form.ts" @src/ @no-match';
    expect(last.has("agent_start_in_checkout")).toBe(false);
    await field.press("Escape");
    await expect(field).toHaveCount(0);
    await openFromPalette(page);
    await expect(field).toHaveValue(prompt);
    for (const raw of ["@../", "@~/", "@/tmp", "/help", "me@host"]) {
      await field.fill(raw);
      await expect(menu).toHaveCount(0);
      await expect(field).toHaveValue(raw);
    }
    await field.fill("@pages");
    await expect(row("src/z pages/")).toBeVisible();
    await field.press("Tab");
    await expect(field).toHaveValue('@"src/z pages/"');
    await expect(row("src/z pages/guide.md")).toBeVisible();
    await field.press("Escape");
    await page.keyboard.insertText(" 확인");
    await expect(field).toHaveValue('@"src/z pages/" 확인');
    await field.fill("검토 @");
    await expect(row("src/")).toBeVisible();
    await field.press("Escape");
    await page.locator("[data-start-branch]").click();
    await page.locator("[data-start-new-branch]").click();
    await expect(field).toHaveValue("검토 @");
    // Escape on the previous target must not suppress a new search at the same position.
    await field.fill("검토 @login");
    await expect(row("src/login form.ts")).toBeVisible();
    await field.press("Shift+Enter");
    await expect(field).toHaveValue("검토 @login\n");
    await field.fill("검토 @login 부탁");
    await field.press("ArrowLeft");
    await field.press("ArrowLeft");
    await field.press("ArrowLeft");
    await expect(row("src/login form.ts")).toBeVisible();
    await expect(menu.locator("[data-desk-mention-file]")).toHaveCount(1);
    await field.press("Enter");
    await expect(field).toHaveValue('검토 @"src/login form.ts" 부탁');
    await page.locator("[data-start-cancel-new-branch]").click();
    await field.press("End");
    await page.keyboard.insertText(" @types/node");
    await expect(menu).toContainText("Nothing matches");
    await field.press("Enter");
    await expect(field).toHaveCount(0);
    expect(last.get("agent_start_in_checkout")).toMatchObject({ prompt: '검토 @"src/login form.ts" 부탁 @types/node' });
  } finally {
    daemon?.stop();
    fixture.stop();
  }
});

// The daemon alone knows where it stored a file the page sent, so only the two together show that the agent is told a path it can read.
// @platform: the path is spelled and quoted as each system does.
test("a file attached to the first instruction reaches the agent as a path before the words", { tag: "@platform" }, async ({ page }) => {
  const fixture = await startFixture({ agents: false });
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(fixture, "start-files");
    const last = new Map<string, Record<string, unknown>>();
    countSent(page, last);
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    await enterWorkspaceWithLane(page, "fixture");
    await openFromPalette(page);
    const field = page.locator("[data-start-text]");
    await field.fill("로그 봐 줘");
    await page.locator("[data-start-panel] [data-desk-composer-picker]").setInputFiles({ name: "trace log.txt", mimeType: "text/plain", buffer: Buffer.from("boom") });
    await expect(page.locator("[data-start-attachments] [data-desk-attachment=ready]")).toHaveCount(1);
    await expect(field).toBeFocused();
    await field.press("Enter");
    await expect(field).toHaveCount(0);
    const prompt = String(last.get("agent_start_in_checkout")?.prompt);
    expect(prompt).toMatch(/^".+trace log\.txt" 로그 봐 줘$/);
    expect(fs.readFileSync(prompt.slice(1, prompt.lastIndexOf('"')), "utf8")).toBe("boom");
    // What went with the start is not in the next draft.
    await openFromPalette(page);
    await expect(page.locator("[data-start-attachments]")).toHaveCount(0);
  } finally {
    daemon?.stop();
    fixture.stop();
  }
});
