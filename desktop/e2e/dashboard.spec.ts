// 모아보기, the Overview's tab of every page (docs/ui-behavior/dashboard.md),
// in the desktop app with real pages: what an agent's open and a running web
// server put there, a page whole and as a View being one page, and what a
// restart, a stopped server and a removal leave. The operator's app, engine
// and browser are never used.
import { expect, type ElectronApplication, type Locator, type Page } from "@playwright/test";
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import type { HideAnswer } from "../../web/e2e/agent-pane";
import { chooseCoreLanguage, untilLogged, withControl } from "../../web/e2e/daemon-actions";
import { enterWorkspaceWithLane } from "../../web/e2e/wire";
import { connectHome, fitWindow, launchShell, screenshot, startStack, test, type Stack } from "./fixture";
import { evaluateIn, pageUrls, sendInput } from "./page-input";

test.describe.configure({ timeout: 180_000 }); // wait-ok: each test opens the app and its daemon, one of them twice

const SHOP = `<!doctype html><meta charset="utf-8"><title>쇼핑몰</title><style>body{margin:0;font:16px sans-serif;background:#f8fafc;color:#0f172a}header{background:#0f766e;color:#fff;padding:28px 40px;font-size:28px;font-weight:700}main{display:grid;grid-template-columns:repeat(3,1fr);gap:20px;padding:32px 40px}article{background:#fff;border:1px solid #e2e8f0;border-radius:12px;padding:24px;height:150px}</style><header>가을 새 상품</header><main><article>코트</article><article>니트</article><article>구두</article><article>가방</article><article>모자</article><article>장갑</article></main>`;
const SPEND = `<!doctype html><meta charset="utf-8"><title>11월 지출 정리</title><style>body{margin:0;padding:40px;font:18px sans-serif;background:#fffbeb;color:#422006}div{height:34px;margin:14px 0;background:#f59e0b;border-radius:6px}</style><h1>11월 지출 정리</h1><div style="width:82%"></div><div style="width:56%"></div><div style="width:34%"></div><div style="width:61%"></div>`;

type Answer = { ok: boolean; value?: Record<string, unknown>; error?: { code?: string } };
const answered = (ran: HideAnswer) => JSON.parse(ran.out.trim().split("\n").at(-1) ?? "null") as Answer;

/** A web server of its own process in `cwd`, as a development server is; `port` 0 takes a free one. */
async function serve(cwd: string, port = 0): Promise<{ child: ChildProcess; port: number }> {
  const child = spawn(process.execPath, ["-e", "const s=require('node:http').createServer((q,r)=>{r.writeHead(200,{'content-type':'text/html; charset=utf-8'});r.end(process.argv[2]);});s.listen(Number(process.argv[1]),'127.0.0.1',()=>console.log(String(s.address().port)));", String(port), SHOP], { cwd, stdio: ["ignore", "pipe", "inherit"] });
  const taken = await new Promise<number>((resolve, reject) => {
    child.stdout!.once("data", (data) => resolve(Number(String(data).trim())));
    child.once("exit", (code) => reject(new Error(`the server exited ${code}`)));
  });
  return { child, port: taken };
}

async function ended(child: ChildProcess): Promise<void> {
  if (child.exitCode !== null || child.signalCode !== null) return;
  const exit = new Promise((resolve) => child.once("exit", resolve));
  child.kill();
  await exit;
}

/** The Overview on 모아보기. */
async function gathered(page: Page): Promise<Locator> {
  if ((await page.locator("[data-gathered]").count()) === 0) {
    if ((await page.locator('[data-main-tab="gathered"]').count()) === 0) await page.locator("[data-open-overview]").click();
    await page.locator('[data-main-tab="gathered"]').click();
  }
  const tab = page.locator("[data-gathered]");
  await expect(tab).toBeVisible();
  return tab;
}

const group = (tab: Locator, name: string) => tab.locator(`[data-gathered-group="${name}"] [data-gathered-page]`);

/** The native page over the shell, beside the shell's own picture, for a reader to look at. */
async function pagePicture(app: ElectronApplication, name: string): Promise<void> {
  const dir = process.env.HIDE_E2E_SCREENSHOT_DIR;
  if (!dir) return;
  const drawn = await app.evaluate(async ({ BrowserWindow }) => {
    const view = BrowserWindow.getAllWindows()[0]!.contentView.children.find((child) => "webContents" in child && child.getVisible()) as Electron.WebContentsView | undefined;
    return view ? { bounds: view.getBounds(), png: (await view.webContents.capturePage()).toPNG().toString("base64") } : null;
  });
  if (!drawn) throw new Error(`no page is drawn for ${name}`);
  fs.writeFileSync(path.join(dir, `${name}.page.png`), Buffer.from(drawn.png, "base64"));
  fs.writeFileSync(path.join(dir, `${name}.page.json`), JSON.stringify(drawn.bounds));
}

async function opened(label: string): Promise<{ stack: Stack; app: ElectronApplication; page: Page; checkout: string }> {
  const stack = await startStack(label, { family: true });
  try {
    await withControl(stack.daemon, (control) => chooseCoreLanguage(control, "ko"));
    const { app, page } = await launchShell(stack.run.env);
    await fitWindow(app, { width: 1280, height: 860 });
    await enterWorkspaceWithLane(page, "fixture");
    return { stack, app, page, checkout: path.join(stack.fixture.root, "fixture") };
  } catch (error) {
    stack.stop();
    throw error;
  }
}

test("an agent's page stays listed with its picture after its View closed and Hide started again, and a removal leaves its file", async () => {
  const { stack, app: first, page: firstPage, checkout } = await opened("dashboard-made");
  let app: ElectronApplication | null = first;
  try {
    const agent = stack.fixture.runAs(stack.fixture.panes[0]);
    const file = path.join(checkout, "spend.html");
    fs.writeFileSync(file, SPEND);
    const made = answered(await agent(["browser", "open", file, "--wait"]));
    expect(made.ok, JSON.stringify(made)).toBe(true);
    const view = made.value!.view_id as string;
    await untilLogged(stack.daemon, { kind: "page_still.kept", view_id: view }, 1, "the page's picture");
    expect(answered(await agent(["view", "close", view])).ok).toBe(true);

    const tile = group(await gathered(firstPage), "made");
    await expect(tile).toHaveCount(1);
    await expect(tile).toContainText("11월 지출 정리");
    await expect(tile.locator("[data-gathered-picture]")).toBeVisible();

    await app.close();
    app = null;
    stack.run.hide(["stop"]);
    await connectHome(stack.run);
    const again = await launchShell(stack.run.env);
    app = again.app;
    const back = group(await gathered(again.page), "made");
    await expect(back).toContainText("11월 지출 정리");
    await expect(back.locator("[data-gathered-picture]")).toBeVisible();

    // The keyboard reaches the same menu a right click opens.
    await back.locator("[data-gathered-open]").focus();
    await back.locator("[data-gathered-more]").press("Enter");
    await again.page.locator('[data-menu-item="remove"]').press("Enter");
    await expect(again.page.locator("[data-gathered-empty]")).toBeVisible();
    await screenshot(again.page, "dashboard-empty");
    expect(fs.existsSync(file)).toBe(true);
  } finally {
    await app?.close().catch(() => undefined);
    stack.stop();
  }
});

test("a server's page whole and as a View is one page, and its pinned tile follows the server", async () => {
  const { stack, app, page, checkout } = await opened("dashboard-server");
  const folder = path.join(checkout, "shop");
  fs.mkdirSync(folder);
  let server = await serve(folder);
  try {
    const agent = stack.fixture.runAs(stack.fixture.panes[0]);
    const address = `http://localhost:${server.port}/`;
    let tab = await gathered(page);
    const running = group(tab, "server");
    await expect(running).toHaveCount(1, { timeout: 30_000 }); // wait-ok: the next reading of the ports and the one look at the listener
    await expect(running).toContainText(`localhost:${server.port}`);
    await expect(running.locator("[data-gathered-no-picture]")).toHaveCount(1);

    // Whole: the page itself is drawn, live, and Escape in it returns to the tiles.
    await running.locator("[data-gathered-open]").click();
    await expect.poll(() => pageUrls(app)).toEqual([address]);
    await evaluateIn(app, address, "window.kept = 'typed here'");
    await expect(page.locator("[data-gathered-address]")).toContainText(`localhost:${server.port}`);
    await untilLogged(stack.daemon, { kind: "page_still.kept" }, 1, "the page's picture");
    await screenshot(page, "dashboard-whole");
    await pagePicture(app, "dashboard-whole");
    await sendInput(app, address, [{ type: "keyDown", keyCode: "Escape" }, { type: "keyUp", keyCode: "Escape" }]);
    await expect(page.locator("[data-gathered-whole-page]")).toHaveCount(0);
    await expect(running.locator("[data-gathered-picture]")).toBeVisible();

    // As a View: that very page, with nothing loaded again.
    await running.hover();
    await screenshot(page, "dashboard-hover");
    await running.locator("[data-gathered-view]").click();
    await expect(page.locator("[data-browser-slot]")).toBeVisible();
    expect(await pageUrls(app)).toEqual([address]);
    expect(await evaluateIn(app, address, "window.kept")).toBe("typed here");
    tab = await gathered(page);
    await group(tab, "server").locator("[data-gathered-open]").click();
    await expect(page.locator("[data-gathered-whole-page]")).toBeVisible();
    expect(await evaluateIn(app, address, "window.kept")).toBe("typed here");
    expect(await pageUrls(app)).toEqual([address]);
    await page.locator("[data-gathered-back]").click();

    // Added from a pane twice, in two spellings, it is one pinned page.
    const added = answered(await agent(["dashboard", "add", `localhost:${server.port}`, "--name", "쇼핑몰"]));
    expect(added.ok, JSON.stringify(added)).toBe(true);
    expect(answered(await agent(["dashboard", "add", `http://127.0.0.1:${server.port}/`])).ok).toBe(true);
    const pinned = group(tab, "pinned");
    await expect(pinned).toHaveCount(1);
    await expect(pinned).toContainText("쇼핑몰");
    await expect(group(tab, "server")).toHaveCount(0);

    await ended(server.child);
    await expect(pinned).toHaveAttribute("data-gathered-state", "off", { timeout: 30_000 }); // wait-ok: the next reading of the ports
    await expect(pinned.locator("[data-gathered-note]")).toContainText("에 꺼졌어요");
    await expect(pinned.locator("[data-gathered-picture]")).toBeVisible();
    await screenshot(page, "dashboard-stopped");
    server = await serve(folder, server.port);
    await expect(pinned).toHaveAttribute("data-gathered-state", "on", { timeout: 30_000 }); // wait-ok: the next reading of the ports and the one look at the listener

    // Taken off, the server runs on and its View stays.
    const id = (added.value!.page as { id: string }).id;
    expect(answered(await agent(["dashboard", "remove", id])).ok).toBe(true);
    await expect(page.locator("[data-gathered-empty]")).toBeVisible();
    expect((await fetch(address)).ok).toBe(true);
    expect(await pageUrls(app)).toEqual([address]);
  } finally {
    await app.close().catch(() => undefined);
    await ended(server.child);
    stack.stop();
  }
});

test("the operator adds a file and an address, and a pinned file that is gone offers another", async () => {
  const { stack, app, page, checkout } = await opened("dashboard-add");
  try {
    const file = path.join(checkout, "invest.html");
    fs.writeFileSync(file, SPEND);
    const add = async (what: string, name: string) => {
      await page.locator("[data-gathered-add]").click();
      await page.locator("[data-gathered-what]").fill(what);
      await page.locator("[data-gathered-add-name]").fill(name);
      await screenshot(page, "dashboard-add");
      await page.locator("[data-gathered-submit]").click();
      await expect(page.locator("[data-gathered-dialog]")).toHaveCount(0);
    };
    const tab = await gathered(page);
    await add(file, "내 투자");
    await add("https://example.invalid/board", "사내 대시보드");
    await expect(group(tab, "pinned")).toHaveCount(2);
    // Of no project, the address has no View to open as and opens whole all the same.
    const address = group(tab, "pinned").nth(1);
    await expect(address.locator("[data-gathered-view]")).toHaveCount(0);

    fs.rmSync(file);
    await page.locator('[data-main-tab="work"]').click();
    await page.locator('[data-main-tab="gathered"]').click();
    const gone = group(tab, "pinned").first();
    await expect(gone).toHaveAttribute("data-gathered-state", "missing");
    await screenshot(page, "dashboard-missing");
    const other = path.join(checkout, "invest-new.html");
    fs.writeFileSync(other, SPEND);
    await gone.locator("[data-gathered-choose-again]").click();
    await page.locator("[data-gathered-what]").fill(other);
    await page.locator("[data-gathered-submit]").click();
    await expect(gone).toHaveAttribute("data-gathered-state", "plain");
    await expect(gone).toContainText("내 투자");
    await expect(group(tab, "pinned")).toHaveCount(2);
  } finally {
    await app.close().catch(() => undefined);
    stack.stop();
  }
});
