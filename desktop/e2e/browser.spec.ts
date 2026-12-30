// Browser displays end to end (issue 155): a page opened by `hide browser
// open` from an agent's pane, by the Explorer, and by the toolbar shows in a
// View area as a native view the desktop main process owns, follows its
// slot, survives a move between areas without loading again, freezes under
// a shell overlay, ends its renderer when closed, comes back after a
// relaunch, and is a quiet notice in a plain browser tab. Everything runs on
// a private engine, hided and Electron profile (see `fixture.ts`).

import { chromium, expect, type ElectronApplication, type Page } from "@playwright/test";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import type { AddressInfo } from "node:net";
import path from "node:path";
import { corePaneFocus, focusPane, focusTab, newTab, openProject, runInPaneKeepingFocus, viewPane, waitForPaneInput, withControl } from "../../web/e2e/daemon-actions";
import type { AgentFixture } from "../../web/e2e/engine-fixture";
import { fixtureExecutable } from "../../web/e2e/platform-fixture";
import { testBrowserArgs } from "../../web/e2e/browser-launch.cjs";
import { chooseExpand, countSent, enterWorkspace, enterWorkspaceWithLane, hideExplorer, showDocuments, showExplorer, showProjectRow } from "../../web/e2e/wire";
import { agentPane } from "../../web/e2e/agent-pane";
import { fitWindow, focusPage, hostLog, launchShell, NEEDS_FOCUS, nodeOf, relaunch, screenshot, shellPage, startStack, test, type Isolated, type Stack } from "./fixture";
import { dumpOnFailure } from "../../web/e2e/failure-dump";
import { compositorPresents, quietFor } from "../../web/e2e/wait";
import { withProbe, type Probe } from "./terminal-probe";

test.describe.configure({ timeout: 240_000 });
test.use({ actionTimeout: 15_000 });

let stack: Stack;
let fixture: AgentFixture;
let run: Isolated;
let app: ElectronApplication | null = null;
let server: http.Server;
let origin: string;
/** The headers of the last request the fixture's server answered, by its path. */
const received = new Map<string, http.IncomingHttpHeaders>();
let cliSequence = 0;
let nativeModifiers = new Set<string>();

const PAGES: Record<string, string> = {
  "/a.html": '<!doctype html><meta charset="utf-8"><title>Page A</title><body style="background:lavender"><h1>Page A</h1><input id="q" aria-label="query">',
  "/b.html": '<!doctype html><meta charset="utf-8"><title>Page B</title><body style="background:honeydew"><h1>Page B</h1><input id="q" aria-label="Page B input" autofocus>',
  "/c.html": '<!doctype html><meta charset="utf-8"><title>Page C</title><body style="background:mistyrose"><h1>Page C</h1>',
  "/form.html": '<!doctype html><meta charset="utf-8"><title>Form</title><body style="background:beige"><input id="name" aria-label="Name"><button onclick="document.getElementById(\'out\').textContent=\'sent: \'+document.getElementById(\'name\').value">Send</button><p id="out"></p>',
  "/korean.html": '<!doctype html><meta charset="utf-8"><title>한글 브라우저</title><body style="font:16px system-ui"><h1>작업 공간 검증</h1><p>다른 영역의 내용과 선택은 읽을 수 있어야 합니다.</p><input aria-label="한글 입력" value="한글 확인"><script>window.tabKeys=0;addEventListener("keydown",e=>{if(e.code==="Tab")window.tabKeys++})</script>',
  "/signin.html": '<!doctype html><meta charset="utf-8"><title>Sign in</title><body style="background:aliceblue"><h1>Sign in</h1>',
  // A sign-in popup reports to the page that opened it and closes itself.
  "/popup.html": '<!doctype html><meta charset="utf-8"><title>Popup</title><script>window.opener.postMessage("signed-in", "*"); window.close();</script>',
  // A sign-in popup that tells its opener the user agent its own script reads.
  "/identity.html": '<!doctype html><meta charset="utf-8"><title>Identity</title><script>window.opener.postMessage(navigator.userAgent, "*"); window.close();</script>',
  "/stay.html": '<!doctype html><meta charset="utf-8"><title>Stay</title><h1>Stay</h1>',
  // A title long enough that a tab's hint wraps over several lines.
  "/long.html": '<!doctype html><meta charset="utf-8"><title>Quarterly report draft with every section, appendix and reviewer note the team asked for</title><body style="background:lavender"><h1>Long</h1>',
  // A site that lays out for phones below 768 CSS pixels, as most do.
  "/site.html": '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Site</title><style>body{margin:0;font:16px system-ui}nav{display:flex;gap:16px;padding:12px;background:#1e293b;color:#fff}@media (max-width:767px){nav span+span{display:none}}</style><nav><span>Northwind</span><span>Docs</span><span>Pricing</span></nav><h1>Ship your storefront</h1>',
  "/site-2.html": '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Site two</title><h1>Second page</h1>',
  // A dashboard that loads itself again every second.
  "/refresh.html": '<!doctype html><meta charset="utf-8"><meta http-equiv="refresh" content="1"><title>Refresh</title><h1>Refresh</h1>',
};
/** Answers with a server-side redirect to another app's link, the way a sign-in hands back to a native app. */
const APP_REDIRECT = "/to-app";

test.beforeAll(async () => {
  server = http.createServer((request, response) => {
    received.set(request.url ?? "", request.headers);
    if (request.url === APP_REDIRECT) {
      response.writeHead(302, { location: "hide-e2e-app://redirected" });
      response.end();
      return;
    }
    const body = PAGES[request.url ?? ""];
    response.writeHead(body ? 200 : 404, { "content-type": "text/html; charset=utf-8" });
    response.end(body ?? "not found");
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
});

test.afterAll(async () => {
  await new Promise((resolve) => server?.close(resolve));
});

test.beforeEach(async () => {
  received.clear();
  stack = await startStack(test.info().title.split(":")[0]!, { agents: false });
  fixture = stack.fixture;
  run = stack.run;
});

test.afterEach(async () => {
  let releaseFailure: string | null = null;
  if (nativeModifiers.size) {
    const released = releaseNativeModifiers();
    if (released.status !== 0) releaseFailure = String(released.stderr) || "native modifier release failed";
  }
  const info = test.info();
  if (info.status !== info.expectedStatus) console.log(hostLog(run.env).map((line) => JSON.stringify(line)).join("\n"));
  await app?.close().catch(() => undefined);
  app = null;
  stack.stop();
  expect(releaseFailure).toBeNull();
});

type View = { id: number; url: string; title: string; visible: boolean; bounds: { x: number; y: number; width: number; height: number }; pid: number };

/** Every page view the window holds, as the main process sees it; a page's popup is a child window, not this one. */
function views(): Promise<View[]> {
  return app!.evaluate(({ BrowserWindow }) =>
    (BrowserWindow.getAllWindows().find((window) => window.getParentWindow() === null)?.contentView.children ?? []).flatMap((child) => {
      const contents = (child as { webContents?: Electron.WebContents }).webContents;
      if (!contents) return [];
      return [{ id: contents.id, url: contents.getURL(), title: contents.getTitle(), visible: child.getVisible(), bounds: child.getBounds(), pid: contents.getOSProcessId() }];
    }),
  );
}

async function viewOf(url: string): Promise<View> {
  let found: View | undefined;
  await expect.poll(async () => (found = (await views()).find((view) => view.url === url)) !== undefined, { timeout: 20_000 }).toBe(true);
  return found!;
}

/** Waits until the host shows the page at `url` and the core's snapshot selects its display in its area. */
async function shownAndSelected(page: Page, url: string, displayId: string): Promise<void> {
  const selected = page.locator(`[data-view-tab-bar] [aria-selected=true][data-display="${displayId}"]`);
  await expect.poll(async () => (await viewOf(url)).visible && (await selected.count()) === 1, { message: "the host shows the page and the core selects it in its area" }).toBe(true);
}

/** Runs `script` in the page of the view showing `url`. */
function inPage<T>(url: string, script: string): Promise<T> {
  return app!.evaluate(
    ({ BrowserWindow }, { url, script }) => {
      const child = BrowserWindow.getAllWindows().find((window) => window.getParentWindow() === null)!.contentView.children.find(
        (view) => (view as { webContents?: Electron.WebContents }).webContents?.getURL() === url,
      ) as unknown as { webContents: Electron.WebContents } | undefined;
      if (!child) throw new Error(`no view shows ${url}`);
      return child.webContents.executeJavaScript(script) as Promise<T>;
    },
    { url, script },
  );
}

/** A browser display's tab, by the address or title its label carries. */
function tab(page: Page, text: string) {
  return page.locator(`[data-view-tab-bar] [role="tab"][data-display][aria-label*="${text}"]`);
}

/** Where a browser display's slot sits, in window points (the shell runs at zoom 1). */
async function slotBounds(page: Page, displayId: string): Promise<View["bounds"]> {
  const box = (await page.locator(`[data-browser-slot="${displayId}"]`).boundingBox())!;
  const x = Math.round(box.x);
  const y = Math.round(box.y);
  return { x, y, width: Math.round(box.x + box.width) - x, height: Math.round(box.y + box.height) - y };
}

/** The window this run draws in: a CI runner's whole screen width, and a height its work area holds. */
const WINDOW = { width: 1024, height: 640 };

/** The window as macOS draws it, page views included, captured by window id without focusing it. */
async function windowShot(name: string, requireNative = false): Promise<void> {
  const dir = process.env.HIDE_E2E_SCREENSHOT_DIR;
  if (!dir) return;
  const source = await app!.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.getMediaSourceId());
  const shot = spawnSync("/usr/sbin/screencapture", ["-x", "-o", "-l", source.split(":")[1]!, path.join(dir, `${name}.png`)], { encoding: "utf8" });
  if (requireNative) {
    expect(shot.status, shot.stderr).toBe(0);
    fs.writeFileSync(path.join(dir, `${name}.json`), JSON.stringify({
      candidate: "worktree desktop/dist/main.js", pid: app!.process().pid,
      window: source.split(":")[1], daemonPid: run.daemonPid(),
      method: "screencapture exact background window", collectedAt: new Date().toISOString(),
    }, null, 2));
  }
  if (shot.status !== 0) {
    const png = await app!.evaluate(async ({ BrowserWindow }) => (await BrowserWindow.getAllWindows()[0]!.capturePage()).toPNG().toString("base64"));
    fs.writeFileSync(path.join(dir, `${name}.png`), Buffer.from(png, "base64"));
  }
  expect(fs.existsSync(path.join(dir, `${name}.png`)), "native window capture is missing").toBe(true);
}

/** Capture the candidate's live native page when macOS denies window capture. */
async function nativePageShot(url: string, name: string): Promise<void> {
  const dir = process.env.HIDE_E2E_SCREENSHOT_DIR;
  if (!dir) return;
  const png = await app!.evaluate(async ({ BrowserWindow }, target) => {
    const child = BrowserWindow.getAllWindows()[0]!.contentView.children.find(
      (view) => (view as { webContents?: Electron.WebContents }).webContents?.getURL() === target,
    ) as unknown as { webContents: Electron.WebContents } | undefined;
    if (!child) throw new Error(`native page missing: ${target}`);
    return (await child.webContents.capturePage()).toPNG().toString("base64");
  }, url);
  fs.writeFileSync(path.join(dir, `${name}.png`), Buffer.from(png, "base64"));
}

/** A tab in the fixture's checkout that is made without being shown, so the operator's tab stays in front. */
async function backgroundTab(label: string): Promise<{ tab: string; pane: string }> {
  return withControl(stack.daemon, async (control) => {
    const focused = await control.until((rest) => corePaneFocus(rest) ?? undefined, "the operator's pane");
    const made = await newTab(control, fixture, label);
    await focusTab(control, fixture, fixture.tab);
    // A tab selection can choose its other split. Preserve the actual pane:
    // only that pane's browser open brings a page forward on this checkout.
    await focusPane(control, focused);
    return made;
  });
}

async function cliFromPane(args: string[], pane = fixture.panes[0]): Promise<Record<string, unknown>> {
  // The pane is the one an agent runs in, whichever the operator is in: the command must not take the keyboard from it.
  const name = `desktop-cli-${++cliSequence}`;
  const result = await dumpOnFailure("pane command", async () => {
    const page = await shellPage(app!);
    return {
      pane, name,
      terminal: await page.evaluate((id) => (window as unknown as { __hideProbe?: Probe }).__hideProbe?.paneText(id), pane),
      files: Object.fromEntries(["out", "err", "status"].map(extension => {
        const file = path.join(fixture.root, `${name}.${extension}`);
        return [extension, fs.existsSync(file) ? fs.readFileSync(file, "utf8").slice(-8192) : null];
      })),
    };
  }, () => runInPaneKeepingFocus(fixture, stack.daemon, pane, name, {
    env: { HIDE_STATE_DIR: run.env.HIDE_STATE_DIR! },
    argv: [path.resolve("..", "target", "debug", fixtureExecutable("hide")), ...args],
    stdout: true,
  }));
  return { status: result.status, ...(JSON.parse(result.stdout.trim().split("\n").at(-1) || "{}") as Record<string, unknown>) };
}

function openFromCli(target: string, extra: string[] = []): Promise<Record<string, unknown>> {
  return cliFromPane(["browser", "open", target, ...extra]);
}

/**
 * Where each native page's load stands now, and which of them Playwright has
 * taken charge of: a page whose route never came has not started loading, one
 * the network holds waits for its response, one whose renderer holds it has
 * its response and no committed address, and one that loaded and went
 * unreported has neither (with-hide/hide-private#221). Addresses without their
 * hash, which carries the daemon's token on the shell's.
 */
async function loadSides(): Promise<unknown> {
  const native = await app!.evaluate(({ BrowserWindow }) =>
    (BrowserWindow.getAllWindows().find((window) => window.getParentWindow() === null)?.contentView.children ?? []).flatMap((child) => {
      const contents = (child as { webContents?: Electron.WebContents }).webContents;
      if (!contents) return [];
      return [{
        id: contents.id, url: contents.getURL().split("#")[0], loading: contents.isLoading(), mainFrame: contents.isLoadingMainFrame(),
        waitingForResponse: contents.isWaitingForResponse(), pid: contents.getOSProcessId(), crashed: contents.isCrashed(),
      }];
    }),
  );
  const playwright = app!.context().pages().map((page) => page.url().split("#")[0]);
  const host = hostLog(run.env).filter((line) => line.event.startsWith("browser."));
  return { at: new Date().toISOString(), native, playwright, host };
}

/** The first page of a test opened from the operator's pane and waited for, with where its load stood if it did not end. */
function openLoaded(target: string, expected: Record<string, unknown> = { ok: true }): Promise<Record<string, unknown>> {
  return dumpOnFailure("first page load", loadSides, async () => {
    const opened = await openFromCli(target, ["--wait"]);
    expect(opened).toMatchObject(expected);
    return opened;
  });
}

/** Waits until the view showing `url` covers its display's slot as the shell lays it out now. */
async function expectOnSlot(page: Page, url: string, displayId: string): Promise<void> {
  await expect
    .poll(async () => {
      const placed = { view: (await viewOf(url)).bounds, slot: await slotBounds(page, displayId) };
      return JSON.stringify(placed.view) === JSON.stringify(placed.slot) ? "on its slot" : placed;
    })
    .toBe("on its slot");
}

async function displayIdOf(page: Page, text: string): Promise<string> {
  await expect(tab(page, text)).toBeVisible({ timeout: 20_000 });
  return (await tab(page, text).getAttribute("data-display"))!;
}

// The native child-view lifetime is shared; the pane CLI uses cmd on Windows
// and a POSIX shell elsewhere, through the same portable fixture boundary, so
// one width of it runs there; what the narrow one adds is the web shell's.
for (const width of [1500, 720]) {
test(`browser: a page an agent the operator is not watching opens loads on no desk, takes page commands and comes onto a desk as the same page (${width}px)`, width === 1500 ? { tag: "@platform" } : {}, async () => {
  // PRD lane-desk-pair-view B1, B32, D-37: a background open lands on no
  // desk, still loads and takes every hide browser command; B10, D-20: put
  // on a desk it is the page that loaded, never a second one.
  ({ app } = await launchShell(run.env));
  await fitWindow(app, { width, height: 900 });
  const page = await shellPage(app);
  await enterWorkspaceWithLane(page, "fixture");
  const { tab: other, pane: otherPane } = await backgroundTab("Other tab");
  // A plain shell's open lands on the desk in front; an agent's lands on none.
  const agent = await agentPane(fixture, run.env.HIDE_STATE_DIR!, otherPane);
  const asAgent = async (args: string[]) => {
    const { status, out } = await agent(args);
    return { status, ...(JSON.parse(out.trim().split("\n").at(-1) || "{}") as Record<string, unknown>) } as Record<string, unknown> & { status: number };
  };
  await withControl(stack.daemon, async (control) => {
    await focusTab(control, fixture, fixture.tab);
    await focusPane(control, fixture.panes[0]!);
  });
  await expect(page.locator(`[data-agent-tab-bar] [data-tab="${fixture.tab}"]`)).toHaveAttribute("aria-selected", "true");
  const url = `${origin}/a.html`;
  const form = `${origin}/form.html`;
  const opened = await openLoaded(url, { status: 0, ok: true, value: { page: { state: "loaded" } } });
  const a = (opened.value as { view_id: string }).view_id;
  await shownAndSelected(page, url, a);
  const mark = async (id: number, script: string) => app!.evaluate(({ webContents }, { id, script }) => webContents.fromId(id)!.executeJavaScript(script), { id, script });
  const original = await viewOf(url);
  await mark(original.id, "window.marker='A'; document.getElementById('q').value='A 한글 입력'");

  // The other tab's agent opens a page: it loads with no slot and the
  // operator's desk, tab and page stay as they were.
  const background = await asAgent(["browser", "open", form, "--wait"]);
  expect(background).toMatchObject({ status: 0, ok: true, value: { page: { state: "loaded" } } });
  const f = (background.value as { view_id: string }).view_id;
  await expect(tab(page, "Form")).toHaveCount(0);
  await expect(page.locator(`[data-view-tab-bar] [aria-selected=true][data-display="${a}"]`)).toBeVisible();
  await expect(page.locator(`[data-agent-tab-bar] [data-tab="${fixture.tab}"]`)).toHaveAttribute("aria-selected", "true");
  const offDesk = await viewOf(form);
  expect(offDesk.visible).toBe(false);
  expect((await viewOf(url)).visible).toBe(true);
  expect(await mark(original.id, "[window.marker, document.getElementById('q').value]")).toEqual(["A", "A 한글 입력"]);

  // Its agent reads and drives it there.
  const shot = await agent(["browser", "snapshot", f]);
  expect(shot.status, shot.out).toBe(0);
  const refOf = (line: RegExp) => shot.out.split("\n").find((row) => line.test(row))?.trim().split(" ")[0];
  const name = refOf(/textbox "Name"/), send = refOf(/button "Send"/);
  expect([name, send], shot.out).toEqual([expect.stringMatching(/^@\d+$/), expect.stringMatching(/^@\d+$/)]);
  const filled = await asAgent(["browser", "fill", f, name!, "한글 이름"]);
  expect(filled, JSON.stringify(filled)).toMatchObject({ status: 0, ok: true });
  const clicked = await asAgent(["browser", "click", f, send!]);
  expect(clicked, JSON.stringify(clicked)).toMatchObject({ status: 0, ok: true });
  expect(await inPage(form, "document.getElementById('out').textContent")).toBe("sent: 한글 이름");
  await expect.poll(async () => (await views()).filter((view) => view.url === url && view.visible).map((view) => view.id)).toEqual([original.id]);

  // The operator goes to the other tab and its agent shows the page there:
  // the same contents take the desk's slot, with what was typed still in it.
  const screen = page.locator("[data-workspace-screen]");
  if ((await screen.getAttribute("data-lane-mode")) !== "closed") {
    // A floating tool, or a desk in a narrow body, can cover the agents' tab strip (PRD right-lane B2; D-50).
    await menuClick("toggle_lane");
    await expect(screen).toHaveAttribute("data-lane-mode", "closed");
  }
  await page.locator(`[data-agent-tab-bar] [data-tab="${other}"]`).click();
  await expect(page.locator(`[data-agent-tab-bar] [data-tab="${other}"]`)).toHaveAttribute("aria-selected", "true");
  expect(await asAgent(["view", "select", f])).toMatchObject({ status: 0, ok: true });
  await showDocuments(page);
  await shownAndSelected(page, form, f);
  expect((await viewOf(form)).id).toBe(offDesk.id);
  await expectOnSlot(page, form, f);
  expect(await inPage(form, "document.getElementById('out').textContent")).toBe("sent: 한글 이름");
  await expect.poll(async () => (await views()).filter((view) => view.url === form).length).toBe(1);
  // On the desk it lays out at its slot's own size, no longer the off-screen one.
  expect(await inPage(form, "innerWidth")).toBe((await viewOf(form)).bounds.width);
  await compositorPresents(page);
  await windowShot(`off-desk-page-on-desk-${width}`, process.platform === "darwin");
  if (width !== 1500) return;

  // A relaunch loads none of the pages that loaded on no desk before it: the
  // core still holds their loads, and they load when shown or driven. The
  // operator goes back to their own tab, so the agent's next page lands on no desk.
  await page.locator(`[data-agent-tab-bar] [data-tab="${fixture.tab}"]`).click();
  await expect(page.locator(`[data-agent-tab-bar] [data-tab="${fixture.tab}"]`)).toHaveAttribute("aria-selected", "true");
  const later = await asAgent(["browser", "open", `${origin}/b.html`, "--wait"]);
  expect(later).toMatchObject({ status: 0, ok: true, value: { page: { state: "loaded" } } });
  const b = (later.value as { view_id: string }).view_id;
  expect((await viewOf(`${origin}/b.html`)).visible).toBe(false);
  const offScreenLoads = () => hostLog(run.env).filter((line) => line.event === "browser.loaded_off_screen").length;
  const before = offScreenLoads();
  await app.close();
  app = await relaunch(run.env);
  const again = await shellPage(app);
  await enterWorkspace(again, "fixture");
  // A page drawn on a desk means the shell has sent the core's inventory.
  await expect.poll(async () => (await views()).some((view) => view.visible), { timeout: 20_000 }).toBe(true); // wait-ok: the relaunched host draws its first page on a desk
  expect((await views()).some((view) => view.url === `${origin}/b.html`)).toBe(false);
  expect(offScreenLoads()).toBe(before);
  // Its agent's next command loads it again where it is.
  const read = await agent(["browser", "snapshot", b]);
  expect(read.status, read.out).toBe(0);
  expect((await viewOf(`${origin}/b.html`)).visible).toBe(false);
});
}

test("browser: a page opens from an agent's pane, follows its area, moves without loading again, freezes under the palette and ends with its display", async () => {
  const report = path.join(fixture.root, "fixture", "리포트 1.html");
  fs.writeFileSync(report, '<!doctype html><meta charset="utf-8"><title>Local report</title><h1>리포트</h1>');
  ({ app } = await launchShell(run.env));
  // The window is the size this run needs, whatever the machine's screen:
  // a CI runner's screen is 1024 points wide.
  await fitWindow(app, WINDOW);
  const page = await shellPage(app);
  await withProbe(page);
  await enterWorkspaceWithLane(page, "fixture");
  const checkout = path.join(fs.realpathSync(fixture.root), "fixture");

  // `hide browser open` from an agent's pane opens the page in that pane's
  // Workspace and answers with the core's receipt.
  const opened = await openFromCli(`${origin}/a.html`, ["--wait"]);
  expect(opened).toMatchObject({ status: 0, ok: true, value: { context: { device_id: nodeOf(run!.env), checkout_path: checkout }, page: { state: "loaded" } } });
  expect(await cliFromPane(["view", "show", (opened.value as { view_id: string }).view_id])).toMatchObject({ status: 0, ok: true, value: { view: { page: { state: "loaded" } } } });
  const a = await displayIdOf(page, "Page A");
  let pageA = await viewOf(`${origin}/a.html`);
  await expect.poll(async () => (await viewOf(`${origin}/a.html`)).visible).toBe(true);
  await expectOnSlot(page, `${origin}/a.html`, a);
  await inPage(`${origin}/a.html`, "window.__hideMarker = 'a'");

  // Hangul reaches the page's field as committed text.
  await inPage(`${origin}/a.html`, "document.getElementById('q').focus()");
  await app.evaluate(({ BrowserWindow }, url) => {
    const child = BrowserWindow.getAllWindows()[0]!.contentView.children.find((view) => (view as { webContents?: Electron.WebContents }).webContents?.getURL() === url) as unknown as { webContents: Electron.WebContents };
    child.webContents.insertText("한글 입력");
  }, `${origin}/a.html`);
  expect(await inPage(`${origin}/a.html`, "document.getElementById('q').value")).toBe("한글 입력");

  // A second page opens in the calling pane's Workspace.
  expect(await openFromCli(`${origin}/b.html`)).toMatchObject({ status: 0, ok: true });
  const b = await displayIdOf(page, "Page B");
  await inPage(`${origin}/b.html`, "window.__hideMarker = 'b'");
  const pageB = await viewOf(`${origin}/b.html`);
  await expect.poll(async () => (await viewOf(`${origin}/a.html`)).visible).toBe(false);

  // Two View areas side by side need the lane's width: the files tool is
  // expanded over the body (PRD right-lane B8). The menu below reads the
  // geometry drawn when it opens, so it offers Split right once the lane
  // has drawn expanded.
  await widenFiles(page);

  // Split right moves B into a new area: both pages show, neither loaded again.
  await tab(page, "Page B").click({ button: "right" });
  await page.locator('[data-menu-group="split"]').hover();
  const splitRight = page.locator('[role="menu"] [data-menu-item="split_right"]');
  await expect(splitRight, (await splitRight.textContent()) ?? "").not.toHaveAttribute("aria-disabled", "true");
  await splitRight.click();
  await expect(page.locator("[data-view-area-id]")).toHaveCount(2);
  await tab(page, "Page A").click();
  await expect.poll(async () => (await views()).filter((view) => view.visible).length).toBe(2);
  expect(await inPage(`${origin}/a.html`, "window.__hideMarker")).toBe("a");
  expect(await inPage(`${origin}/b.html`, "window.__hideMarker")).toBe("b");
  expect((await viewOf(`${origin}/a.html`)).pid).toBe(pageA.pid);
  expect((await viewOf(`${origin}/b.html`)).pid).toBe(pageB.pid);
  await expectOnSlot(page, `${origin}/b.html`, b);
  await nativePageShot(`${origin}/a.html`, "browser-native-page-a");
  await nativePageShot(`${origin}/b.html`, "browser-native-page-b");

  // A narrower window moves the pages with their slots.
  await fitWindow(app, { width: WINDOW.width - 160, height: WINDOW.height - 80 });
  await expectOnSlot(page, `${origin}/b.html`, b);
  await expectOnSlot(page, `${origin}/a.html`, a);
  await windowShot("browser-two-areas");

  // A divider drag marks the root: both pages give way to their stills, so
  // the guide draws over them, and come back live at release.
  const divider = (await page.locator("[data-view-divider]").boundingBox())!;
  const slotA = (await page.locator(`[data-browser-slot="${a}"]`).boundingBox())!;
  await page.mouse.move(divider.x + divider.width / 2, divider.y + divider.height / 2);
  await page.mouse.down();
  await page.mouse.move(slotA.x + slotA.width * 0.6, divider.y + divider.height / 2, { steps: 4 });
  await expect(page.locator("html")).toHaveAttribute("data-view-drag", "col-resize");
  await expect(page.locator("[data-view-resize-guide]")).toBeVisible();
  await expect.poll(async () => (await views()).filter((view) => view.visible).length).toBe(0);
  await expect(page.locator("[data-browser-still]")).toHaveCount(2);
  await windowShot("browser-divider-drag-frozen");
  await page.mouse.up();
  await expect(page.locator("html")).not.toHaveAttribute("data-view-drag", /.*/);
  await expect.poll(async () => (await views()).filter((view) => view.visible).length).toBe(2);
  await expect(page.locator("[data-browser-still]")).toHaveCount(0);
  await expectOnSlot(page, `${origin}/a.html`, a);
  await expectOnSlot(page, `${origin}/b.html`, b);
  expect((await viewOf(`${origin}/a.html`)).pid).toBe(pageA.pid);

  // The palette cannot draw over a native view: a page it meets hides and
  // its still stands in its place until the palette closes.
  await page.keyboard.press("Meta+KeyK");
  const palette = page.locator("[data-palette-input]");
  await expect(palette).toBeVisible();
  await expect.poll(async () => (await views()).filter((view) => view.visible).length).toBeLessThan(2);
  await expect(page.locator("[data-browser-still]").first()).toBeVisible();
  await windowShot("browser-palette-frozen");
  await screenshot(page, "browser-palette-frozen-shell");
  await page.keyboard.press("Escape");
  await expect(palette).toHaveCount(0);
  await expect.poll(async () => (await views()).filter((view) => view.visible).length).toBe(2);
  await expect(page.locator("[data-browser-still]")).toHaveCount(0);

  // Explicitly bind the separate global command: these pages occupy two
  // single-tab areas, so focused-area cycling deliberately does nothing.
  await page.locator("[data-open-settings]").click();
  await page.locator('[data-settings-tab="shortcuts"]').click();
  await page.locator('[data-shortcut-record="recent_panel"]').click();
  await page.keyboard.press("Control+KeyG");
  await expect(page.locator('[data-shortcut-effective="recent_panel"]')).toHaveText("⌃G");
  await page.keyboard.press("Escape");

  // Global Recent Panels freezes native pages while its modifier is held.
  await page.keyboard.down("Control");
  await page.keyboard.press("KeyG");
  const cycle = page.locator("[data-cycle=panels]");
  await expect(cycle).toBeVisible();
  await expect.poll(async () => (await views()).filter((view) => view.visible).length).toBeLessThan(2);
  await expect(page.locator("[data-browser-still]").first()).toBeVisible();
  await windowShot("browser-cycle-frozen");
  await page.keyboard.press("Escape");
  await page.keyboard.up("Control");
  await expect(cycle).toHaveCount(0);
  await expect.poll(async () => (await views()).filter((view) => view.visible).length).toBe(2);
  await expect(page.locator("[data-browser-still]")).toHaveCount(0);

  // The toolbar: a typed address loads in that display; Back returns.
  const address = page.locator(`[data-browser-display="${a}"] [data-browser-address]`);
  await address.click();
  await expect(address).toHaveValue(`${origin}/a.html`);
  await address.fill(`${origin}/c.html`);
  await expect(address).toHaveValue(`${origin}/c.html`);
  await address.press("Enter");
  await expect(tab(page, "Page C")).toBeVisible();
  await viewOf(`${origin}/c.html`);
  await page.locator(`[data-browser-display="${a}"] [data-browser-command="back"]`).click();
  await expect(tab(page, "Page A")).toBeVisible();
  pageA = await viewOf(`${origin}/a.html`);

  // A page's new tab is another browser display of the Workspace, not a window.
  await inPage(`${origin}/a.html`, `void window.open(${JSON.stringify(`${origin}/c.html`)}, "_blank")`);
  await expect(tab(page, "Page C")).toBeVisible({ timeout: 20_000 });
  expect((await views()).filter((view) => view.url === `${origin}/c.html`)).toHaveLength(1);
  expect(await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().length)).toBe(1);

  // A page that cannot load says so in its area, with Reload.
  const failed = await openFromCli("http://127.0.0.1:1/", ["--wait"]);
  expect(failed).toMatchObject({ status: 2, ok: false, error: { code: "page_failed", applied: "applied", page: { state: "failed" } } });
  expect(await cliFromPane(["view", "show", (failed.error as { view_id: string }).view_id])).toMatchObject({ status: 0, ok: true, value: { view: { page: { state: "failed" } } } });
  await expect(page.locator('[data-area-empty="browser-failed"]')).toBeVisible({ timeout: 20_000 });
  await expect(page.locator("[data-browser-retry]")).toBeVisible();
  await windowShot("browser-load-failed");

  // The file tree opens an HTML file of the checkout as a page.
  await showExplorer(page);
  await page.locator(`[data-explorer-row="${path.join(checkout, "리포트 1.html")}"]`).click({ button: "right" });
  await page.locator('[data-explorer-menu] [data-menu-item="open-browser"]').click();
  await expect(tab(page, "Local report")).toBeVisible({ timeout: 20_000 });
  expect((await views()).some((view) => view.url.startsWith("file://") && view.title === "Local report")).toBe(true);
  // A file outside every checkout is judged by this window's grant, not by
  // the core: one that is not a page is refused and shows nothing
  // (outside-files.spec.ts opens one that is).
  const outside = path.join(run.root, "outside.txt");
  fs.writeFileSync(outside, "not a page");
  expect(await openFromCli(outside)).toMatchObject({ ok: false, error: { code: "not_html" } });

  // Closing B's display ends its renderer process. Without the tree both
  // areas show again, B's tab among them (behind Page C, which opened beside A).
  await widenFiles(page);
  await expect(tab(page, "Page B")).toBeVisible();
  await tab(page, "Page B").click({ button: "right" });
  await page.locator('[role="menu"] [data-menu-item="close_view"]').click();
  await expect(tab(page, "Page B")).toHaveCount(0);
  await expect
    .poll(() => {
      try {
        process.kill(pageB.pid, 0);
        return "alive";
      } catch {
        return "gone";
      }
    })
    .toBe("gone");
  expect((await views()).some((view) => view.url === `${origin}/b.html`)).toBe(false);

  // A relaunch brings the pages back at the addresses they last showed.
  await app.close();
  app = await relaunch(run.env);
  const again = await shellPage(app);
  await enterWorkspace(again, "fixture");
  await showDocuments(again);
  await expect(tab(again, "Page A")).toBeVisible({ timeout: 20_000 });
  await tab(again, "Page A").click();
  await expect.poll(async () => (await views()).find((view) => view.url === `${origin}/a.html`)?.visible).toBe(true);
  await windowShot("browser-relaunched");
});

// The plain browser has its own launcher and startup contract. Keep this
// independent of the native-view lifecycle so Windows checks it too.
test("browser: a plain browser preserves startup features and shows the native-host notice", { tag: "@platform" }, async () => {
  ({ app } = await launchShell(run.env));
  await fitWindow(app, WINDOW);
  const page = await shellPage(app);
  await withProbe(page);
  await enterWorkspaceWithLane(page, "fixture");
  expect(await openFromCli(`${origin}/a.html`, ["--wait"])).toMatchObject({ status: 0, ok: true });
  const display = await displayIdOf(page, "Page A");
  const status = JSON.parse(run.hide(["status", "--json"]).stdout) as { url: string };
  // CDP exposes the actual command line only with this switch.
  const browser = await chromium.launch({ args: testBrowserArgs(["--enable-automation"]) });
  try {
    const session = await browser.newBrowserCDPSession();
    try {
      const { arguments: args } = await session.send("Browser.getBrowserCommandLine");
      const effective = args.filter((arg) => arg.startsWith("--disable-features=")).at(-1);
      expect(effective).toBeDefined();
      const features = effective!.slice("--disable-features=".length).split(",");
      expect(features).toEqual(expect.arrayContaining(["PaintHolding", "Translate"]));
      if (process.platform === "win32") expect(features).toContain("TcpPortRandomizationWin");
    } finally {
      await session.detach();
    }
    const plain = await browser.newPage();
    await plain.goto(status.url);
    await enterWorkspace(plain, "fixture");
    await showDocuments(plain);
    await tab(plain, "Page A").click();
    await expect(plain.locator(`[data-browser-display="${display}"] [data-area-empty="browser-host"]`)).toContainText("Pages open in the Hide desktop app.");
    await expect(plain.locator(`[data-browser-open-external="${display}"]`)).toBeVisible();
    await screenshot(plain, "browser-plain-tab");
  } finally {
    await browser.close();
  }
});

test("browser: a shell layer never has a page drawn over it, and a page tab's hint opens clear of the page", async () => {
  ({ app } = await launchShell(run.env));
  await fitWindow(app, WINDOW);
  const page = await shellPage(app);
  await enterWorkspaceWithLane(page, "fixture");
  const url = `${origin}/long.html`;
  const title = "Quarterly report draft";
  expect(await openFromCli(url, ["--wait"])).toMatchObject({ status: 0, ok: true });
  const a = await displayIdOf(page, title);
  const shown = async () => (await viewOf(url)).visible;
  await expect.poll(shown).toBe(true);
  await expectOnSlot(page, url, a);
  const still = page.locator(`[data-browser-still="${a}"]`);
  /** The still's colour at its centre, where the fixture page shows only its background. */
  const stillCentre = () =>
    still.evaluate(async (image: HTMLImageElement) => {
      await image.decode();
      const canvas = document.createElement("canvas");
      canvas.width = image.naturalWidth;
      canvas.height = image.naturalHeight;
      const context = canvas.getContext("2d")!;
      context.drawImage(image, 0, 0);
      const [r, g, b] = context.getImageData(Math.floor(canvas.width / 2), Math.floor(canvas.height / 2), 1, 1).data;
      return `rgb(${r}, ${g}, ${b})`;
    });

  // A page tab sits at the window's top edge, so its hint has no room above
  // and opens beside the page rather than over it; the page stays live.
  const slot = await slotBounds(page, a);
  await tab(page, title).hover();
  const hint = page.locator('[data-slot="tooltip-content"]');
  await expect(hint).toBeVisible();
  await expect(hint).toContainText(url);
  const box = (await hint.boundingBox())!;
  const meets = box.x < slot.x + slot.width && slot.x < box.x + box.width && box.y < slot.y + slot.height && slot.y < box.y + box.height;
  expect.soft(meets, `hint ${JSON.stringify(box)} meets page ${JSON.stringify(slot)}`).toBe(false);
  expect.soft(await shown(), "a hint does not freeze the page").toBe(true);
  await windowShot("browser-tab-hint-clear");
  await page.mouse.move(slot.x + slot.width / 2, slot.y + slot.height / 2);
  await expect(hint).toHaveCount(0);

  // The page repaints, and the host's capture is slowed: the palette's first
  // frames find the page already hidden, a still stands in at once, and the
  // still turns to what the page shows now when the capture arrives. The
  // idle still is waited for first, so none is in flight when the page turns.
  await app.evaluate(({ BrowserWindow }, target) => {
    const child = BrowserWindow.getAllWindows()[0]!.contentView.children.find((view) => (view as { webContents?: Electron.WebContents }).webContents?.getURL() === target) as unknown as { webContents: Electron.WebContents };
    const contents = child.webContents;
    const original = contents.capturePage.bind(contents);
    const probe = { started: 0, done: 0, delay: 0 };
    (globalThis as { __captureProbe?: typeof probe }).__captureProbe = probe;
    contents.capturePage = ((...args: Parameters<Electron.WebContents["capturePage"]>) => {
      probe.started += 1;
      const delay = probe.delay;
      return original(...args).then((image) => new Promise((resolve) => setTimeout(() => { probe.done += 1; resolve(image); }, delay)));
    }) as Electron.WebContents["capturePage"];
  }, url);
  const probe = () => app!.evaluate(() => (globalThis as unknown as { __captureProbe: { started: number; done: number } }).__captureProbe);
  // A slot of another size wants a new idle still.
  await fitWindow(app, { width: WINDOW.width, height: WINDOW.height - 40 });
  await expectOnSlot(page, url, a);
  await expect.poll(async () => { const { started, done } = await probe(); return started > 0 && started === done; }, { message: "a new idle still is taken once the resized page is quiet" }).toBe(true);
  await inPage(url, "document.body.style.background = 'rgb(255, 0, 0)'");
  await app.evaluate(() => { (globalThis as unknown as { __captureProbe: { delay: number } }).__captureProbe.delay = 1_500; });
  await page.keyboard.press("Meta+KeyK");
  const palette = page.locator("[data-palette-input]");
  await expect(palette).toBeVisible();
  await expect.soft.poll(shown, { message: "the page hides with the palette's first frames, before any capture returns", timeout: 700 }).toBe(false);
  await expect.soft(still, "the cached still stands in at once").toBeVisible({ timeout: 700 });
  await expect.soft.poll(stillCentre, { message: "the still shows the page as it is now", timeout: 10_000 }).toBe("rgb(255, 0, 0)");
  await windowShot("browser-palette-fresh-still");
  await page.keyboard.press("Escape");
  await expect(palette).toHaveCount(0);
  await expect.poll(shown).toBe(true);
  await expect(page.locator("[data-browser-still]")).toHaveCount(0);
  await app.evaluate(() => { (globalThis as unknown as { __captureProbe: { delay: number } }).__captureProbe.delay = 0; });

  // In a narrow window the lane still carries the page: the columns stack,
  // a tool called comes in front and hides it, and the documents button
  // puts it back on its slot (PRD right-lane B19, B21; lane-two-columns B19).
  await fitWindow(app, { width: 720, height: WINDOW.height });
  await showDocuments(page);
  await expectOnSlot(page, url, a);
  await page.locator('[data-lane-tool="project"]').click();
  await expect(page.locator('[data-lane="project"]')).toBeVisible();
  await expect(page.locator("[data-workspace-screen]")).toHaveAttribute("data-lane-stacked", "true");
  await expect.poll(shown, { message: "the tool in front of the stacked lane hides the page" }).toBe(false);
  await windowShot("browser-narrow-tools");
  await page.locator('[data-lane-tool="documents"]').click();
  await expect.poll(shown).toBe(true);
  await expectOnSlot(page, url, a);
});

test("browser: a hidden page that loads for its agent does not take the operator's keyboard target", async () => {
  ({ app } = await launchShell(run.env));
  const page = await shellPage(app);
  await enterWorkspace(page, "fixture");
  const focusedLocator = page.locator('[data-pane-view][data-focused="true"]');
  await expect(focusedLocator).toHaveAttribute("data-pane-view", /./);
  const focused = await focusedLocator.getAttribute("data-pane-view");
  // A pane in a tab the operator is not looking at opens the page, so it
  // stays hidden, behind on the desk in front; it still loads (PRD
  // lane-desk-pair-view B32), and its document's commit takes no keyboard.
  const created = await backgroundTab("Background");
  const agent = created.pane;
  // Until the core has projected the new tab, its pane is not a caller Hide
  // knows: the command would run with its checkout's authority, not as the
  // agent in that tab, and its page would not be that tab's (issue 1125).
  await expect(page.locator(`[data-agent-tab-bar] [data-tab="${created.tab}"]`)).toHaveCount(1);
  const hidden = await cliFromPane(["browser", "open", `${origin}/b.html`, "--wait"], agent);
  expect(hidden).toMatchObject({ status: 0, ok: true, value: { page: { state: "loaded" } } });
  expect(await cliFromPane(["view", "show", (hidden.value as { view_id: string }).view_id], agent)).toMatchObject({ status: 0, ok: true, value: { view: { page: { state: "loaded" } } } });
  expect((await viewOf(`${origin}/b.html`)).visible).toBe(false);
  await expect(page.locator('[data-pane-view][data-focused="true"]')).toHaveAttribute("data-pane-view", focused!);
});

test("browser: a login in one Workspace is available in another", async () => {
  const other = path.join(fixture.root, "second-checkout");
  fs.mkdirSync(other, { recursive: true });
  // The second project is made without being shown, so the fixture's stays in front; no page shows its shell yet.
  const otherPane = await withControl(stack.daemon, async (control) => {
    const made = await openProject(control, other, "second-checkout");
    await focusTab(control, fixture, fixture.tab);
    viewPane(control, made.pane);
    await waitForPaneInput(control, made.pane);
    return made.pane;
  });

  ({ app } = await launchShell(run.env));
  const page = await shellPage(app);
  await enterWorkspaceWithLane(page, "fixture");
  expect(await openFromCli(`${origin}/a.html`, ["--wait"])).toMatchObject({ status: 0, ok: true });
  await viewOf(`${origin}/a.html`);
  await inPage(`${origin}/a.html`, "document.cookie = 'shared=ready; path=/'");
  const firstScreen = await page.locator("[data-workspace-screen]").getAttribute("data-workspace-screen");

  // The operator goes to the second Workspace, whose agent then opens the
  // page in front; an agent the operator is not with would only add it behind.
  await (await showProjectRow(page, page.locator("[data-project]", { hasText: "second-checkout" }).locator("[data-checkout]").first())).click({ position: { x: 12, y: 8 } });
  await expect.poll(() => page.locator("[data-workspace-screen]").getAttribute("data-workspace-screen")).not.toBe(firstScreen);
  await showExplorer(page);
  const opened = await cliFromPane(["browser", "open", `${origin}/b.html`, "--wait"], otherPane);
  expect(opened).toMatchObject({ status: 0, ok: true, value: { page: { state: "loaded" } } });
  expect(await inPage(`${origin}/b.html`, "document.cookie")).toContain("shared=ready");
});

test("browser: a sign-in popup keeps its opener, belongs to its page, and a link to another app asks first", async () => {
  ({ app } = await launchShell(run.env));
  const page = await shellPage(app);
  await fitWindow(app, WINDOW);
  await enterWorkspaceWithLane(page, "fixture");
  const signin = `${origin}/signin.html`;
  const opened = await openFromCli(signin, ["--wait"]);
  expect(opened).toMatchObject({ status: 0, ok: true });
  await viewOf(signin);
  const windows = () => app!.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().length);
  const events = (name: string, reason?: string) => hostLog(run.env).filter((line) => line.event === name && (reason === undefined || line.reason === reason));

  // A sized popup is a window that keeps its opener: the sign-in posts its
  // result back and closes itself, and no browser display is added for it.
  await inPage(signin, `window.addEventListener("message", (event) => { document.title = "got " + event.data; }); void window.open(${JSON.stringify(`${origin}/popup.html`)}, "signin", "width=420,height=520")`);
  await expect.poll(() => inPage<string>(signin, "document.title"), { timeout: 20_000 }).toBe("got signed-in");
  await expect.poll(windows).toBe(1);
  expect(events("browser.popup_opened")).toHaveLength(1);

  // Only a size reaches the window, held to the work area: no window feature
  // makes it frameless, always on top, unclosable or off screen. At most four
  // stay open, and the page closing takes its popups with it.
  await inPage(signin, `void window.open(${JSON.stringify(`${origin}/stay.html`)}, "stay0", "left=-4000,top=-4000,width=9000,height=9000,frame=false,alwaysOnTop=yes,closable=no,modal=yes")`);
  await expect.poll(windows).toBe(2);
  const hostile = await app.evaluate(({ BrowserWindow, screen }) => {
    const popup = BrowserWindow.getAllWindows().find((window) => window.getParentWindow() !== null)!;
    const area = screen.getDisplayMatching(popup.getBounds()).workArea;
    const bounds = popup.getBounds();
    const inside = bounds.x >= area.x && bounds.y >= area.y && bounds.x + bounds.width <= area.x + area.width && bounds.y + bounds.height <= area.y + area.height;
    return { inside, framed: popup.getContentBounds().height < bounds.height, onTop: popup.isAlwaysOnTop(), closable: popup.isClosable(), modal: popup.isModal() };
  });
  expect(hostile).toEqual({ inside: true, framed: true, onTop: false, closable: true, modal: false });
  for (let i = 1; i < 5; i++) await inPage(signin, `void window.open(${JSON.stringify(`${origin}/stay.html`)}, "stay${i}", "width=300,height=300")`);
  await expect.poll(windows).toBe(5);
  await expect.poll(() => events("browser.popup_refused", "cap").length).toBe(1);
  // Many round trips after the first popup posted back, no popup became a display.
  await expect(tab(page, "Popup")).toHaveCount(0);
  await expect(tab(page, "Stay")).toHaveCount(0);
  expect(await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().filter((window) => window.getParentWindow() !== null).length)).toBe(4);
  expect(await cliFromPane(["view", "close", (opened.value as { view_id: string }).view_id])).toMatchObject({ status: 0, ok: true });
  await expect.poll(windows).toBe(1);

  // A link to another app asks first, naming the origin and the link, and
  // opens only on Open; macOS is stood in for so no app starts and no sheet
  // waits for a click.
  await app.evaluate(({ app: electronApp, dialog, shell }) => {
    const probe = { asked: [] as string[], opened: [] as string[], answer: 0 };
    (globalThis as { appLinkProbe?: typeof probe }).appLinkProbe = probe;
    electronApp.getApplicationNameForProtocol = (url: string) => (url.startsWith("hide-e2e-app:") ? "Fixture App" : "");
    dialog.showMessageBox = (async (_window: unknown, options: Electron.MessageBoxOptions) => {
      probe.asked.push(`${options.message} | ${options.detail} | default ${options.defaultId}`);
      return { response: probe.answer, checkboxChecked: false };
    }) as typeof dialog.showMessageBox;
    shell.openExternal = async (url: string) => { probe.opened.push(url); };
  });
  const probe = () => app!.evaluate(() => (globalThis as unknown as { appLinkProbe: { asked: string[]; opened: string[] } }).appLinkProbe);
  expect(await openFromCli(signin, ["--wait"])).toMatchObject({ status: 0, ok: true });
  await viewOf(signin);
  await inPage(signin, `location.href = "hide-e2e-app://open?room=1"`);
  await expect.poll(async () => (await probe()).opened).toEqual(["hide-e2e-app://open?room=1"]);
  expect((await probe()).asked).toEqual([`Open Fixture App? | ${origin} wants to open this link in Fixture App.\n\nhide-e2e-app://open?room=1 | default 1`]);

  // Cancel leaves the page where it was, and the page asks nothing more
  // until it navigates; a redirect and a frame ask the same way.
  await app.evaluate(() => { (globalThis as unknown as { appLinkProbe: { answer: number } }).appLinkProbe.answer = 1; });
  await inPage(signin, `location.href = ${JSON.stringify(`${origin}${APP_REDIRECT}`)}`);
  await expect.poll(async () => (await probe()).asked.length).toBe(2);
  await inPage(signin, `document.body.insertAdjacentHTML("beforeend", '<iframe src="hide-e2e-app://frame"></iframe>')`);
  await expect.poll(() => events("browser.app_link_refused", "declined").length).toBe(1);
  expect(await inPage<string>(signin, "location.href")).toBe(signin);
  await inPage(signin, `location.reload()`);
  await expect.poll(() => inPage<string>(signin, "document.readyState")).toBe("complete");
  await inPage(signin, `document.body.insertAdjacentHTML("beforeend", '<iframe src="hide-e2e-app://frame"></iframe>')`);
  await expect.poll(async () => (await probe()).asked.length).toBe(3);
  expect((await probe()).opened).toEqual(["hide-e2e-app://open?room=1"]);

  // A scheme no app claims never asks.
  await inPage(signin, `location.href = "hide-e2e-none://x"`);
  await expect.poll(() => events("browser.app_link_refused", "no_app").length).toBe(1);

  // A shift-click on a link is Chromium's new-window too, but with no window
  // features it is a tab: another browser display, not a popup, and it opens
  // beside the page that asked, which stays in view.
  await inPage(signin, `document.body.insertAdjacentHTML("afterbegin", '<a href="${origin}/c.html" style="position:fixed;left:0;top:0;width:160px;height:60px;display:block">Page C</a>')`);
  // The page was just loaded again, and Chromium drops the pointer's input on a page that has presented no frame yet.
  await inPage(signin, "new Promise((presented) => requestAnimationFrame(() => requestAnimationFrame(() => presented(true))))");
  await app.evaluate(({ BrowserWindow }, target) => {
    const main = BrowserWindow.getAllWindows().find((window) => window.getParentWindow() === null)!;
    const child = main.contentView.children.find((view) => (view as { webContents?: Electron.WebContents }).webContents?.getURL() === target) as unknown as { webContents: Electron.WebContents };
    for (const type of ["mouseDown", "mouseUp"] as const) child.webContents.sendInputEvent({ type, x: 20, y: 20, button: "left", clickCount: 1, modifiers: ["shift"] });
  }, signin);
  await expect(tab(page, "Page C")).toBeVisible({ timeout: 20_000 });
  // Two View areas side by side need the lane's width, as the first test
  // gives it.
  await widenFiles(page);
  await expect(page.locator("[data-view-area-id]")).toHaveCount(2);
  await expect.poll(async () => (await views()).filter((view) => view.visible).map((view) => view.url).sort()).toEqual([`${origin}/c.html`, signin].sort());
  expect(await windows()).toBe(1);

  // Behind another page in its own area, the sign-in page is hidden: a
  // hidden page opens no popup and asks nothing.
  await tab(page, "Sign in").click();
  expect(await openFromCli(`${origin}/b.html`, ["--wait"])).toMatchObject({ status: 0, ok: true });
  await expect.poll(async () => (await viewOf(signin)).visible).toBe(false);
  await inPage(signin, `void window.open(${JSON.stringify(`${origin}/stay.html`)}, "hidden", "width=300,height=300"); location.href = "hide-e2e-app://hidden"`);
  await expect.poll(() => events("browser.popup_refused", "hidden").length).toBe(1);
  await expect.poll(() => events("browser.app_link_refused", "hidden").length).toBe(1);
  expect(await windows()).toBe(1);
  expect((await probe()).asked).toHaveLength(3);
});

/** Opens the sign-in page in a browser display and returns the user agent the shell says and the one a web page should say: the same words less `Electron/<version>`. */
async function openSigninWithAgents(): Promise<{ signin: string; own: string; said: string }> {
  ({ app } = await launchShell(run.env));
  const page = await shellPage(app);
  await fitWindow(app, WINDOW);
  await enterWorkspaceWithLane(page, "fixture");
  const own = await page.evaluate(() => navigator.userAgent);
  const said = own.replace(/ Electron\/\S+(?= )/, "");
  const signin = `${origin}/signin.html`;
  expect(await openFromCli(signin, ["--wait"])).toMatchObject({ status: 0, ok: true });
  await viewOf(signin);
  // The contents' empty first document reads the process's user agent; the page is the document the address commits.
  await expect.poll(() => inPage<string>(signin, "location.href")).toBe(signin);
  return { signin, own, said };
}

test("browser: a page says Hide's user agent without the Electron token, and the shell says it whole", { tag: "@platform" }, async () => {
  const { signin, own, said } = await openSigninWithAgents();
  expect(own).toMatch(/ Electron\/\S+ /);
  expect(said).toMatch(/ Chrome\/[\d.]+ Safari\/537\.36$/);
  expect({ script: await inPage<string>(signin, "navigator.userAgent"), request: received.get("/signin.html")?.["user-agent"] }).toEqual({ script: said, request: said });
});

// No `@platform`: on Windows a popup's window comes to the front, which only a `@needs-focus` test may do.
test("browser: a sign-in popup says the same user agent as the page that opened it", async () => {
  const { signin, said } = await openSigninWithAgents();
  // A sign-in popup is a window of its own, with contents Chromium made for it.
  await inPage(signin, `window.addEventListener("message", (event) => { window.identity = event.data; }); void window.open(${JSON.stringify(`${origin}/identity.html`)}, "signin", "width=420,height=520")`);
  await expect.poll(() => inPage<string | undefined>(signin, "window.identity"), { timeout: 20_000 }).toBeDefined(); // wait-ok: the popup opens, loads and posts its user agent to its opener
  expect({ script: await inPage<string>(signin, "window.identity"), request: received.get("/identity.html")?.["user-agent"] }).toEqual({ script: said, request: said });
});

test("browser: Open in default browser hands a web page's address to the system once, and a file page offers none", async () => {
  // An HTML file outside every checkout, built as outside-files.spec.ts builds its own, opens as a page of the window's grant.
  const local = path.join(fs.realpathSync.native(run.root), "local.html");
  fs.writeFileSync(local, '<!doctype html><meta charset="utf-8"><title>Local page</title><h1>Local</h1>');
  ({ app } = await launchShell(run.env));
  await fitWindow(app, WINDOW);
  const page = await shellPage(app);
  await enterWorkspaceWithLane(page, "fixture");
  // The system's opener is stood in for, so no browser starts.
  await app.evaluate(({ shell }) => {
    const opened: string[] = [];
    (globalThis as { defaultBrowser?: string[] }).defaultBrowser = opened;
    shell.openExternal = async (url: string) => { opened.push(url); };
  });
  const handed = () => app!.evaluate(() => (globalThis as { defaultBrowser?: string[] }).defaultBrowser ?? []);

  const address = `${origin}/signin.html`;
  expect(await openFromCli(address, ["--wait"])).toMatchObject({ status: 0, ok: true });
  await viewOf(address);
  const button = page.locator("[data-browser-open-default]");
  await expect(button).toBeVisible();
  await expect(button).toHaveAttribute("aria-label", "Open in default browser");
  await button.click();
  await expect.poll(handed).toEqual([address]);
  await windowShot("browser-open-default");
  // The page stays where it was, and the log names the scheme and host, never the address.
  expect((await viewOf(address)).visible).toBe(true);
  const lines = hostLog(run.env).filter((line) => line.event === "link.external");
  expect(lines).toEqual([expect.objectContaining({ protocol: "http:" })]);
  expect(JSON.stringify(lines)).not.toContain("signin.html");

  // A local file's page has no default-browser form, so it offers none.
  const file = await openFromCli(local);
  expect(file, JSON.stringify(file)).toMatchObject({ status: 0, ok: true });
  await expect(page.locator('[data-view-tab-bar] [role="tab"][data-tab-kind="external"][aria-label*="local.html"]')).toHaveAttribute("data-external", "held");
  const toolbar = page.locator("[data-browser-toolbar]").filter({ has: page.locator('[data-browser-address="external"]') });
  await expect(toolbar).toBeVisible();
  await expect(toolbar.locator("[data-browser-open-default]")).toHaveCount(0);
  expect(await handed()).toEqual([address]);
});

// @platform: `hide browser open` sends a checkout's file as the system spells
// it, `file:///C:/...` on Windows, and the daemon and the core both have to
// read that as the calling pane's checkout (with-hide/hide#2920).
test("browser: hide browser open shows an HTML file of the calling pane's own checkout, and its image link opens beside it", { tag: "@platform" }, async () => {
  const report = path.join(fs.realpathSync.native(fixture.root), "fixture", "docs", "보고서 1.html");
  fs.mkdirSync(path.dirname(report), { recursive: true });
  // The way a generated report shows a picture: the image wrapped in a link to itself.
  fs.writeFileSync(report, '<!doctype html><meta charset="utf-8"><title>Checkout report</title><h1>보고서</h1><a id="shot" href="그림%201.png"><img src="그림%201.png"></a><a id="next" href="next.html">Next</a>');
  fs.writeFileSync(path.join(path.dirname(report), "그림 1.png"), Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==", "base64"));
  fs.writeFileSync(path.join(path.dirname(report), "next.html"), '<!doctype html><meta charset="utf-8"><title>Next page</title><h1>Next</h1>');
  ({ app } = await launchShell(run.env));
  await fitWindow(app, WINDOW);
  const page = await shellPage(app);
  await enterWorkspaceWithLane(page, "fixture");

  const opened = await openFromCli(report, ["--wait"]);
  expect(opened, JSON.stringify(opened)).toMatchObject({ status: 0, ok: true, value: { page: { state: "loaded" } } });
  const shown = (await views()).find((view) => view.url.startsWith("file://") && view.title === "Checkout report");
  expect(shown).toBeDefined();
  await expect(tab(page, "Checkout report")).toBeVisible();

  // The image link opens the picture in the file view beside the page: the
  // page's View keeps the report, in its own area (a narrow window pages
  // between the two, so the core's list says where each one stands).
  type Row = { view_id: string; area_id: string; kind: string; target: string };
  const listed = async () => ((await cliFromPane(["view", "list"])) as { value?: { views?: Row[] } }).value?.views ?? [];
  await inPage(shown!.url, 'document.getElementById("shot").click()');
  await expect(page.locator('[data-view-tab-bar] [role="tab"][data-tab-kind="file"][aria-label*="그림 1.png"]')).toHaveCount(1);
  let rows = await listed();
  const image = rows.find((row) => row.kind === "file" && row.target.endsWith("docs/그림 1.png"));
  const pages = rows.filter((row) => row.kind === "browser");
  expect(pages, JSON.stringify(rows)).toHaveLength(1);
  expect(decodeURIComponent(pages[0]!.target)).toMatch(/docs\/보고서 1\.html$/u);
  expect(image?.area_id, JSON.stringify(rows)).not.toBe(pages[0]!.area_id);
  expect((await views()).filter((view) => view.url === shown!.url && view.title === "Checkout report")).toHaveLength(1);

  // A link to another page still moves the page in place.
  await inPage(shown!.url, 'document.getElementById("next").click()');
  await expect.poll(async () => (await views()).some((view) => view.title === "Next page")).toBe(true);
  await expect.poll(async () => (rows = await listed()).filter((row) => row.kind === "browser").map((row) => row.target.endsWith("docs/next.html"))).toEqual([true]);
});

test("new-tab: empty page creates no native renderer and address loads in the same display", async () => {
  ({ app } = await launchShell(run.env));
  expect(await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().length)).toBe(1);
  await fitWindow(app, WINDOW);
  const page = await shellPage(app);
  await enterWorkspaceWithLane(page, "fixture");
  expect(await openFromCli(`${origin}/a.html`, ["--wait"])).toMatchObject({ ok: true });
  await viewOf(`${origin}/a.html`);
  const count = (await views()).length;
  await page.locator('[data-view-new-tab]').click();
  await expect(page.locator('[data-new-tab-page]')).toBeVisible();
  const address = page.getByRole("textbox", { name: "Page address" });
  await expect(address).toBeFocused();
  await expect(address).toHaveValue("");
  expect((await views()).length).toBe(count);
  const id = await page.locator('[data-browser-display]').getAttribute("data-browser-display");
  await expect.poll(async () => (await views()).filter((view) => view.visible).length).toBe(0);
  await screenshot(page, "new-tab-native-empty-shell");
  // Let macOS present the shell frame before capturing this background window.
  await compositorPresents(page);
  await windowShot("new-tab-native-empty");
  await address.fill(`${origin}/b.html`);
  await address.press("Enter");
  await expect(tab(page, "Page B")).toHaveAttribute("data-display", id!);
  await viewOf(`${origin}/b.html`);
  await expectOnSlot(page, `${origin}/b.html`, id!);
  await windowShot("new-tab-native-navigated");
});

type Zoomed = { factor: number; focused: boolean; pid: number };

/** The zoom factor of the page showing `url`, whether it holds the keyboard, and its renderer. */
function zoomOf(url: string): Promise<Zoomed> {
  return app!.evaluate(({ BrowserWindow }, url) => {
    const child = BrowserWindow.getAllWindows()[0]!.contentView.children.find((view) => (view as { webContents?: Electron.WebContents }).webContents?.getURL() === url) as unknown as { webContents: Electron.WebContents };
    return { factor: Math.round(child.webContents.getZoomFactor() * 100) / 100, focused: child.webContents.isFocused(), pid: child.webContents.getOSProcessId() };
  }, url);
}

/** An app-menu click, which reaches the host the way an accelerator does. */
function menuClick(id: string): Promise<void> {
  return app!.evaluate(({ Menu }, id) => Menu.getApplicationMenu()!.getMenuItemById(id)!.click(), id);
}

/** macOS virtual key codes, and each modifier's flag bit, for the keys these cases press. */
const MODIFIER_KEYS: Record<string, [code: number, flag: number]> = { control: [59, 0x40000], option: [58, 0x80000], shift: [56, 0x20000] };
const KEY_CODES: Record<string, number> = { tab: 48, escape: 53, "1": 18, "2": 19, "3": 20 };

/** Posts key events at the HID tap; with a pid, each one is refused unless that process is frontmost. */
function postEvents(pid: number | null, events: [code: number, down: boolean, modifier: boolean, flags: number][]): ReturnType<typeof spawnSync> {
  const script = `ObjC.import("CoreGraphics"); ObjC.import("AppKit");
for (const [code, down, modifier, flags] of ${JSON.stringify(events)}) {
  if (${pid !== null} && $.NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier !== ${pid ?? 0}) throw new Error("candidate lost foreground");
  const event = $.CGEventCreateKeyboardEvent(null, code, down);
  if (modifier) $.CGEventSetType(event, 12);
  $.CGEventSetFlags(event, flags);
  $.CGEventPost(0, event);
  delay(0.025);
}`;
  return spawnSync("/usr/bin/osascript", ["-l", "JavaScript", "-e", script], { encoding: "utf8", timeout: 10_000 });
}

/**
 * Real macOS input to the candidate `pid`, which must be the foreground
 * process. A modifier is its own flags-changed event carrying its key code,
 * as a physical key sends it; System Events' `key down control` sends none,
 * so a page never sees Control go down or come up and a release proves nothing.
 */
function nativeKeys(pid: number, keys: string[]): void {
  expect(Number.isInteger(pid) && pid > 0, `candidate pid ${pid}`).toBe(true);
  const held = new Set(nativeModifiers);
  const flagsOf = () => [...held].reduce((sum, name) => sum | MODIFIER_KEYS[name]![1], 0);
  const events: [code: number, down: boolean, modifier: boolean, flags: number][] = [];
  for (const key of keys) {
    const [name, direction] = key.split(" ");
    const modifier = MODIFIER_KEYS[name!];
    if (modifier) {
      if (direction === "down") held.add(name!);
      else held.delete(name!);
      events.push([modifier[0], direction === "down", true, flagsOf()]);
      continue;
    }
    const code = KEY_CODES[key];
    if (code === undefined) throw new Error(`no key code for ${key}`);
    events.push([code, true, false, flagsOf()], [code, false, false, flagsOf()]);
  }
  // A modifier counts as down once its event may have been posted, so the
  // test's cleanup releases it even when the script stopped partway.
  for (const key of keys) if (key.endsWith(" down")) nativeModifiers.add(key.split(" ")[0]!);
  const result = postEvents(pid, events);
  if (result.status === 0) nativeModifiers = held;
  expect(result.status, String(result.stderr)).toBe(0);
}

/** Lets go of every modifier a case left down, wherever the keyboard now is: an up event and nothing else. */
function releaseNativeModifiers(): ReturnType<typeof spawnSync> {
  const events = [...nativeModifiers].map((name) => [MODIFIER_KEYS[name]![0], false, true, 0] as [number, boolean, boolean, number]);
  nativeModifiers = new Set();
  return postEvents(null, events);
}

test("area cycle native: page input previews one exact area, releases once and cancels", { tag: NEEDS_FOCUS }, async () => {
  ({ app } = await launchShell(run.env));
  const page = await shellPage(app);
  const sent = countSent(page);
  await page.reload();
  // Within the work area: the blur and focus below order the window out and
  // in, and macOS would clamp a larger one then, dropping both View areas.
  await fitWindow(app, WINDOW);
  await enterWorkspaceWithLane(page, "fixture");
  const outside = `${origin}/a.html`;
  const previous = `${origin}/b.html`;
  const current = `${origin}/korean.html`;
  for (const url of [outside, previous]) expect(await openFromCli(url, ["--wait"])).toMatchObject({ ok: true });
  // Two View areas side by side need the lane's width.
  await widenFiles(page);
  await tab(page, "Page B").click({ button: "right" });
  await page.locator('[data-menu-group=split]').hover();
  await page.locator('[role=menu] [data-menu-item=split_right]').click();
  await expect(page.locator("[data-view-area-id]")).toHaveCount(2);
  expect(await openFromCli(current, ["--wait"])).toMatchObject({ ok: true });
  const originalId = await displayIdOf(page, "한글 브라우저");
  const previousId = await displayIdOf(page, "Page B");
  const outsideId = await displayIdOf(page, "Page A");
  const pid = app.process().pid!;
  const focus = async (url: string, displayId: string) => {
    const holds = () => app!.evaluate(({ BrowserWindow }, url) => {
      const window = BrowserWindow.getAllWindows()[0]!;
      const child = window.contentView.children.find(view => (view as { webContents?: Electron.WebContents }).webContents?.getURL() === url) as unknown as { webContents: Electron.WebContents };
      return window.isFocused() && child.webContents.isFocused();
    }, url);
    // Native focus is not yet a hold the shell admits. The host starts one
    // only from a page it shows, and the shell only when its keyboard owner
    // is that page's area and the core's snapshot selects the page there
    // (`web/src/keyboard.ts`). A tab click or a closed sheet just before
    // reaches both through a round trip, and a page focused before the host
    // shows it does not hold the keyboard once shown, so the page is focused
    // only once it is shown and selected; its focus then makes its area the owner.
    const admitted = async () => (await viewOf(url)).visible && (await page.evaluate((id) =>
      document.querySelector("[data-keyboard-area=true] [data-view-tab-bar] [aria-selected=true]")?.getAttribute("data-display") === id, displayId));
    await shownAndSelected(page, url, displayId);
    await focusPage(app!, { url });
    await expect.poll(async () => (await holds()) && (await admitted()), { message: "the page keeps the keyboard and the shell admits it" }).toBe(true);
  };
  const capture = async (name: string) => {
    const dir = process.env.HIDE_E2E_SCREENSHOT_DIR;
    if (!dir) return;
    const source = await app!.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.getMediaSourceId());
    const result = spawnSync("/usr/sbin/screencapture", ["-x", "-o", "-l", source.split(":")[1]!, path.join(dir, `${name}.png`)], { encoding: "utf8" });
    expect(result.status, "exact native window capture failed: " + result.stderr).toBe(0);
    fs.writeFileSync(path.join(dir, "area-native-identity.json"), JSON.stringify({ pid, window: source, daemonPid: run.daemonPid(), state: run.env.HIDE_STATE_DIR, userData: run.env.HIDE_DESKTOP_USER_DATA_DIR, pages: await views() }, null, 2));
  };
  await focus(current, originalId);
  await expect(page.locator('[data-keyboard-area=true]')).toHaveCount(1);
  const selections = () => page.locator('[data-view-tab-bar] [aria-selected=true]').evaluateAll(tabs => tabs.map(tab => tab.getAttribute("data-display")));
  const before = await selections();
  const commits = sent.get("view_layout") ?? 0;
  nativeKeys(pid, ["control down", "tab"]);
  await expect(page.locator('[data-cycle=area] [aria-selected=true]')).toHaveAttribute("data-cycle-row", previousId);
  await expect(page.locator(`[data-cycle-row="${outsideId}"]`)).toHaveCount(0);
  expect(await selections()).toEqual(before);
  expect(sent.get("view_layout") ?? 0).toBe(commits);
  await capture("area-native-preview");
  nativeKeys(pid, ["control up"]);
  await expect(page.locator("[data-cycle]")).toHaveCount(0);
  await expect(tab(page, "Page B")).toHaveAttribute("aria-selected", "true");
  await expect.poll(() => sent.get("view_layout") ?? 0).toBe(commits + 1);
  await quietFor(page, 300, "no further layout commit follows");
  expect(sent.get("view_layout") ?? 0).toBe(commits + 1);
  expect(await inPage(current, "window.tabKeys")).toBe(0);
  await expect.poll(async () => (await zoomOf(previous)).focused).toBe(true);
  // A key code passes through the operator's input source, so the typing
  // uses digits: a letter is ㅋ under Korean 2-set and leaves a composition
  // open that turns the next chord into IME input.
  nativeKeys(pid, ["1"]);
  expect(await inPage(previous, "document.getElementById('q').value")).toBe("1");
  expect(await inPage(current, "document.querySelector('input').value")).toBe("한글 확인");

  // Escape from the actual native page preserves both the selection and owner.
  await tab(page, "한글 브라우저").click();
  await inPage(current, "document.querySelector('input').focus()");
  await focus(current, originalId);
  const canceled = sent.get("view_layout") ?? 0;
  nativeKeys(pid, ["control down", "tab"]);
  await expect(page.locator("[data-cycle=area]")).toBeVisible();
  nativeKeys(pid, ["escape", "control up"]);
  await expect(page.locator("[data-cycle]")).toHaveCount(0);
  await expect(tab(page, "한글 브라우저")).toHaveAttribute("aria-selected", "true");
  expect(sent.get("view_layout") ?? 0).toBe(canceled);
  await expect.poll(async () => (await zoomOf(current)).focused).toBe(true);
  await expect(page.locator('[data-keyboard-area=true]')).toHaveCount(1);
  nativeKeys(pid, ["2"]);
  // The caret sits wherever the script's focus put it, so only the landing is checked.
  expect(await inPage(current, "document.querySelector('input').value")).toContain("2");
  await capture("area-native-readable");

  // A native-window blur cancels a fresh hold; a later release cannot commit it.
  nativeKeys(pid, ["control down", "tab"]);
  await expect(page.locator("[data-cycle=area]")).toBeVisible();
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.blur());
  await expect(page.locator("[data-cycle]")).toHaveCount(0);
  // The window coming back gives the keyboard to the page that started the hold.
  await app.evaluate(({ app: electron, BrowserWindow }) => { electron.focus({ steal: true }); BrowserWindow.getAllWindows()[0]!.focus(); });
  await expect.poll(async () => (await zoomOf(current)).focused).toBe(true);
  nativeKeys(pid, ["control up"]);
  await expect(tab(page, "한글 브라우저")).toHaveAttribute("aria-selected", "true");
  expect(sent.get("view_layout") ?? 0).toBe(canceled);
  expect(originalId).not.toBe(previousId);

  // A rebound two-modifier chord keeps the release contract: letting go of
  // Control while Option is still down commits once, and the next typing
  // reaches the chosen page rather than the page that started the hold.
  await page.locator("[data-open-settings]").click();
  await page.locator('[data-settings-tab="shortcuts"]').click();
  await page.locator('[data-shortcut-record="recent_area_tab"]').click();
  // A native page's hold starts from the host's copy of the chords, which
  // the shell reports after the core stores the binding; the host takes it
  // and then rebuilds the menu in one call, so a new menu means it has it.
  // The chord applies as it is pressed, so the menu is read first.
  await app.evaluate(({ Menu }) => { (globalThis as { menuBeforeRebind?: unknown }).menuBeforeRebind = Menu.getApplicationMenu(); });
  await page.keyboard.press("Control+Alt+Tab");
  await expect(page.locator('[data-shortcut-effective="recent_area_tab"]')).toHaveText("⌃⌥⇥");
  await expect.poll(() => app!.evaluate(({ Menu }) => Menu.getApplicationMenu() !== (globalThis as { menuBeforeRebind?: unknown }).menuBeforeRebind)).toBe(true);
  await page.keyboard.press("Escape");
  await inPage(previous, "document.getElementById('q').value = ''");
  await inPage(current, "document.querySelector('input').focus()");
  await focus(current, originalId);
  const rebound = sent.get("view_layout") ?? 0;
  const originText = await inPage(current, "document.querySelector('input').value");
  nativeKeys(pid, ["option down", "control down", "tab"]);
  await expect(page.locator('[data-cycle=area] [aria-selected=true]')).toHaveAttribute("data-cycle-row", previousId);
  expect(sent.get("view_layout") ?? 0).toBe(rebound);
  await capture("area-native-rebound-preview");
  nativeKeys(pid, ["control up"]);
  await expect(page.locator("[data-cycle]")).toHaveCount(0);
  await expect(tab(page, "Page B")).toHaveAttribute("aria-selected", "true");
  await expect.poll(() => sent.get("view_layout") ?? 0).toBe(rebound + 1);
  nativeKeys(pid, ["option up"]);
  await expect.poll(async () => (await zoomOf(previous)).focused).toBe(true);
  nativeKeys(pid, ["3"]);
  expect(await inPage(previous, "document.getElementById('q').value")).toBe("3");
  expect(await inPage(current, "document.querySelector('input').value")).toBe(originText);
  expect(sent.get("view_layout") ?? 0).toBe(rebound + 1);
  await capture("area-native-rebound-released");
});

/** A two-finger pinch at the middle of the page showing `url`, then the page's visual zoom. */
function pinch(url: string): Promise<number> {
  return app!.evaluate(async ({ BrowserWindow }, url) => {
    const child = BrowserWindow.getAllWindows()[0]!.contentView.children.find((view) => (view as { webContents?: Electron.WebContents }).webContents?.getURL() === url) as unknown as { webContents: Electron.WebContents };
    const contents = child.webContents;
    contents.debugger.attach();
    try {
      await contents.debugger.sendCommand("Input.synthesizePinchGesture", { x: 100, y: 100, scaleFactor: 2, gestureSourceType: "touch" });
      return (await contents.executeJavaScript("window.visualViewport.scale")) as number;
    } finally {
      contents.debugger.detach();
    }
  }, url);
}

test("zoom: the text-size commands zoom a focused page in Chrome's steps and a pinch zooms it", { tag: NEEDS_FOCUS }, async () => {
  ({ app } = await launchShell(run.env));
  await fitWindow(app, WINDOW);
  const page = await shellPage(app);
  const sent = countSent(page);
  await page.reload();
  await enterWorkspaceWithLane(page, "fixture");
  const pageA = `${origin}/a.html`;
  expect(await openFromCli(pageA, ["--wait"])).toMatchObject({ ok: true });
  await expect.poll(async () => (await viewOf(pageA)).visible).toBe(true);
  const textScales = () => (sent.get("pane_text_scale") ?? 0) + (sent.get("editor_text_scale") ?? 0);

  // With the page holding the keyboard, each command zooms the page one of
  // Chrome's steps, the page keeps the keyboard, and no text size moves. A
  // page holds the keyboard only in the key window, so this test's window
  // comes to the front.
  await focusPage(app, { url: pageA });
  const steps: [string, number][] = [["text_larger", 1.1], ["text_larger", 1.25], ["text_smaller", 1.1], ["text_smaller", 1], ["text_smaller", 0.9], ["text_reset", 1]];
  for (const [command, factor] of steps) {
    await menuClick(command);
    expect(await zoomOf(pageA), command).toMatchObject({ factor, focused: true });
  }

  // ⌘+ (⌘⇧=) zooms in too, as in Chrome.
  await app.evaluate(({ BrowserWindow }, url) => {
    const child = BrowserWindow.getAllWindows()[0]!.contentView.children.find((view) => (view as { webContents?: Electron.WebContents }).webContents?.getURL() === url) as unknown as { webContents: Electron.WebContents };
    child.webContents.sendInputEvent({ type: "keyDown", keyCode: "=", modifiers: ["meta", "shift"] });
  }, pageA);
  await expect.poll(async () => (await zoomOf(pageA)).factor).toBe(1.1);
  await quietFor(page, 300, "the zoom factor holds");
  expect(textScales(), "a text size changed while the page held the keyboard").toBe(0);

  // With the shell holding the keyboard, the same command sizes the terminal's text and leaves the page alone.
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.webContents.focus());
  await page.locator("[data-pane-view] .xterm-helper-textarea").first().focus();
  await expect.poll(async () => (await zoomOf(pageA)).focused).toBe(false);
  await menuClick("text_larger");
  await expect.poll(textScales).toBe(1);
  expect((await zoomOf(pageA)).factor).toBe(1.1);
  await menuClick("text_reset");
  await expect.poll(textScales).toBe(2);

  // A pinch zooms the page, also after it navigates into another renderer.
  expect(await pinch(pageA)).toBeGreaterThan(1.2);
  const before = (await zoomOf(pageA)).pid;
  const moved = `${origin.replace("127.0.0.1", "localhost")}/b.html`;
  await inPage(pageA, `location.href = ${JSON.stringify(moved)}`);
  await viewOf(moved);
  expect((await zoomOf(moved)).pid, "navigation did not swap the renderer").not.toBe(before);
  await expect.poll(() => inPage<number>(moved, "window.visualViewport.scale")).toBe(1);
  expect(await pinch(moved)).toBeGreaterThan(1.2);
  await windowShot("browser-zoom-pinched");
});

// The keys every browser answers in its page (docs/browser-displays/page-behavior.md, Page keys), pressed in a
// page as the operator would, through the page's own input, so the host's `before-input-event` sees them.
test("page keys: a page reloads, goes back and forward, and hands its address field the keyboard as Chrome's keys do", { tag: "@platform" }, async () => {
  ({ app } = await launchShell(run.env));
  await fitWindow(app, WINDOW);
  const page = await shellPage(app);
  await enterWorkspaceWithLane(page, "fixture");
  const pageA = `${origin}/a.html`;
  const pageB = `${origin}/b.html`;
  expect(await openFromCli(pageA, ["--wait"])).toMatchObject({ ok: true });
  await expect.poll(async () => (await viewOf(pageA)).visible).toBe(true);
  const mac = process.platform === "darwin";
  const keys = mac
    ? { reload: ["R", ["meta"]], address: ["L", ["meta"]], back: ["[", ["meta"]], forward: ["]", ["meta"]] }
    : { reload: ["R", ["control"]], address: ["L", ["control"]], back: ["Left", ["alt"]], forward: ["Right", ["alt"]] };
  const press = (url: string, [keyCode, modifiers]: (string | string[])[]) =>
    app!.evaluate(({ BrowserWindow }, { url, keyCode, modifiers }) => {
      const child = BrowserWindow.getAllWindows()[0]!.contentView.children.find((view) => (view as { webContents?: Electron.WebContents }).webContents?.getURL() === url) as unknown as { webContents: Electron.WebContents };
      child.webContents.sendInputEvent({ type: "keyDown", keyCode, modifiers: modifiers as Electron.InputEvent["modifiers"] });
    }, { url, keyCode: keyCode as string, modifiers: modifiers as string[] });

  // Reload: what the document held is gone, and the page is the same address.
  await inPage(pageA, "window.kept = 1");
  await press(pageA, keys.reload);
  await expect.poll(() => inPage<number | null>(pageA, "window.kept ?? null")).toBeNull();

  // The address key moves the keyboard to the page's address field, the whole address selected for the next key to replace.
  await press(pageA, keys.address);
  const addressHeld = () => page.evaluate(() => {
    const held = document.activeElement;
    return held instanceof HTMLInputElement && held.matches('[data-browser-address="true"]') ? { value: held.value, from: held.selectionStart, to: held.selectionEnd } : null;
  });
  await expect.poll(addressHeld, { message: "the page's address field holds the keyboard with the whole address selected" }).toEqual({ value: pageA, from: 0, to: pageA.length });
  await windowShot("browser-page-keys-address");
  await page.keyboard.type(pageB);
  await page.keyboard.press("Enter");
  await viewOf(pageB);

  // Back and forward walk the page's own history. A navigation the operator typed is one they can go back from;
  // Chromium skips an entry a script added with no press, so the address field makes the step before.
  await press(pageB, keys.back);
  await viewOf(pageA);
  await press(pageA, keys.forward);
  await viewOf(pageB);
});

// Chromium focuses a page's view as each new document commits; a page that
// reloads itself took the keyboard from the terminal the operator typed in.
test("refresh focus: a page that loads itself again never takes the keyboard from the terminal", { tag: NEEDS_FOCUS }, async () => {
  ({ app } = await launchShell(run.env));
  // Wide enough that the desk with the page and the tool column (768) leaves the focused terminal's left side in
  // sight; at WINDOW it covers every pane.
  await fitWindow(app, { ...WINDOW, width: 1440 });
  const page = await shellPage(app);
  await enterWorkspaceWithLane(page, "fixture");
  const refresh = `${origin}/refresh.html`;
  expect(await openFromCli(refresh, ["--wait"])).toMatchObject({ ok: true });
  await expect.poll(async () => (await viewOf(refresh)).visible).toBe(true);
  // The window takes the keyboard (through the page, the only way the
  // fixture makes it key), then the terminal takes it back, natively and in
  // the shell, so its area holds the keyboard before the page loads again.
  await focusPage(app, { url: refresh });
  const keyboardOnPage = page.locator("[data-keyboard-area=true] [data-view-tab-bar]");
  await expect(keyboardOnPage).toHaveCount(1);
  // Playwright's click reaches the shell's renderer, not the native responder.
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.webContents.focus());
  // The lane overlays the terminal's right side; its top left stays the terminal's.
  await page.locator('[data-pane-view][data-focused="true"] .xterm-screen').click({ position: { x: 12, y: 12 } });
  const terminal = page.locator('[data-pane-view][data-focused="true"] .xterm-helper-textarea');
  await expect(keyboardOnPage).toHaveCount(0);
  const holds = () => app!.evaluate(({ BrowserWindow }, url) => {
    const window = BrowserWindow.getAllWindows().find((candidate) => candidate.getParentWindow() === null)!;
    const child = window.contentView.children.find((view) => (view as { webContents?: Electron.WebContents }).webContents?.getURL() === url) as unknown as { webContents: Electron.WebContents } | undefined;
    return { window: window.isFocused(), shell: window.webContents.isFocused(), page: child?.webContents.isFocused() ?? null };
  }, refresh);
  await expect.poll(holds).toEqual({ window: true, shell: true, page: false });
  const returned = () => hostLog(run.env).filter((line) => line.event === "browser.navigation_focus_returned").length;
  await expect.poll(returned, { message: "three of the page's loads took the keyboard and gave it back", timeout: 15_000 }).toBeGreaterThanOrEqual(3);
  await expect.poll(holds).toEqual({ window: true, shell: true, page: false });
  expect(await terminal.evaluate((element) => element === document.activeElement), "the terminal keeps the shell's keyboard").toBe(true);
  await expect(keyboardOnPage, "the page's area never became the keyboard's").toHaveCount(0);
});

test("expand: Zoom pane in a focused page expands the lane and back while the page keeps the keyboard", { tag: NEEDS_FOCUS }, async () => {
  ({ app } = await launchShell(run.env));
  await fitWindow(app, WINDOW);
  const page = await shellPage(app);
  await enterWorkspaceWithLane(page, "fixture");
  const pageA = `${origin}/a.html`;
  expect(await openFromCli(pageA, ["--wait"])).toMatchObject({ ok: true });
  await expect.poll(async () => (await viewOf(pageA)).visible).toBe(true);
  const screen = page.locator("[data-workspace-screen]");
  await expect(screen).not.toHaveAttribute("data-lane-mode", "expanded");

  // The chord reaches the menu the way an accelerator does; each press
  // toggles the lane and the page still takes the next key and the next press.
  await focusPage(app, { url: pageA });
  await menuClick("toggle_zoom");
  await expect(screen).toHaveAttribute("data-lane-mode", "expanded");
  await quietFor(page, 300, "the expanded lane settles");
  expect((await zoomOf(pageA)).focused, "the page lost the keyboard to the shell").toBe(true);
  await menuClick("toggle_zoom");
  await expect(screen).not.toHaveAttribute("data-lane-mode", "expanded");
  await quietFor(page, 300, "the lane settles back");
  expect((await zoomOf(pageA)).focused, "the page lost the keyboard to the shell").toBe(true);
});

test("directional terminal menu commands leave a native page holding its next input", { tag: NEEDS_FOCUS }, async () => {
  ({ app } = await launchShell(run.env));
  await fitWindow(app, WINDOW);
  const page = await shellPage(app);
  await enterWorkspaceWithLane(page, "fixture");
  const address = `${origin}/a.html`;
  expect(await openFromCli(address, ["--wait"])).toMatchObject({ ok: true });
  await expect.poll(async () => (await viewOf(address)).visible).toBe(true);
  await focusPage(app, { url: address });
  await inPage(address, "document.querySelector('input').focus()");
  for (const direction of ["left", "right", "up", "down"] as const) {
    await menuClick(`focus_pane_${direction}`);
    await expect.poll(async () => (await zoomOf(address)).focused).toBe(true);
  }
  await app.evaluate(({ BrowserWindow }) => {
    const window = BrowserWindow.getAllWindows().find((candidate) => candidate.getParentWindow() === null)!;
    const contents = [window.webContents, ...window.contentView.children.map((view) => (view as unknown as { webContents: Electron.WebContents }).webContents)].find((contents) => contents.isFocused());
    if (!contents) throw new Error("no page holds the keyboard");
    contents.insertText("page-kept-input");
  });
  await expect.poll(() => inPage(address, "document.querySelector('input').value")).toBe("page-kept-input");
});

/** The documents expanded over the body with the tool column closed, so their areas have the width to sit side by side (PRD right-lane B8; lane-two-columns B14, B20). */
async function widenFiles(page: Page): Promise<void> {
  await showDocuments(page);
  // The file tree takes the desk's list column; the areas get the whole desk (mission-152).
  await hideExplorer(page);
  const tool = page.locator('[data-lane-column="tool"]');
  if ((await tool.count()) > 0) await tool.locator("[data-lane-tool-close]").click();
  await expect(tool).toHaveCount(0);
  const screen = page.locator("[data-workspace-screen]");
  if ((await screen.getAttribute("data-lane-mode")) !== "expanded") await chooseExpand(page);
  await expect(screen).toHaveAttribute("data-lane-mode", "expanded");
}

/**
 * The window's body left of the rail at `width` CSS pixels, which a lane
 * width rule needs wider than a CI screen: the shell is zoomed to fit what
 * macOS grants, so a native page is `width`'s share of the window.
 */
async function bodyWidth(page: Page, width: number): Promise<number> {
  const inset = await page.evaluate(() => innerWidth - document.querySelector<HTMLElement>("[data-lane-row]")!.clientWidth);
  const zoom = await app!.evaluate(({ BrowserWindow, screen }, wanted) => {
    const window = BrowserWindow.getAllWindows()[0]!;
    const work = screen.getPrimaryDisplay().workArea;
    // eslint-disable-next-line hide-e2e/window-size-through-fixture -- the lane is asserted in whole CSS pixels of bodies wider than a CI screen (as right-lane.spec.ts does); the shell's zoom keeps the CSS width whatever macOS grants, and nothing here orders the window out and in.
    window.setBounds({ x: work.x, y: work.y, width: Math.min(wanted, work.width), height: Math.min(640, work.height) });
    window.webContents.setZoomFactor(window.getContentBounds().width / wanted);
    return window.webContents.getZoomFactor();
  }, width + inset);
  await expect.poll(() => page.locator("[data-lane-row]").evaluate((element) => element.clientWidth)).toBe(width);
  return zoom;
}

/** A lane width as the core stores it for the checkout, absent until it is first set: the documents' `document_width` or the panel tools' `panel_width` (PRD lane-two-columns D-09). */
function storedLaneWidth(field: "document_width" | "panel_width" = "document_width"): number | undefined {
  const views = JSON.parse(fs.readFileSync(path.join(run.env.HIDE_STATE_DIR!, "workspace-views.json"), "utf8")) as { workspaces: ({ path: string } & Partial<Record<typeof field, number>>)[] };
  return views.workspaces.find((entry) => entry.path.endsWith(`${path.sep}fixture`) || entry.path.endsWith("/fixture"))?.[field];
}

// No `@platform` here or on the two width and size tests below: their numbers
// are the web shell's layout, which the runners of every system draw at one
// scale (with-hide/hide#3803, #3972).
test("page width: a page opened into the lane widens it to 900 beside Agent Views' 480, and a width the operator narrows it to stays", async () => {
  ({ app } = await launchShell(run.env));
  const page = await shellPage(app);
  await enterWorkspace(page, "fixture");
  const zoom = await bodyWidth(page, 1800);
  const notes = path.join(fs.realpathSync(fixture.root), "fixture", "page-width-notes.md");
  fs.writeFileSync(notes, "# Notes\n");
  const site = `${origin}/site.html`;
  const divider = page.locator('[data-lane-divider="lane"]');

  // A file from the operator's pane waits on the desk with the lane closed
  // (PRD lane-desk-pair-view B2); the desk button brings it up at the
  // documents' 520 default.
  expect(await cliFromPane(["file", "open", notes])).toMatchObject({ ok: true });
  await showDocuments(page);
  await expect(divider).toHaveAttribute("aria-valuenow", "520");
  await windowShot("page-width-before");

  // A page opened from the operator's pane comes in front and the lane
  // widens to 900, so the site draws its desktop layout (B1).
  await openLoaded(site);
  await expect(divider).toHaveAttribute("aria-valuenow", "900");
  await expect.poll(() => storedLaneWidth()).toBe(900);
  // Only the documents widen; the width Memory and the other panel tools share is left as it was.
  expect(storedLaneWidth("panel_width")).toBeUndefined();
  const displayId = await displayIdOf(page, "Site");
  // The page fills its slot, the lane's 900 less the area's edges; the shell
  // is zoomed to fit the window, so its CSS width is the slot's share of it.
  await expect.poll(async () => (await viewOf(site)).visible).toBe(true);
  // Keep subpixel CSS edges until zooming into native window points.
  const slot = (await page.locator(`[data-browser-slot="${displayId}"]`).boundingBox())!;
  expect(slot.width).toBeGreaterThan(880);
  // A page is a native view drawn over the shell, so it starts after the lane's divider; one under it would take the drag.
  const grip = (await divider.boundingBox())!;
  expect(slot.x).toBeGreaterThanOrEqual(grip.x + grip.width - 0.5);
  await expect.poll(async () => {
    const bounds = (await viewOf(site)).bounds;
    return Math.max(
      Math.abs(bounds.x - slot.x * zoom),
      Math.abs(bounds.y - slot.y * zoom),
      Math.abs(bounds.x + bounds.width - (slot.x + slot.width) * zoom),
      Math.abs(bounds.y + bounds.height - (slot.y + slot.height) * zoom),
    );
  }).toBeLessThanOrEqual(1);
  await expect.poll(async () => Math.abs((await inPage<number>(site, "innerWidth")) - slot.width * zoom)).toBeLessThanOrEqual(1);
  await expect.poll(async () => Math.abs((await inPage<number>(site, "innerWidth")) - (await viewOf(site)).bounds.width)).toBeLessThanOrEqual(1);
  await windowShot("page-width-widened");

  // The operator narrows it; a file in front and the page tab chosen again
  // leave that width as it is (B3, B4).
  await divider.focus();
  for (let step = 0; step < 3; step += 1) await divider.press("ArrowRight");
  await expect(divider).toHaveAttribute("aria-valuenow", "804");
  expect(await cliFromPane(["file", "open", notes])).toMatchObject({ ok: true });
  await expect(tab(page, "page-width-notes.md")).toHaveAttribute("aria-selected", "true");
  await tab(page, "Site").click();
  await shownAndSelected(page, site, displayId);
  await quietFor(page, 300, "no widening follows a page tab chosen");
  await expect(divider).toHaveAttribute("aria-valuenow", "804");
  await expect.poll(() => storedLaneWidth()).toBe(804);
});

test("page width: widening leaves Agent Views 480, never narrows, and leaves an expanded lane alone", async () => {
  ({ app } = await launchShell(run.env));
  const page = await shellPage(app);
  // Every frame from a fresh connection is counted.
  const sent = countSent(page);
  await page.reload();
  await enterWorkspace(page, "fixture");
  const body = 1200;
  await bodyWidth(page, body);
  const divider = page.locator('[data-lane-divider="lane"]');
  const tool = page.locator('[data-lane-column="tool"]');
  // What Agent Views keeps beside the documents and the tool column (B2).
  const room = async () => body - 8 - ((await tool.count()) ? Math.round((await tool.boundingBox())!.width) + 8 : 0) - 480;

  // The page waits on the desk with the lane closed until the desk button
  // brings it up, and loads there (PRD lane-desk-pair-view B2).
  await quietFor(page, 300, "every terminal's first fit has landed");
  const before = sent.get("terminal_resize") ?? 0;
  const panes = await page.locator("[data-pane-view]").count();
  const loading = openLoaded(`${origin}/site.html`);
  await showDocuments(page);
  await loading;
  // The desk stands beside Agent Views, which keeps 480, already at the
  // page's width, so each terminal resizes once (D-50).
  await expect(page.locator("[data-workspace-screen]")).toHaveAttribute("data-lane-mode", "docked");
  await expect.poll(async () => Number(await divider.getAttribute("aria-valuenow"))).toBe(await room());
  await quietFor(page, 300, "a second widening would have resized the terminals by now");
  expect((sent.get("terminal_resize") ?? 0) - before).toBe(panes);

  // Narrowed to its minimum, the next page widens it only as far again.
  const box = (await divider.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + 100);
  await page.mouse.down();
  await page.mouse.move(box.x + 600, box.y + 100, { steps: 6 });
  await page.mouse.up();
  await expect(divider).toHaveAttribute("aria-valuenow", "360");
  expect(await openFromCli(`${origin}/site-2.html`, ["--wait"])).toMatchObject({ ok: true });
  await expect.poll(async () => Number(await divider.getAttribute("aria-valuenow"))).toBe(await room());
  const widened = await room();
  await expect.poll(() => storedLaneWidth()).toBe(widened);

  // A wider window and an expanded lane: a page opened there changes no width.
  await chooseExpand(page);
  await expect(page.locator("[data-workspace-screen]")).toHaveAttribute("data-lane-mode", "expanded");
  expect(await openFromCli(`${origin}/a.html`, ["--wait"])).toMatchObject({ ok: true });
  await expect(tab(page, "Page A")).toHaveAttribute("aria-selected", "true");
  await quietFor(page, 300, "no widening in an expanded lane");
  expect(storedLaneWidth()).toBe(widened);
});

// No `@platform`: the zoom arrives through the menu item, not a system key,
// and a `@needs-focus` test under `--grep @platform` would run every
// background test it depends on (playwright.config.ts).
test("page zoom: a zoomed page shows its zoom in the address field, steps in the popover and loses the badge at 100%", { tag: NEEDS_FOCUS }, async () => {
  ({ app } = await launchShell(run.env));
  await fitWindow(app, WINDOW);
  const page = await shellPage(app);
  const sent = countSent(page);
  await page.reload();
  await enterWorkspaceWithLane(page, "fixture");
  const first = `${origin}/site.html`;
  const second = `${origin}/site-2.html`;
  expect(await openFromCli(first, ["--wait"])).toMatchObject({ ok: true });
  const firstId = await displayIdOf(page, "Site");
  const badge = page.locator(`[data-browser-display="${firstId}"] [data-browser-zoom]`);
  await expect.poll(async () => (await viewOf(first)).visible).toBe(true);
  await expect(badge).toHaveCount(0);

  // ⌘= on the focused page: the badge reads Chrome's next step (B6).
  await focusPage(app, { url: first });
  await menuClick("text_larger");
  await expect(badge).toHaveText("110%");

  // The popover steps the page and stays open, the keyboard left in the shell (B7).
  await badge.click();
  const popover = page.locator("[data-browser-zoom-popover]");
  await expect(popover).toBeVisible();
  await popover.locator('[data-browser-zoom-step="in"]').click();
  await expect(popover.locator("[data-browser-zoom-level]")).toHaveText("125%");
  await expect(badge).toHaveText("125%");
  expect(await zoomOf(first)).toMatchObject({ factor: 1.25, focused: false });
  await windowShot("page-zoom-popover");
  await popover.locator('[data-browser-zoom-step="out"]').click();
  await expect(badge).toHaveText("110%");
  await page.keyboard.press("Escape");
  await expect(popover).toHaveCount(0);

  // Another page of the same host shows the zoom it shares (B9).
  expect(await openFromCli(second, ["--wait"])).toMatchObject({ ok: true });
  const secondId = await displayIdOf(page, "Site two");
  await expect(page.locator(`[data-browser-display="${secondId}"] [data-browser-zoom]`)).toHaveText("110%");
  await windowShot("page-zoom-badge");

  // Back at 100% the badge and its popover go (B8).
  await page.locator(`[data-browser-display="${secondId}"] [data-browser-zoom]`).click();
  await page.locator('[data-browser-zoom-popover] [data-browser-zoom-step="reset"]').click();
  await expect(page.locator("[data-browser-zoom-popover]")).toHaveCount(0);
  await expect(page.locator(`[data-browser-display="${secondId}"] [data-browser-zoom]`)).toHaveCount(0);
  expect((await zoomOf(second)).factor).toBe(1);
  await page.locator(`[data-view-tab-bar] [role="tab"][data-display="${firstId}"]`).click();
  await expect(badge).toHaveCount(0);

  // At a device size the focused page takes ⌘= and zooms nothing, and no text size moves (B13).
  const device = page.locator(`[data-browser-display="${firstId}"] [data-browser-device-button]`);
  await device.click();
  await page.locator('[data-browser-device-menu] [data-browser-device-choice="mobile"]').click();
  await expect.poll(() => inPage<number>(first, "innerWidth")).toBe(390);
  await focusPage(app, { url: first });
  await menuClick("text_larger");
  await quietFor(page, 300, "a zoom the device size took");
  expect(await zoomOf(first)).toMatchObject({ factor: 1, focused: true });
  expect((sent.get("pane_text_scale") ?? 0) + (sent.get("editor_text_scale") ?? 0)).toBe(0);
  await expect(badge).toHaveCount(0);
});

test("device size: a page lays out at 390, 768 and 1280 CSS pixels at any zoom, keeps it across a navigation and fits again", async () => {
  ({ app } = await launchShell(run.env));
  await fitWindow(app, WINDOW);
  const page = await shellPage(app);
  await enterWorkspaceWithLane(page, "fixture");
  const site = `${origin}/site.html`;
  await openLoaded(site);
  const displayId = await displayIdOf(page, "Site");
  const toolbar = page.locator(`[data-browser-display="${displayId}"]`);
  const button = toolbar.locator("[data-browser-device-button]");
  const agent = await inPage<string>(site, "navigator.userAgent");
  // The page's host zooms to 110%, which the device size must not move.
  await app.evaluate(({ BrowserWindow }, url) => {
    const child = BrowserWindow.getAllWindows()[0]!.contentView.children.find((view) => (view as { webContents?: Electron.WebContents }).webContents?.getURL() === url) as unknown as { webContents: Electron.WebContents };
    child.webContents.setZoomFactor(1.1);
  }, site);
  await toolbar.locator('[data-browser-command="reload"]').click();
  await expect(toolbar.locator("[data-browser-zoom]")).toHaveText("110%");
  await expect(button).toHaveAttribute("data-browser-device-button", "fit");
  await expect(button.locator("[data-browser-device-label]")).toHaveCount(0);

  const choose = async (device: string) => {
    await button.click();
    await page.locator(`[data-browser-device-menu] [data-browser-device-choice="${device}"]`).click();
    await expect(button).toHaveAttribute("data-browser-device-button", device);
  };
  for (const [device, width] of [["mobile", 390], ["tablet", 768], ["desktop", 1280]] as const) {
    await choose(device);
    await expect.poll(() => inPage<number>(site, "innerWidth"), { message: device }).toBe(width);
    await expectOnSlot(page, site, displayId);
    await expect(toolbar.locator("[data-browser-zoom]")).toHaveCount(0);
    const frame = await page.locator(`[data-browser-slot="${displayId}"]`).evaluate((element) => element.clientWidth);
    await expect(button.locator("[data-browser-device-label]")).toHaveText(frame < width ? `${width} · ${Math.round((frame / width) * 100)}%` : `${width}`);
    await windowShot(`device-size-${device}`);
  }
  expect(await inPage<string>(site, "navigator.userAgent")).toBe(agent);

  // The size survives a navigation inside the display (B14).
  await choose("mobile");
  const moved = `${origin}/site-2.html`;
  await inPage(site, `location.href = ${JSON.stringify(moved)}`);
  await viewOf(moved);
  await expect.poll(() => inPage<number>(moved, "innerWidth")).toBe(390);
  expect((await zoomOf(moved)).factor).toBe(1.1);

  // Fit puts the page back on its area at its zoom, the badge with it.
  await choose("fit");
  await expect(toolbar.locator("[data-browser-zoom]")).toHaveText("110%");
  await expectOnSlot(page, moved, displayId);
  const slot = await slotBounds(page, displayId);
  await expect.poll(async () => Math.abs((await inPage<number>(moved, "innerWidth")) - slot.width / 1.1)).toBeLessThanOrEqual(1);
  await app.evaluate(({ BrowserWindow }, url) => {
    const child = BrowserWindow.getAllWindows()[0]!.contentView.children.find((view) => (view as { webContents?: Electron.WebContents }).webContents?.getURL() === url) as unknown as { webContents: Electron.WebContents };
    child.webContents.setZoomFactor(1);
  }, moved);
});
