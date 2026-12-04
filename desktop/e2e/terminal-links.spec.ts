// Terminal links end to end (docs/UI_BEHAVIOR.md, Terminal links): text a
// shell printed into a pane is a link where it names a URL or a path that
// exists, whatever program printed it. A click opens it in the Workspace (a
// browser display, the file in View at its line, a folder in the Explorer),
// ⌘-click hands it to macOS, a file of another checkout opens in the Workspace
// in front without bringing that checkout forward, a program outside every
// checkout is only revealed, a path the terminal
// wrapped is one link, a program's own OSC 8 link opens without xterm's
// confirm dialog, a drag across a link selects rather than opens, and no link
// click reaches the program as a mouse click. Everything runs on a private engine, hided and Electron
// profile (see `fixture.ts`); macOS's own handlers are replaced with
// recorders, so nothing opens outside the test.

import { expect, type ElectronApplication, type Page } from "@playwright/test";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import type { AddressInfo } from "node:net";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { linkCandidates } from "../../web/src/terminalLinks";
import { holderSoftWraps, nativeWindowCapture, revealMenuLabel } from "../../web/e2e/platform-fixture";
import { toPage } from "../src/main/wirePath";
import { focusTab, openProject, withControl } from "../../web/e2e/daemon-actions";
import type { AgentFixture } from "../../web/e2e/engine-fixture";
import { countSent, enterWorkspace, showExplorer } from "../../web/e2e/wire";
import { fitWindow, hostLog, launchShell, screenshot, shellPage, startStack, test, type Isolated, type Stack } from "./fixture";
import { measureFor, quietFor } from "../../web/e2e/wait";
import { chord } from "../../web/e2e/chords";
import { cellOf, cellPoint, hoverLink, pointOf, printInPane, withProbe, type Probe } from "./terminal-probe";

test.describe.configure({ timeout: 240_000 });
test.use({ actionTimeout: 15_000 });

let stack: Stack;
let fixture: AgentFixture;
let run: Isolated;
/** A folder the test made outside every checkout, removed however the test ends. */
let scratch: string | null = null;
let app: ElectronApplication | null = null;
let server: http.Server;
let origin: string;

test.beforeAll(async () => {
  server = http.createServer((request, response) => {
    const title = { "/a.html": "Page A", "/b.html": "Page B" }[request.url ?? ""];
    response.writeHead(title ? 200 : 404, { "content-type": "text/html; charset=utf-8" });
    response.end(title ? `<!doctype html><title>${title}</title><h1>${title}</h1>` : "not found");
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
});

test.afterAll(async () => {
  await new Promise((resolve) => server?.close(resolve));
});

test.beforeEach(async () => {
  stack = await startStack("terminal-links", { agents: false });
  fixture = stack.fixture;
  run = stack.run;
});

test.afterEach(async () => {
  const info = test.info();
  if (info.status !== info.expectedStatus) console.log(hostLog(run.env).map((line) => JSON.stringify(line)).join("\n"));
  await app?.close().catch(() => undefined);
  app = null;
  stack.stop();
  if (scratch) fs.rmSync(scratch, { recursive: true, force: true });
  scratch = null;
});

/** Prints `lines` in the fixture pane through a program, using the pane's shell. */
function print(page: Page, paneId: string, lines: string[], last: string): Promise<void> {
  return printInPane(fixture, stack.daemon, page, paneId, lines, last);
}

/** A click with ⌘ held; the mouse carries no modifiers of its own. */
async function metaClick(page: Page, point: { x: number; y: number }): Promise<void> {
  await page.keyboard.down("Meta");
  await page.mouse.click(point.x, point.y);
  await page.keyboard.up("Meta");
}

/**
 * Shows the files tool, floating over Agent Views, which resizes no terminal;
 * the first link pressed is a press outside it, which closes it, and what the
 * link opens stands beside the panes (PRD lane-desk-pair-view D-50). The
 * probe reads each link's place again after that.
 */
async function showFiles(page: Page): Promise<void> {
  await showExplorer(page);
  await expect(page.locator("[data-workspace-screen]")).toHaveAttribute("data-lane-mode", "overlay");
}

function paneCols(page: Page, paneId: string): Promise<number> {
  return page.evaluate((id) => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneGrid(id)?.cols ?? 0, paneId);
}

/** A View tab by what its label carries. */
function viewTab(page: Page, text: string) {
  return page.locator(`[data-view-tab-bar] [role="tab"][data-display][aria-label*="${text}"]`);
}

/** Replaces macOS's handlers in the main process with recorders. */
async function recordMacOS(): Promise<void> {
  await app!.evaluate(({ shell }) => {
    const opened: { how: string; target: string }[] = [];
    (globalThis as { opened?: unknown }).opened = opened;
    shell.openExternal = async (target: string) => {
      opened.push({ how: "external", target });
    };
    shell.openPath = async (target: string) => {
      opened.push({ how: "open", target });
      return "";
    };
    shell.showItemInFolder = (target: string) => {
      opened.push({ how: "reveal", target });
    };
  });
}

function opened(): Promise<{ how: string; target: string }[]> {
  return app!.evaluate(() => (globalThis as { opened?: { how: string; target: string }[] }).opened ?? []);
}

test("links: a pane's URLs and paths open in the Workspace on a click and in macOS on ⌘-click, with no confirm dialog and no click for the program", async () => {
  const checkout = path.join(fs.realpathSync(fixture.root), "fixture");
  fs.mkdirSync(path.join(checkout, "src"), { recursive: true });
  fs.writeFileSync(path.join(checkout, "src", "linked.ts"), Array.from({ length: 60 }, (_, index) => `// line ${index + 1}`).join("\n"));
  // Short, so its line never wraps; macOS keeps /tmp at /private/tmp.
  scratch = fs.mkdtempSync("/tmp/hide-links-");
  const program = path.join(scratch, "tool");
  // A compiled program (a Mach-O header) is revealed; a `#!` script opens as text (PRD outside-path-in-hide B7).
  fs.writeFileSync(program, new Uint8Array([0xcf, 0xfa, 0xed, 0xfe, 0, 0, 0, 0]), { mode: 0o755 });
  test.info().attach("scratch", { body: scratch });

  ({ app } = await launchShell(run.env));
  // The window is the size a CI screen allows (macOS keeps it within the
  // screen), and the shell is zoomed out so its body is wide enough to dock
  // the lane beside the pane, with its tree once the first link opens, and
  // the pane still wide enough that no printed line wraps (PRD right-lane
  // B5, B10, B19).
  await fitWindow(app, { width: 1024, height: 681 });
  const page = await shellPage(app);
  // Counted from the reload on, so the socket it opens is heard.
  const sent = countSent(page);
  await withProbe(page);
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.webContents.setZoomFactor(0.4));
  await enterWorkspace(page, "fixture");
  const dialogs: string[] = [];
  page.on("dialog", (dialog) => {
    dialogs.push(dialog.message());
    void dialog.dismiss();
  });
  await recordMacOS();
  const paneId = await page.evaluate(() => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneId()!);
  await showFiles(page);
  const grid = await page.evaluate((id) => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneGrid(id)!, paneId);

  // A path longer than the pane is wide, so the terminal wraps it.
  const segments: string[] = [];
  while (["deep", ...segments].join("/").length < grid.cols + 8) segments.push(`segment-${segments.length}`);
  const wrapped = path.join("deep", ...segments, "wrapped.md");
  fs.mkdirSync(path.join(checkout, path.dirname(wrapped)), { recursive: true });
  fs.writeFileSync(path.join(checkout, wrapped), "# wrapped");

  await print(
    page,
    paneId,
    [
      `url ${origin}/a.html`,
      "file src/linked.ts:42 and missing/nothing.ts",
      `program ${program}`,
      `osc8 \u001b]8;;${origin}/b.html\u001b\\Page B link\u001b]8;;\u001b\\`,
      `osc8 \u001b]8;;file://${checkout}/src/linked.ts#L7\u001b\\Linked at 7\u001b]8;;\u001b\\`,
      "folder ./src",
      wrapped,
      "end-of-links",
    ],
    "end-of-links",
  );

  // A URL opens as a browser display in the Workspace, and the program hears
  // no click. The press closes the floating Explorer and the page's desk
  // stands beside the panes (PRD lane-two-columns B5, B7; D-50).
  const clicksBefore = sent.get("terminal_mouse.press") ?? 0;
  let point = await pointOf(page, paneId, `${origin}/a.html`, { offset: 4 });
  await hoverLink(page, paneId, point);
  await page.mouse.click(point.x, point.y);
  await expect(viewTab(page, "Page A")).toBeVisible({ timeout: 20_000 });
  await expect(page.locator('[data-lane="explorer"]')).toHaveCount(0);
  // The page's tab is on the desk, which stands (D-50).
  await expect(page.locator("[data-workspace-screen]")).toHaveAttribute("data-lane-mode", "docked");
  expect(sent.get("terminal_mouse.press") ?? 0).toBe(clicksBefore);
  expect(dialogs).toEqual([]);

  // A path that exists opens its file in View at the line; one that does not is no link.
  point = await pointOf(page, paneId, "src/linked.ts:42", { offset: 2 });
  await hoverLink(page, paneId, point);
  await screenshot(page, "terminal-link-hover");
  await page.mouse.click(point.x, point.y);
  await expect(viewTab(page, "linked.ts")).toBeVisible({ timeout: 20_000 });
  await expect(page.locator(".cm-activeLine").first()).toHaveText("// line 42");
  await screenshot(page, "terminal-link-file-at-line");
  expect(sent.get("reveal_path")).toBe(1);
  point = await pointOf(page, paneId, "missing/nothing.ts", { offset: 2 });
  await page.mouse.move(point.x, point.y);
  await quietFor(page, 500, "no link underline appears for a missing path");
  await expect(page.locator(`[data-terminal="${paneId}"] .xterm-screen`)).not.toHaveClass(/xterm-cursor-pointer/);

  // ⌘-click hands the URL to the default browser and the file to macOS.
  point = await pointOf(page, paneId, `${origin}/a.html`, { offset: 4 });
  await hoverLink(page, paneId, point);
  await metaClick(page, point);
  point = await pointOf(page, paneId, "src/linked.ts:42", { offset: 2 });
  await hoverLink(page, paneId, point);
  await metaClick(page, point);
  // A program outside every checkout is only revealed; an outside file opening in Hide is `outside-files.spec.ts`.
  point = await pointOf(page, paneId, program, { offset: 2 });
  await hoverLink(page, paneId, point);
  await page.mouse.click(point.x, point.y);
  await expect.poll(opened).toEqual([
    { how: "external", target: `${origin}/a.html` },
    { how: "open", target: path.join(checkout, "src", "linked.ts") },
    { how: "reveal", target: fs.realpathSync(program) },
  ]);

  // A program's own OSC 8 link opens without xterm's confirm dialog.
  point = await pointOf(page, paneId, "Page B link", { offset: 1 });
  await hoverLink(page, paneId, point);
  await page.mouse.click(point.x, point.y);
  await expect(viewTab(page, "Page B")).toBeVisible({ timeout: 20_000 });
  expect(dialogs).toEqual([]);
  // A program's file link opens the file at the line its address names.
  point = await pointOf(page, paneId, "Linked at 7", { offset: 1 });
  await hoverLink(page, paneId, point);
  await page.mouse.click(point.x, point.y);
  await expect(page.locator(".cm-activeLine").first()).toHaveText("// line 7", { timeout: 20_000 });
  expect(sent.get("reveal_path")).toBe(2);

  // A folder is revealed and selected in the file tree (PRD right-lane B16).
  point = await pointOf(page, paneId, "./src", { offset: 1 });
  await hoverLink(page, paneId, point);
  await page.mouse.click(point.x, point.y);
  await expect(page.locator(`[data-explorer-row="${path.join(checkout, "src")}"][data-selected="true"]`)).toBeVisible({ timeout: 20_000 });
  expect(sent.get("reveal_path")).toBe(3);

  // A path the terminal wrapped is one link from its second row.
  const head = await cellOf(page, paneId, "deep/segment-0");
  point = await cellPoint(page, paneId, { row: head.row + 1, column: 1 });
  await hoverLink(page, paneId, point);
  await page.mouse.click(point.x, point.y);
  await expect(viewTab(page, "wrapped.md")).toBeVisible({ timeout: 20_000 });
  expect(sent.get("terminal_mouse.press") ?? 0).toBe(clicksBefore);
  await screenshot(page, "terminal-link-wrapped");
  expect(sent.get("reveal_path")).toBe(4);

  // A drag across a link selects its text and opens nothing.
  const from = await pointOf(page, paneId, "src/linked.ts:42", { offset: 1 });
  const to = await pointOf(page, paneId, "src/linked.ts:42", { offset: 12 });
  await hoverLink(page, paneId, from);
  await page.mouse.down();
  await page.mouse.move(to.x, to.y, { steps: 5 });
  await page.mouse.up();
  await quietFor(page, 500, "the drag selection holds");
  expect(sent.get("reveal_path")).toBe(4);
  expect(await opened()).toHaveLength(3);
  expect(sent.get("terminal_mouse.press") ?? 0).toBe(clicksBefore);

  // A click on plain text is still the program's: one `terminal_mouse` press
  // and release, which its holder reports only to a program that tracks the
  // mouse. So the counts above heard the wire.
  point = await pointOf(page, paneId, "end-of-links", { offset: 1 });
  await page.mouse.move(point.x, point.y);
  await page.mouse.click(point.x, point.y);
  await expect.poll(() => sent.get("terminal_mouse.press") ?? 0).toBe(clicksBefore + 1);
  expect(hostLog(run.env).filter((line) => line.event.startsWith("probe_paths.refused"))).toEqual([]);
});

// Its own spec because the links journey is at its size ceiling: the keyboard
// goes with the file a link opens, so ⌘W closes that file and never the pane
// that printed the link; a folder a link reveals opens nothing to type in,
// so the keyboard stays in the pane.
test("a file a terminal link opens takes the keyboard, so Command W closes the file and the pane stays", async () => {
  const checkout = path.join(fs.realpathSync(fixture.root), "fixture");
  fs.mkdirSync(path.join(checkout, "src"), { recursive: true });
  fs.writeFileSync(path.join(checkout, "src", "focus.ts"), "// the keyboard follows the open");
  ({ app } = await launchShell(run.env));
  await fitWindow(app, { width: 1024, height: 681 });
  const page = await shellPage(app);
  await withProbe(page);
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.webContents.setZoomFactor(0.4));
  await enterWorkspace(page, "fixture");
  const paneId = await page.evaluate(() => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneId()!);
  await showFiles(page);
  await print(page, paneId, ["folder ./src", "file src/focus.ts", "FOCUS-END"], "FOCUS-END");

  const folder = await pointOf(page, paneId, "./src", { offset: 1 });
  await hoverLink(page, paneId, folder);
  await page.mouse.click(folder.x, folder.y);
  await expect(page.locator(`[data-explorer-row="${path.join(checkout, "src")}"][data-selected="true"]`)).toBeVisible({ timeout: 20_000 });
  // Two frames, so a keyboard move the reveal set off would have run before the pane is read.
  await page.evaluate(() => new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
  await expect(page.locator(`[data-pane-view="${paneId}"] .xterm-helper-textarea`)).toBeFocused();

  const point = await pointOf(page, paneId, "src/focus.ts", { offset: 2 });
  await hoverLink(page, paneId, point);
  await page.mouse.click(point.x, point.y);
  const editor = page.locator("[data-editor-body] .cm-content");
  await expect(editor).toContainText("the keyboard follows the open", { timeout: 20_000 });
  await expect(editor).toBeFocused();

  await page.keyboard.press("Meta+KeyW");
  await expect(viewTab(page, "focus.ts")).toHaveCount(0);
  await expect(page.locator(`[data-pane-view="${paneId}"]`)).toBeVisible();
});

test("a file a link in a shell pane opens is that pane's: its views chip lists it, not to look at, and ⌘. puts it beside the pane (PRD lane-desk-pair-view D-54)", async () => {
  const checkout = path.join(fs.realpathSync(fixture.root), "fixture");
  fs.writeFileSync(path.join(checkout, "linked.md"), "# linked from the shell\n");
  ({ app } = await launchShell(run.env));
  const page = await shellPage(app);
  // A window too narrow for the desk to stand beside the panes, as on CI's runner: the file's desk floats over the right shell.
  await fitWindow(app, { width: 1024, height: 720 });
  await withProbe(page);
  await enterWorkspace(page, "fixture");
  const [left, right] = fixture.panes;
  await expect(page.locator(`[data-pane-view="${right}"] [data-pane-split]`), "a shell with nothing opened keeps a quiet head").toHaveCount(0);
  await print(page, right!, ["file linked.md", "OWNER-END"], "OWNER-END");

  const point = await pointOf(page, right!, "linked.md", { offset: 2 });
  await hoverLink(page, right!, point);
  await page.mouse.click(point.x, point.y);
  await expect(viewTab(page, "linked.md")).toBeVisible({ timeout: 20_000 }); // wait-ok: the core read the linked file and placed its View
  // The right shell's views chip counts it, with no unseen dot, and the left shell, which held nothing, has none.
  const views = page.locator(`[data-pane-views="${right}"]`);
  await expect(views).toHaveAttribute("aria-label", "1 view");
  await expect(views).not.toHaveAttribute("data-pane-views-unseen", "true");
  await expect(page.locator(`[data-pane-views="${left}"]`)).toHaveCount(0);
  await expect(page.locator(`[data-pane-view="${right}"] [data-pane-pair="off"]`)).toHaveCount(1);

  // ⌘E folds the floating desk off the shell, which the operator then presses; focus mode stands the desk again beside it (D-46).
  await page.keyboard.press(chord("toggle_lane"));
  await expect(page.locator("[data-lane-frame]")).toHaveCount(0);
  await page.locator(`[data-pane-view="${right}"] [data-terminal-host]`).click();
  await expect(page.locator(`[data-pane-view="${right}"]`)).toHaveAttribute("data-focused", "true");
  await page.keyboard.press(chord("pair_view"));
  await expect(page.locator(`[data-pair-pane="${right}"]`)).toBeVisible();
  await expect(page.locator("[data-workspace-screen]")).toHaveAttribute("data-lane-mode", "pair");
  await expect(page.locator('[data-view-tab-bar] [role="tab"][aria-selected="true"]')).toHaveAttribute("aria-label", /linked\.md/);
});

/** Records each page the shell asks the desktop host to give the keyboard to, by display id. */
async function recordPageFocus(): Promise<() => Promise<string[]>> {
  await app!.evaluate(({ ipcMain }) => {
    const asked: string[] = [];
    (globalThis as { pageFocus?: string[] }).pageFocus = asked;
    ipcMain.on("hide:browser-command", (_event, target: unknown, name: unknown) => {
      if (name === "focus") asked.push(String((target as { id?: unknown } | null)?.id));
    });
  });
  return () => app!.evaluate(() => (globalThis as { pageFocus?: string[] }).pageFocus ?? []);
}

// The keyboard goes with a page a link opens, a URL's or an HTML file's, as it
// does with a file: the shell asks the desktop host to focus the page the core
// answered with. Whether macOS then hands that page the keys is the host's,
// which needs the window in front (close-policy.spec.ts, @needs-focus).
test("a page a terminal link opens, a URL's or an HTML file's, is the one the keyboard is handed to", async () => {
  const checkout = path.join(fs.realpathSync(fixture.root), "fixture");
  fs.mkdirSync(path.join(checkout, "src"), { recursive: true });
  fs.writeFileSync(path.join(checkout, "src", "page.html"), "<!doctype html><title>Linked HTML</title><h1>Linked HTML</h1>\n");
  ({ app } = await launchShell(run.env));
  await fitWindow(app, { width: 1024, height: 681 });
  const page = await shellPage(app);
  await withProbe(page);
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.webContents.setZoomFactor(0.4));
  await enterWorkspace(page, "fixture");
  const focused = await recordPageFocus();
  const paneId = await page.evaluate(() => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneId()!);
  await showFiles(page);
  await print(page, paneId, [`url ${origin}/a.html`, "html src/page.html", "PAGES-END"], "PAGES-END");

  for (const [text, title] of [[`${origin}/a.html`, "Page A"], ["src/page.html", "Linked HTML"]] as const) {
    const point = await pointOf(page, paneId, text, { offset: 2 });
    await hoverLink(page, paneId, point);
    await page.mouse.click(point.x, point.y);
    await expect(viewTab(page, title)).toBeVisible({ timeout: 20_000 });
    const display = await viewTab(page, title).evaluate((tab) => (tab as HTMLElement).dataset.display ?? "");
    await expect.poll(focused, { message: `the keyboard is handed to ${title}` }).toContain(display);
  }
});

// Its own spec because the links journey is at its size ceiling: a file of
// another checkout is one contract, the routing that keeps the screen where it is.
test("an image of another checkout opens in the Workspace in front and its checkout stays where it is", async () => {
  // A second checkout, a project of its own beside the fixture's,
  // holding a screenshot an agent there saved.
  const elsewhere = path.join(fs.realpathSync(fixture.root), "elsewhere");
  fs.mkdirSync(elsewhere, { recursive: true });
  const pixel = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
  fs.writeFileSync(path.join(elsewhere, "shot.png"), Buffer.from(pixel, "base64"));
  // It is made without being shown, so the fixture's stays in front.
  await withControl(stack.daemon, async (control) => {
    await openProject(control, elsewhere, "elsewhere");
    await focusTab(control, fixture, fixture.tab);
  });
  ({ app } = await launchShell(run.env));
  await fitWindow(app, { width: 1024, height: 681 });
  const page = await shellPage(app);
  const sent = countSent(page);
  await withProbe(page);
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.webContents.setZoomFactor(0.4));
  await enterWorkspace(page, "fixture");
  const paneId = await page.evaluate(() => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneId()!);
  await showFiles(page);
  // A program's own link, so the long temporary path never wraps.
  await print(page, paneId, [`osc8 \u001b]8;;file://${elsewhere}/shot.png\u001b\\Elsewhere shot\u001b]8;;\u001b\\`, "ELSEWHERE-END"], "ELSEWHERE-END");

  const point = await pointOf(page, paneId, "Elsewhere shot", { offset: 1 });
  await hoverLink(page, paneId, point);
  await page.mouse.click(point.x, point.y);
  await expect(viewTab(page, "shot.png")).toBeVisible({ timeout: 20_000 });
  await expect(page.locator('[data-viewer="image"] img')).toBeVisible();
  // The keyboard goes with the image into the Workspace in front.
  await expect(viewTab(page, "shot.png")).toBeFocused();
  // The pane that printed the link is still the one on screen.
  await expect(page.locator(`[data-pane-view="${paneId}"]`)).toBeVisible();
  expect(sent.get("file_open")).toBe(1);
  expect(sent.get("reveal_path") ?? 0).toBe(0);
  await screenshot(page, "terminal-link-other-checkout");
});

// @platform: File URLs, physical paths and the file-manager reveal label follow the host OS.
test("terminal HTML opens a rendered page and right-click offers actions for the exact link or path", { tag: "@platform" }, async () => {
  const checkout = path.join(fs.realpathSync(fixture.root), "fixture");
  fs.mkdirSync(path.join(checkout, "src"), { recursive: true });
  const html = path.join(checkout, "src", "report.HTML");
  fs.writeFileSync(html, "<!doctype html><title>Terminal HTML</title>\n<h1>Rendered terminal report</h1>\n");
  ({ app } = await launchShell(run.env));
  await fitWindow(app, { width: 1024, height: 681 });
  const page = await shellPage(app);
  const sent = countSent(page);
  await withProbe(page);
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.webContents.setZoomFactor(0.5));
  await enterWorkspace(page, "fixture");
  await recordMacOS();
  // Clipboard writes are recorded in this private renderer; QA leaves the
  // operator's clipboard and OS applications alone.
  await page.evaluate(() => Object.defineProperty(navigator, "clipboard", { configurable: true, value: {
    writeText: async (text: string) => { (window as unknown as { copied: string }).copied = text; },
  } }));
  const copied = () => page.evaluate(() => (window as unknown as { copied?: string }).copied);
  const paneId = await page.evaluate(() => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneId()!);
  await showFiles(page);
  // This menu scenario addresses whole, unwrapped links. Give the fixture's
  // split pane the full lane so opening Agent Views cannot wrap the URL.
  await zoomPane(page, paneId);
  await expect.poll(() => page.evaluate((id) => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneGrid(id)?.cols ?? 0, paneId)).toBeGreaterThan(`${origin}/a.html`.length);
  // Where the holder says no soft wraps, a blank row keeps the URL apart
  // from the next word should it reach the grid's right edge.
  await print(page, paneId, [
    "html src/report.HTML:2",
    `${origin}/a.html`,
    ...(holderSoftWraps ? [] : [""]),
    `osc8 \u001b]8;;${pathToFileURL(html).href}#L2\u001b\\HTML source label\u001b]8;;\u001b\\`,
    "folder ./src",
    "plain MENU-END",
  ], "MENU-END");
  const clicks = sent.get("terminal_mouse.press") ?? 0;
  let point = await pointOf(page, paneId, "src/report.HTML:2", { offset: 2 });
  await hoverLink(page, paneId, point);
  await page.mouse.click(point.x, point.y);
  await expect(viewTab(page, "Terminal HTML")).toBeVisible({ timeout: 20_000 });
  await expect(page.locator(".cm-content")).toHaveCount(0);
  expect(await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.contentView.children
    .filter((child) => "webContents" in child)
    .some((child) => (child as Electron.WebContentsView).webContents.getTitle() === "Terminal HTML"))).toBe(true);
  await screenshot(page, "terminal-html-rendered");
  await nativeCapture("terminal-html-rendered-native");

  await page.mouse.click(point.x, point.y, { button: "right" });
  await expect(page.getByRole("menuitem", { name: "Open in browser", exact: true })).toBeVisible();
  await expect(page.getByRole("menuitem", { name: "Open source", exact: true })).toBeVisible();
  await screenshot(page, "terminal-html-menu");
  await page.getByRole("menuitem", { name: "Open source", exact: true }).click();
  await expect(page.locator('[data-view-tab-bar] [role="tab"][data-tab-kind="file"][aria-label*="report.HTML"]')).toBeVisible();
  // One tab for the file: its page turned into its source in place.
  await expect(viewTab(page, "Terminal HTML")).toHaveCount(0);
  await expect(page.locator(".cm-activeLine").first()).toHaveText("<h1>Rendered terminal report</h1>");
  await screenshot(page, "terminal-html-source");
  await nativeCapture("terminal-html-source-native");
  // The View's 서식 | 원문 switch turns the same tab back to the page and to the source again.
  const sourceTab = page.locator('[data-view-tab-bar] [role="tab"][data-tab-kind="file"][aria-label*="report.HTML"]');
  const turned = page.locator(`[data-view-tab-bar] [role="tab"][data-display="${await sourceTab.getAttribute("data-display")}"]`);
  await page.locator('[data-document-form="source"]').click();
  await expect(turned).toHaveAttribute("data-tab-kind", "browser");
  await expect(sourceTab).toHaveCount(0);
  await page.locator('[data-browser-display] [data-document-form="formatted"]').click();
  await expect(turned).toHaveAttribute("data-tab-kind", "file");
  await expect(page.locator('[data-view-tab-bar] [role="tab"][data-tab-kind="browser"]')).toHaveCount(0);

  point = await pointOf(page, paneId, "HTML source label", { offset: 2 });
  await hoverLink(page, paneId, point);
  await page.mouse.click(point.x, point.y, { button: "right" });
  await page.getByRole("menuitem", { name: "Copy path", exact: true }).click();
  await expect.poll(copied).toBe(toPage(fs.realpathSync(html)));
  point = await pointOf(page, paneId, "src/report.HTML:2", { offset: 2 });
  await page.mouse.click(point.x, point.y, { button: "right" });
  await page.getByRole("menuitem", { name: revealMenuLabel, exact: true }).click();
  expect(await opened()).toEqual([{ how: "reveal", target: fs.realpathSync(html) }]);

  point = await pointOf(page, paneId, `${origin}/a.html`, { offset: 3 });
  await page.mouse.click(point.x, point.y, { button: "right" });
  await screenshot(page, "terminal-url-menu");
  await expect(page.getByRole("menuitem", { name: "Open in Hide", exact: true })).toBeVisible();
  await page.getByRole("menuitem", { name: "Copy link", exact: true }).click();
  await expect.poll(copied).toBe(`${origin}/a.html`);
  point = await pointOf(page, paneId, `${origin}/a.html`, { offset: 3 });
  await page.mouse.click(point.x, point.y, { button: "right" });
  await page.getByRole("menuitem", { name: "Open in default browser", exact: true }).click();
  expect(await opened()).toContainEqual({ how: "external", target: `${origin}/a.html` });

  point = await pointOf(page, paneId, "./src", { offset: 1 });
  await page.mouse.click(point.x, point.y, { button: "right" });
  await expect(page.getByRole("menuitem", { name: "Copy path", exact: true })).toBeVisible();
  await expect(page.getByRole("menuitem", { name: "Open source", exact: true })).toHaveCount(0);
  await page.keyboard.press("Escape");
  point = await pointOf(page, paneId, "MENU-END", { offset: 2 });
  await page.mouse.move(point.x, point.y);
  await page.mouse.click(point.x, point.y, { button: "right" });
  await expect(page.getByRole("menuitem", { name: "Copy link", exact: true })).toHaveCount(0);
  await expect(page.getByRole("menuitem", { name: "Copy path", exact: true })).toHaveCount(0);
  await page.keyboard.press("Escape");
  expect(sent.get("terminal_mouse.press") ?? 0).toBe(clicks);
  // Only the first click and Open source opened the file, each as the one
  // reveal_path any file of the checkout sends, the core opening its page
  // and then turning that tab into its source, and the switch turned it with
  // view_show_as alone: a right-click opens nothing,
  // also on Windows, where the menu comes after the button's release
  // (with-hide/hide-private#252).
  expect(sent.get("reveal_path")).toBe(2);
  expect(sent.get("view_show_as")).toBe(2);
  expect(sent.get("browser_open") ?? 0).toBe(0);
});

// hide-private issue 312: a URL exactly as wide as the pane that ends
// with a line break stays one link when the next line starts with a word,
// and a URL the terminal carried onto the next row is still one link. The
// pane runs a shell, not an agent, so the holder's soft-wrap rows decide
// for a plain URL; where the holder says none (`holderSoftWraps`), the
// full-width URL still joins the next word. A URL its program marked
// (OSC 8, as Claude Code and Codex mark theirs, issue 591) ends where its
// mark ends on every system, which the holder says itself. A drag copy
// reads the same rows.
test("a URL that fills its row is not joined to the next line, and one that wraps is one link", { tag: "@platform" }, async () => {
  ({ app } = await launchShell(run.env));
  await fitWindow(app, { width: 1024, height: 681 });
  const page = await shellPage(app);
  await withProbe(page);
  await enterWorkspace(page, "fixture");
  await page.evaluate(() => Object.defineProperty(navigator, "clipboard", { configurable: true, value: {
    writeText: async (text: string) => { (window as unknown as { copied: string }).copied = text; },
  } }));
  const copied = () => page.evaluate(() => (window as unknown as { copied?: string }).copied);
  const paneId = await page.evaluate(() => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneId()!);
  const cols = await paneCols(page, paneId);
  const fills = `${origin}/a.html?pad=`.padEnd(cols, "x");
  const marked = `${origin}/c.html?pad=`.padEnd(cols, "z");
  // One full row, then the rest on the next row alone.
  const wraps = `${`${origin}/b.html?pad=`.padEnd(cols, "y")}TAILEND`;
  expect(fills.length).toBe(cols);
  await print(page, paneId, [fills, "osc8 label", `\u001b]8;;${marked}\u001b\\${marked}\u001b]8;;\u001b\\`, "marked word", wraps, "WRAP-END"], "WRAP-END");
  // The rows below are read at the width they were printed at.
  expect(await paneCols(page, paneId)).toBe(cols);

  let point = await pointOf(page, paneId, fills, { offset: 3 });
  await hoverLink(page, paneId, point);
  await page.mouse.click(point.x, point.y, { button: "right" });
  await page.getByRole("menuitem", { name: "Copy link", exact: true }).click();
  await expect.poll(copied).toBe(holderSoftWraps ? fills : `${fills}osc8`);
  point = await pointOf(page, paneId, "marked word", { offset: 1 });
  await page.mouse.move(point.x, point.y);
  await quietFor(page, 500, "the word after a full-width marked URL is no link");
  await expect(page.locator(`[data-terminal="${paneId}"] .xterm-screen`)).not.toHaveClass(/xterm-cursor-pointer/);
  if (holderSoftWraps) {
    point = await pointOf(page, paneId, "osc8 label", { offset: 1 });
    await page.mouse.move(point.x, point.y);
    await quietFor(page, 500, "the word after a full-width URL is no link");
    await expect(page.locator(`[data-terminal="${paneId}"] .xterm-screen`)).not.toHaveClass(/xterm-cursor-pointer/);
  }

  // A drag from past the marked word back to before the first URL copies
  // the rows apart where they end. The pane's first column is under the
  // resize grab, so the press starts at the other end.
  const pressAt = await pointOf(page, paneId, "marked word", { offset: 11 });
  const first = await cellPoint(page, paneId, { row: (await cellOf(page, paneId, fills)).row, column: 0 });
  const cell = (await page.locator(`[data-terminal="${paneId}"] .xterm-screen`).boundingBox())!.width / cols;
  await page.mouse.move(pressAt.x, pressAt.y);
  await page.mouse.down();
  await page.mouse.move(first.x - cell, first.y, { steps: 8 });
  await page.mouse.up();
  const ended = holderSoftWraps ? "\n" : "";
  await expect.poll(() => page.evaluate((id) => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneSelection(id), paneId))
    .toBe(`${fills}${ended}osc8 label\n${marked}\nmarked word`);
  await page.mouse.click(pressAt.x, pressAt.y);

  point = await pointOf(page, paneId, "TAILEND", { offset: 2 });
  await hoverLink(page, paneId, point);
  await page.mouse.click(point.x, point.y, { button: "right" });
  await page.getByRole("menuitem", { name: "Copy link", exact: true }).click();
  await expect.poll(copied).toBe(wraps);
  await screenshot(page, "terminal-url-wrap");
});

/** A current native frame of this exact candidate, without activating any app, where the system can take one. */
async function nativeCapture(name: string): Promise<void> {
  const dir = process.env.HIDE_E2E_SCREENSHOT_DIR;
  if (!dir || !nativeWindowCapture) return;
  fs.mkdirSync(dir, { recursive: true });
  const pid = app!.process().pid!;
  const script = 'ObjC.import("CoreGraphics"); JSON.stringify(ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo($.kCGWindowListOptionOnScreenOnly | $.kCGWindowListExcludeDesktopElements, 0))).filter(w => w.kCGWindowLayer === 0 && w.kCGWindowOwnerPID === ' + pid + ').map(w => ({id:w.kCGWindowNumber,pid:w.kCGWindowOwnerPID})))';
  const listed = spawnSync("osascript", ["-l", "JavaScript", "-e", script], { encoding: "utf8", timeout: 10_000 });
  expect(listed.status, listed.stderr).toBe(0);
  const windows = JSON.parse(listed.stdout) as { id: number; pid: number }[];
  expect(windows).toHaveLength(1);
  fs.writeFileSync(path.join(dir, name + ".json"), JSON.stringify({ candidate: "worktree desktop/dist/main.js", ...windows[0], daemonPid: run.daemonPid() }, null, 2));
  const captured = spawnSync("screencapture", ["-x", "-o", "-l", String(windows[0]!.id), path.join(dir, name + ".png")], { encoding: "utf8", timeout: 10_000 });
  expect(captured.status, captured.stderr).toBe(0);
}

test("Korean prose links only the real path and opens that file", async () => {
  const checkout = path.join(fs.realpathSync(fixture.root), "fixture");
  fs.mkdirSync(path.join(checkout, "docs"), { recursive: true });
  fs.writeFileSync(path.join(checkout, "docs/README.md"), "# issue 271 exact file");
  ({ app } = await launchShell(run.env));
  await fitWindow(app, { width: 1024, height: 681 });
  const page = await shellPage(app);
  await withProbe(page);
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.webContents.setZoomFactor(0.4));
  await enterWorkspace(page, "fixture");
  const paneId = await page.evaluate(() => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneId()!);
  await showFiles(page);
  await print(page, paneId, ["보드 보기 (docs/README.md)에 C안을 추가했습니다.", "KOREAN-END"], "KOREAN-END");
  const lines = await page.evaluate((id) => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneText(id).split("\n"), paneId);
  const row = lines.findIndex((line) => line.startsWith("보드 보기"));
  expect(row).toBeGreaterThanOrEqual(0);
  // The fixture prefix occupies ten cells, then the opening bracket one.
  const point = await cellPoint(page, paneId, { row, column: 12 });
  await page.mouse.move(point.x, point.y);
  await nativeCapture("korean-prose-hover");
  await hoverLink(page, paneId, point);
  await nativeCapture("korean-prose-hover");
  for (const column of [10, 25, 26, 27]) {
    const outside = await cellPoint(page, paneId, { row, column });
    await page.mouse.move(outside.x, outside.y);
    await expect(page.locator('[data-terminal="' + paneId + '"] .xterm-screen')).not.toHaveClass(/xterm-cursor-pointer/);
  }
  await hoverLink(page, paneId, point);
  await page.mouse.click(point.x, point.y);
  await expect(viewTab(page, "README.md")).toBeVisible();
  await expect(page.locator(".cm-content")).toContainText("issue 271 exact file");
  await nativeCapture("korean-prose-open");

  for (const [written, selected] of [
    ["docs/원문.md)에", "docs/원문.md)에"],
    ["docs/괄호.md)", "docs/괄호.md)"],
    ["docs/위치.md:12:4", "docs/위치.md:12:4"],
  ]) {
    fs.writeFileSync(path.join(checkout, selected!), "# selected " + selected);
    fs.writeFileSync(path.join(checkout, selected!.split(/[):]/u)[0]!), "# shorter alternative");
    await print(page, paneId, ["확인 " + written, "COLLISION-" + selected], "COLLISION-" + selected);
    const lastCell = await cellOf(page, paneId, written!, written!.length - 1);
    const lastPoint = await cellPoint(page, paneId, lastCell);
    await hoverLink(page, paneId, lastPoint);
    await page.mouse.click(lastPoint.x, lastPoint.y);
    await expect(page.locator(".cm-content")).toContainText("selected " + selected);
  }
  await nativeCapture("korean-original-file");

  // Independent fixture names keep TTL hits from a prior collision from
  // deciding this one. Every shorter stage really exists alongside the winner.
  const collisions = [];
  for (let caseIndex = 0; caseIndex < 12; caseIndex += 1) {
    const stage = caseIndex % 6;
    const punctuation = caseIndex < 6 ? "" : ".";
    const base = "docs/composite-" + caseIndex + ".ts";
    const written = "(" + base + ":12:5)에" + punctuation;
    const spellings = [written, "(" + base + ":12:5)", base + ":12:5)에", base + ":12:5)", base + ":12:5", base];
    const selected = spellings[stage]!;
    for (const file of spellings.slice(stage)) {
      fs.mkdirSync(path.join(checkout, path.dirname(file)), { recursive: true });
      fs.writeFileSync(path.join(checkout, file), Array.from({ length: 20 }, (_, line) => "// selected " + file + " line " + (line + 1)).join("\n"));
    }
    await print(page, paneId, ["합성 " + written, "COMPOSITE-END-" + caseIndex], "COMPOSITE-END-" + caseIndex);
    const first = await cellOf(page, paneId, written);
    const text = stage === 5 ? spellings[4]! : selected;
    const start = first.column + (text.startsWith("(") ? 0 : 1);
    const end = start + [...text].reduce((cells, char) => cells + (/\p{Script=Hangul}/u.test(char) ? 2 : 1), 0);
    for (const column of [start, end - 1]) {
      const inside = await cellPoint(page, paneId, { row: first.row, column });
      await hoverLink(page, paneId, inside);
    }
    for (const column of [start - 1, end]) {
      const outside = await cellPoint(page, paneId, { row: first.row, column });
      await page.mouse.move(outside.x, outside.y);
      await expect(page.locator('[data-terminal="' + paneId + '"] .xterm-screen')).not.toHaveClass(/xterm-cursor-pointer/);
    }
    const inside = await cellPoint(page, paneId, { row: first.row, column: start });
    await hoverLink(page, paneId, inside);
    await nativeCapture("korean-composite-stage-" + caseIndex + "-hover");
    await page.mouse.click(inside.x, inside.y);
    await expect(page.locator(".cm-content")).toContainText("selected " + selected + " line ");
    if (stage === 5) await expect(page.locator(".cm-activeLine").first()).toHaveText("// selected " + selected + " line 12");
    collisions.push({ stage, punctuation, written, selected, range: { row: first.row, start, end }, line: stage === 5 ? 12 : null, column: stage === 5 ? 5 : null });
    await nativeCapture("korean-composite-stage-" + caseIndex + "-open");
  }
  if (process.env.HIDE_E2E_SCREENSHOT_DIR) fs.writeFileSync(path.join(process.env.HIDE_E2E_SCREENSHOT_DIR, "composite-click-observations.json"), JSON.stringify(collisions, null, 2));

  // A real IPC request still goes through the native host. Inject only an
  // unexpected filesystem failure; it must not establish a shorter link.
  fs.writeFileSync(path.join(checkout, "docs/fault.md"), "# native probe retry selected");
  await app.evaluate((_electron, failingPath) => {
    const fsp = process.getBuiltinModule("fs/promises") as typeof import("node:fs/promises");
    const realpath = fsp.realpath;
    (globalThis as { restoreLinkProbe?: () => void }).restoreLinkProbe = () => { fsp.realpath = realpath; };
    fsp.realpath = (async (...args: unknown[]) => {
      if (String(args[0]) === failingPath) throw Object.assign(new Error("private fixture " + failingPath), { code: "EIO" });
      return Reflect.apply(realpath, fsp, args);
    }) as typeof fsp.realpath;
  }, path.join(checkout, "docs/fault.md)에"));
  try {
    await print(page, paneId, ["오류 docs/fault.md)에", "FAULT-END"], "FAULT-END");
    const fault = await pointOf(page, paneId, "docs/fault.md", { offset: 2 });
    await page.mouse.move(fault.x, fault.y);
    await expect.poll(() => page.evaluate(() => (window as unknown as { __hideProbe: Probe }).__hideProbe.diagnostics?.().findLast((line) => line.includes("native path probe failed: EIO")) ?? null)).not.toBeNull();
    await expect(page.locator('[data-terminal="' + paneId + '"] .xterm-screen')).not.toHaveClass(/xterm-cursor-pointer/);
    const diagnostic = await page.evaluate(() => (window as unknown as { __hideProbe: Probe }).__hideProbe.diagnostics?.().findLast((line) => line.includes("native path probe failed: EIO")));
    expect(diagnostic).not.toContain(checkout);
  } finally {
    await app.evaluate(() => { (globalThis as { restoreLinkProbe?: () => void }).restoreLinkProbe!(); });
  }
  await print(page, paneId, ["재시도 docs/fault.md)에", "FAULT-RETRY-END"], "FAULT-RETRY-END");
  const retry = await pointOf(page, paneId, "docs/fault.md", { offset: 2 });
  await hoverLink(page, paneId, retry);
  await page.mouse.click(retry.x, retry.y);
  await expect(page.locator(".cm-content")).toContainText("native probe retry selected");
  await nativeCapture("korean-probe-retry-open");

  const grid = await page.evaluate((id) => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneGrid(id)!, paneId);
  const segments: string[] = [];
  while (["docs", ...segments].join("/").length < grid.cols + 10) segments.push("segment" + segments.length);
  const wrapped = ["docs", ...segments, "한글.md"].join("/");
  fs.mkdirSync(path.join(checkout, path.dirname(wrapped)), { recursive: true });
  fs.writeFileSync(path.join(checkout, wrapped), "# wrapped Korean selected");
  await print(page, paneId, ["확인 (" + wrapped + ")에서도", "WRAPPED-KOREAN-END"], "WRAPPED-KOREAN-END");
  const endCell = await cellOf(page, paneId, "한글.md");
  // Probe both halves of each Hangul glyph and the file extension.
  for (const extra of [0, 1, 2, 3, 4, 5, 6]) {
    const inside = await cellPoint(page, paneId, { row: endCell.row, column: endCell.column + extra });
    await hoverLink(page, paneId, inside);
  }
  const endPoint = await cellPoint(page, paneId, { row: endCell.row, column: endCell.column + 6 });
  await hoverLink(page, paneId, endPoint);
  await nativeCapture("korean-wrapped-hover");
  for (const extra of [7, 8, 9, 10, 11, 12]) {
    const outside = await cellPoint(page, paneId, { row: endCell.row, column: endCell.column + extra });
    await page.mouse.move(outside.x, outside.y);
    await expect(page.locator('[data-terminal="' + paneId + '"] .xterm-screen')).not.toHaveClass(/xterm-cursor-pointer/);
  }
  await hoverLink(page, paneId, endPoint);
  await page.mouse.click(endPoint.x, endPoint.y);
  await expect(page.locator(".cm-content")).toContainText("wrapped Korean selected");
  await nativeCapture("korean-wrapped-open");
});


/** The shared fixture has two splits; give unwrapped links one whole pane. */
async function zoomPane(page: Page, paneId: string): Promise<void> {
  await page.locator(`[data-terminal="${paneId}"]`).click({ button: "right" });
  await page.locator('[data-menu-item="toggle_zoom"]').click();
}

test("prose written straight against a bracket links only the path or address inside it", async () => {
  const checkout = path.join(fs.realpathSync(fixture.root), "fixture");
  fs.mkdirSync(path.join(checkout, "docs"), { recursive: true });
  fs.writeFileSync(path.join(checkout, "docs/README.md"), "# glued prose");
  ({ app } = await launchShell(run.env));
  await fitWindow(app, { width: 1024, height: 681 });
  const page = await shellPage(app);
  await withProbe(page);
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.webContents.setZoomFactor(0.4));
  await enterWorkspace(page, "fixture");
  const paneId = await page.evaluate(() => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneId()!);
  await showFiles(page);
  // Agents write Korean with no space before a bracket: only the path or the
  // address is the link, never the word before it or the marks around it.
  for (const [written, link] of [["캡처는(docs/README.md).", "docs/README.md"], [`열어뒀어요(${origin}/a.html). 이전에는`, `${origin}/a.html`], ["「docs/README.md」를", "docs/README.md"]] as const) {
    await print(page, paneId, [written, "GLUED-END-" + written.length], "GLUED-END-" + written.length);
    const first = await cellOf(page, paneId, link);
    for (const column of [first.column, first.column + link.length - 1]) await hoverLink(page, paneId, await cellPoint(page, paneId, { row: first.row, column }));
    for (const column of [first.column - 1, first.column - 2, first.column + link.length]) {
      const outside = await cellPoint(page, paneId, { row: first.row, column });
      await page.mouse.move(outside.x, outside.y);
      await expect(page.locator('[data-terminal="' + paneId + '"] .xterm-screen')).not.toHaveClass(/xterm-cursor-pointer/);
    }
  }
  await nativeCapture("glued-prose-hover");
  const glued = await cellOf(page, paneId, "docs/README.md");
  const point = await cellPoint(page, paneId, { row: glued.row, column: glued.column + 2 });
  await hoverLink(page, paneId, point);
  await page.mouse.click(point.x, point.y);
  await expect(page.locator(".cm-content")).toContainText("glued prose");
});

test("dense terminal path hover measures cold and warm native work", async () => {
  const checkout = path.join(fs.realpathSync(fixture.root), "fixture");
  fs.mkdirSync(path.join(checkout, "dense"), { recursive: true });
  // Half the row carries punctuation, prose and a location around its path;
  // the first plain path stays hoverable on the original baseline.
  const tokens = Array.from({ length: 12 }, (_, index) => {
    const base = "dense/f" + String(index).padStart(2, "0") + ".md";
    return index % 2 ? "(" + base + ":12:5)에" : base;
  });
  for (let index = 0; index < tokens.length; index += 1) {
    fs.writeFileSync(path.join(checkout, "dense/f" + String(index).padStart(2, "0") + ".md"), "# dense file " + index);
  }
  ({ app } = await launchShell(run.env));
  await fitWindow(app, { width: 1024, height: 681 });
  const page = await shellPage(app);
  await withProbe(page);
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.webContents.setZoomFactor(0.3));
  await enterWorkspace(page, "fixture");
  const paneId = await page.evaluate(() => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneId()!);
  await zoomPane(page, paneId);
  await expect.poll(() => page.evaluate((id) => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneGrid(id)?.cols ?? 0, paneId)).toBeGreaterThan(tokens.join(" ").length + 12);
  const grid = await page.evaluate((id) => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneGrid(id)!, paneId);
  await print(page, paneId, [tokens.join(" "), "DENSE-END"], "DENSE-END");
  const sourceHashes = Object.fromEntries([
    ["terminalLinks.ts", "../../web/src/terminalLinks.ts"],
    ["terminalLinkProvider.ts", "../../web/src/terminalLinkProvider.ts"],
    ["localPath.ts", "../src/main/localPath.ts"],
  ].map(([name, relative]) => [name!, createHash("sha256").update(fs.readFileSync(path.resolve(__dirname, relative!))).digest("hex")]));
  const cells = [...tokens.join(" ")].flatMap((char) => /\p{Script=Hangul}/u.test(char) ? [char, null] : [char]);
  while (cells.length < grid.cols) cells.push(" ");
  // Logical candidates use the actual parser source on this same unwrapped
  // fixture row. cwd and checkout root coincide, so physical lookup bases dedup.
  const logicalUniqueLookups = new Set(linkCandidates([cells], 0).flat().flatMap((candidate) =>
    candidate.target.kind === "path" ? [path.resolve(checkout, candidate.target.path)] : [],
  )).size;
  const pids = [app.process().pid!, run.daemonPid()!];
  const hostLoad = () => {
    const result = spawnSync("ps", ["-o", "pid=,%cpu=,rss=", "-p", pids.join(",")], { encoding: "utf8" });
    expect(result.status, result.stderr).toBe(0);
    const processes = result.stdout.trim().split("\n").map((line) => {
      const [pid, cpuPercent, rssKiB] = line.trim().split(/\s+/u).map(Number);
      return { pid, cpuPercent, rssKiB };
    });
    expect(processes).toHaveLength(2);
    return { at: new Date().toISOString(), machineLoadAverage: os.loadavg(), freeMemoryBytes: os.freemem(), processes };
  };
  // Observe the real IPC handler and native filesystem calls, preserving
  // every argument, answer and refusal. These taps live only in this app.
  await app.evaluate(({ ipcMain }) => {
    type Counts = { paths: string[]; batchSizes: number[]; realpath: number; stat: number };
    const counts: Counts = { paths: [], batchSizes: [], realpath: 0, stat: 0 };
    (globalThis as { linkCounts?: Counts }).linkCounts = counts;
    const handlers = (ipcMain as unknown as { _invokeHandlers: Map<string, (...args: unknown[]) => unknown> })._invokeHandlers;
    const original = handlers.get("hide:probe-paths")!;
    handlers.set("hide:probe-paths", (event, paths) => {
      const request = paths as string[];
      counts.paths.push(...request);
      counts.batchSizes.push(request.length);
      return original(event, paths);
    });
    const fsp = process.getBuiltinModule("fs/promises") as typeof import("node:fs/promises");
    const realpath = fsp.realpath;
    const stat = fsp.stat;
    fsp.realpath = ((...args: unknown[]) => { counts.realpath += 1; return Reflect.apply(realpath, fsp, args); }) as typeof fsp.realpath;
    fsp.stat = ((...args: unknown[]) => { counts.stat += 1; return Reflect.apply(stat, fsp, args); }) as typeof fsp.stat;
  });
  const samples = [];
  for (let trial = 0; trial < 5; trial += 1) {
    if (trial > 0) {
      await page.mouse.move(0, 0);
      await page.reload();
      await expect.poll(() => page.evaluate(() => typeof (window as { __hideProbe?: unknown }).__hideProbe)).toBe("object");
      await expect.poll(() => page.evaluate((id) => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneText(id).includes("DENSE-END"), paneId)).toBe(true);
    }
    const point = await pointOf(page, paneId, tokens[0]!, { offset: 2 });
    const away = await pointOf(page, paneId, "DENSE-END", { offset: 2 });
    for (const phase of ["cold", "warm"]) {
      await page.mouse.move(away.x, away.y);
      await expect(page.locator('[data-terminal="' + paneId + '"] .xterm-screen')).not.toHaveClass(/xterm-cursor-pointer/);
      await measureFor(page, 400, "deliberate idle sampling interval, outside the hover latency boundary"); // Deliberate idle sampling interval, outside the hover latency boundary.
      const idleHostLoad = hostLoad();
      await app.evaluate(() => {
        const counts = (globalThis as { linkCounts?: { paths: string[]; batchSizes: number[]; realpath: number; stat: number } }).linkCounts!;
        counts.paths = []; counts.batchSizes = []; counts.realpath = 0; counts.stat = 0;
      });
      const start = performance.now();
      try { await hoverLink(page, paneId, point); }
      catch (error) {
        console.log("dense hover failed", { trial, phase, point, grid }, await app.evaluate(() => (globalThis as { linkCounts?: unknown }).linkCounts));
        await nativeCapture("dense-failed");
        throw error;
      }
      const latencyMs = performance.now() - start;
      const counts = await app.evaluate(() => {
        const counts = (globalThis as { linkCounts?: { paths: string[]; batchSizes: number[]; realpath: number; stat: number } }).linkCounts!;
        return { hostUniqueLookups: new Set(counts.paths).size, batchSizes: counts.batchSizes, nativeRealpath: counts.realpath, nativeStat: counts.stat };
      });
      const drivenHostLoad = hostLoad();
      const providerDiagnostic = await page.evaluate(() => (window as unknown as { __hideProbe: Probe }).__hideProbe.diagnostics?.().filter((line) => line.startsWith("terminal link: path_probe ")).at(-1) ?? null);
      const fields = providerDiagnostic ? Object.fromEntries([...providerDiagnostic.matchAll(/(\w+)=(\d+)/gu)].map((match) => [match[1]!, Number(match[2])])) : null;
      if (fields) {
        expect(fields.unique).toBe(logicalUniqueLookups);
        expect(fields.cache_misses).toBe(counts.hostUniqueLookups);
        if (phase === "warm") expect(fields.cache_hits).toBe(logicalUniqueLookups);
      }
      expect(counts.hostUniqueLookups).toBeLessThanOrEqual(512);
      expect(counts.batchSizes.every((size) => size <= 64)).toBe(true);
      if (phase === "warm") expect(counts.hostUniqueLookups + counts.nativeRealpath + counts.nativeStat).toBe(0);
      samples.push({ trial, phase, cacheState: phase === "cold" ? "new renderer, empty provider cache" : "same renderer, preceding hover within 10s TTL", logicalUniqueLookups: fields?.unique ?? logicalUniqueLookups, cacheMisses: fields?.cache_misses ?? counts.hostUniqueLookups, providerDiagnostic, latencyMs, ...counts, idleHostLoad, drivenHostLoad });
      // The baseline and candidate take the same extra pointer movement,
      // outside the measured hover. Only the candidate links this suffix token.
      const suffix = await pointOf(page, paneId, tokens[1]!, { offset: 2 });
      await page.mouse.move(suffix.x, suffix.y);
      const screen = page.locator('[data-terminal="' + paneId + '"] .xterm-screen');
      if (fields) await expect(screen).toHaveClass(/xterm-cursor-pointer/);
      else await expect(screen).not.toHaveClass(/xterm-cursor-pointer/);
    }
  }
  await nativeCapture("dense-hover");
  const evidence = JSON.stringify({ sourceHashes, workload: tokens, grid, logicalBoundary: "provider diagnostic when available, cross-checked against actual parser on identical unwrapped fixture cells with cwd=root; original baseline lacks count diagnostics and uses its parser plus real IPC misses", hostBoundary: "unique paths received by real native IPC handler, equal to admitted cache misses in this below-budget workload", loadBoundary: "idle after 400ms without input; driven immediately after one hover; ps CPU is the platform recent average, RSS in KiB; machine load is 1/5/15 minute average", latencyBoundary: "driver mouse movement to observed xterm pointer class, includes IPC and polling", samples }, null, 2);
  await test.info().attach("dense-hover", { body: evidence, contentType: "application/json" });
  const dir = process.env.HIDE_E2E_SCREENSHOT_DIR;
  if (dir) fs.writeFileSync(path.join(dir, "dense-hover-metrics.json"), evidence);
});
