// `hide browser` page commands against a real candidate display: the CLI runs
// in a pane of the private engine, reaches hided's relay with the pane's
// Workspace credential, and drives the display through the desktop's scoped
// gateway. The operator's app, engine and browser are never used.
import { expect, type Dialog, type ElectronApplication, type Page } from "@playwright/test";
import { execFile } from "node:child_process";
import fs from "node:fs";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { WebSocket } from "ws";
import { focusTab, openProject, sendKeys, withControl } from "../../web/e2e/daemon-actions";
import type { AgentFixture } from "../../web/e2e/engine-fixture";
import { enterWorkspaceWithLane, showProjectRow } from "../../web/e2e/wire";
import { fitWindow, HIDE_CLI, hostLog, launchShell, startStack, test, type Isolated, type Stack } from "./fixture";

test.describe.configure({ timeout: 180_000 });
let stack: Stack;
let fixture: AgentFixture;
let run: Isolated;
let app: ElectronApplication | null = null;
let shell: Page | null = null;
let server: Server;
let origin: string;
let child: string;
let sequence = 0;

const PAGE = `<!doctype html><meta charset="utf-8"><title>Agent fixture</title>
<h1>Agent fixture</h1>
<input placeholder="Name"><button onclick="document.querySelector('output').textContent='applied: '+document.querySelector('input').value">Apply</button>
<output></output>
<button onclick="alert('Hello from the fixture')">Alert</button>
<script>console.log('agent fixture ready'); console.warn('agent fixture warning');</script>`;
const CHILD = `<!doctype html><meta charset="utf-8"><title>Child</title>
<input placeholder="Child name"><button onclick="document.querySelector('output').textContent='child: '+document.querySelector('input').value">Send</button>
<output></output><button onclick="confirm('From the frame')">Frame confirm</button>`;

// Another site's frame whose script never yields once the page has loaded, so
// its renderer answers nothing. It tells the server when it starts spinning.
const HUNG_CHILD = `<!doctype html><meta charset="utf-8"><title>Hung child</title>
<script>addEventListener("load", () => setTimeout(() => { navigator.sendBeacon("/hung-now"); for (;;) {} }, 200));</script>`;
const HUNG_PAGE = `<!doctype html><meta charset="utf-8"><title>Hung page</title>
<h1>Beside a hung frame</h1><button>Still readable</button>`;
let hung = false;
const DRAG_PAGE = `<!doctype html><meta charset="utf-8"><title>Drag page</title>
<button id="src" draggable="true">Drag me</button> <button id="dst">Drop here</button> <output></output>
<script>
const out = document.querySelector("output");
document.getElementById("src").addEventListener("dragstart", (event) => event.dataTransfer.setData("text/plain", "hello"));
const dst = document.getElementById("dst");
dst.addEventListener("dragover", (event) => event.preventDefault());
dst.addEventListener("drop", (event) => { event.preventDefault(); out.textContent = "dropped: " + event.dataTransfer.getData("text/plain") + " files: " + event.dataTransfer.files.length; });
</script>`;
// A page whose press handler holds the renderer for 12 s, so the press is
// not answered within a step. It logs every pointer event it receives, and
// when.
const BUSY_PAGE = `<!doctype html><meta charset="utf-8"><title>Busy page</title>
<h1>Busy page</h1><button id="b">Press</button>
<script>
window.log = [];
const note = (what) => window.log.push(what);
const button = document.getElementById("b");
button.addEventListener("mousedown", () => { note("down"); const started = Date.now(); while (Date.now() - started < 12000) {} note("down-done"); });
button.addEventListener("mouseup", () => note("up"));
button.addEventListener("click", () => note("click"));
</script>`;

function quote(value: string): string { return `'${value.replaceAll("'", "'\\''")}'`; }
/** Runs `hide ...` in the isolated pane and returns its exit status and output. */
async function hideCli(args: string[], pane = fixture.panes[0]): Promise<{ status: number; out: string }> {
  const stem = path.join(fixture.root, `browser-agent-${++sequence}`);
  const output = `${stem}.out`, status = `${stem}.status`;
  const command = `HIDE_STATE_DIR=${quote(run.env.HIDE_STATE_DIR!)} ${[HIDE_CLI, ...args].map(quote).join(" ")} > ${quote(output)}; printf '%s' "$?" > ${quote(status)}\r`;
  await withControl(stack.daemon, async (control) => sendKeys(control, pane, command));
  await expect.poll(() => fs.existsSync(status), { timeout: 60_000 }).toBe(true);
  return { status: Number(fs.readFileSync(status, "utf8")), out: fs.readFileSync(output, "utf8") };
}
const browserCli = (args: string[], pane?: string) => hideCli(["browser", ...args], pane);
/** Which View each area shows, from `hide view list`. */
async function shownViews(): Promise<unknown> {
  const answer = JSON.parse((await hideCli(["view", "list"])).out.trim().split("\n").at(-1)!) as { value: { views: { view_id: string; selected: boolean; active_area: boolean }[] } };
  expect(answer.value.views.length).toBeGreaterThan(0);
  return answer.value.views.map(({ view_id, selected, active_area }) => ({ view_id, selected, active_area }));
}
async function json(args: string[]): Promise<Record<string, unknown>> {
  const { status, out } = await browserCli(args);
  let answer: Record<string, unknown>;
  try { answer = JSON.parse(out.trim().split("\n").at(-1) ?? "null") as Record<string, unknown>; }
  catch { throw new Error(`hide browser ${args[0]} printed no JSON: ${out}`); }
  expect(status === 0, `hide browser ${args[0]} answered ${out.trim()}`).toBe(answer.ok === true);
  return answer;
}
/** A page command's own record, the `value` of its answer. */
async function acted(args: string[]): Promise<Record<string, unknown>> {
  const answer = await json(args);
  expect(answer.ok, JSON.stringify(answer.error)).toBe(true);
  return answer.value as Record<string, unknown>;
}
/** A refusal's message, what it says to do next. */
function message(answer: Record<string, unknown>): string {
  return (answer.error as { message: string }).message;
}
async function snapshot(display: string, ...options: string[]): Promise<string> {
  const { status, out } = await browserCli(["snapshot", display, ...options]);
  expect(status, out).toBe(0);
  return out;
}
/** The ref a snapshot line gives an element, `@N` or `@<tag>:N`. */
function ref(text: string, line: RegExp): string {
  const found = text.split("\n").find((row) => line.test(row));
  expect(found, `no line matches ${line} in\n${text}`).toBeDefined();
  return found!.trim().split(" ")[0]!;
}
async function openDisplay(url: string): Promise<string> {
  const stem = path.join(fixture.root, `browser-open-${++sequence}`);
  const command = `HIDE_STATE_DIR=${quote(run.env.HIDE_STATE_DIR!)} ${[HIDE_CLI, "browser", "open", url, "--wait"].map(quote).join(" ")} > ${quote(`${stem}.json`)}; printf '%s' "$?" > ${quote(`${stem}.status`)}\r`;
  await withControl(stack.daemon, async (control) => sendKeys(control, fixture.panes[0], command));
  await expect.poll(() => fs.existsSync(`${stem}.status`), { timeout: 30_000 }).toBe(true);
  const answer = JSON.parse(fs.readFileSync(`${stem}.json`, "utf8").trim().split("\n").at(-1)!) as { ok?: boolean; error?: { code?: string; page?: unknown }; value?: { view_id: string } };
  // The code and page state only: a successful answer carries the display's control URLs.
  expect(fs.readFileSync(`${stem}.status`, "utf8"), `hide browser open refused: ${answer.error?.code} ${JSON.stringify(answer.error?.page)}`).toBe("0");
  // A zero exit with no view is the shape issue 588 first failed in, as a bare TypeError; name what the answer held.
  if (!answer.value?.view_id) throw new Error(`hide browser open exited 0 without a view: ok=${answer.ok} keys=${Object.keys(answer)} value=${JSON.stringify(answer.value)} code=${answer.error?.code}`);
  return answer.value.view_id;
}
/** Reads the display's own document through the main process, outside CDP. */
async function inDisplay<T>(url: string, expression: string): Promise<T> {
  return app!.evaluate(async ({ BrowserWindow }, { url, expression }) => {
    const pages = BrowserWindow.getAllWindows()[0]!.contentView.children.flatMap((view) => {
      const contents = (view as { webContents?: Electron.WebContents }).webContents;
      return contents && !contents.isDestroyed() && contents.getURL() === url ? [contents] : [];
    });
    if (pages.length !== 1) throw new Error("Expected exactly one fixture display");
    return pages[0]!.executeJavaScript(expression) as Promise<T>;
  }, { url, expression });
}
async function start(): Promise<void> {
  const launched = await launchShell(run.env);
  app = launched.app;
  shell = launched.page;
  await fitWindow(app, { width: 1200, height: 800 });
  // The lane is up, so the page an open puts on the desk is drawn (PRD lane-desk-pair-view B2).
  await enterWorkspaceWithLane(launched.page, "fixture");
}

test.beforeAll(async () => {
  server = createServer((request, response) => {
    if (request.url === "/hung-now") { hung = true; response.writeHead(204).end(); return; }
    response.writeHead(200, { "content-type": "text/html; charset=utf-8" });
    if (request.url === "/drag") { response.end(DRAG_PAGE); return; }
    if (request.url === "/busy") { response.end(BUSY_PAGE); return; }
    if (request.url === "/hang") { response.end(HUNG_CHILD); return; }
    if (request.url === "/hung") { response.end(HUNG_PAGE.replace("</h1>", `</h1><iframe src="${origin.replace("127.0.0.1", "localhost")}/hang" width="300" height="100"></iframe>`)); return; }
    response.end(request.url?.startsWith("/child") ? CHILD : PAGE.replace("</h1>", `</h1><iframe id="child" src="${child}" width="420" height="120"></iframe>`));
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  // Another site, so the frame runs in its own renderer process.
  child = `${origin.replace("127.0.0.1", "localhost")}/child`;
});
test.afterAll(async () => {
  await new Promise<void>((resolve) => server?.close(() => resolve()));
});
test.beforeEach(async () => {
  stack = await startStack("browser-agent", { agents: false });
  fixture = stack.fixture;
  run = stack.run;
});
test.afterEach(async () => {
  await app?.close().catch(() => undefined);
  app = null;
  stack.stop();
});

test("hide browser: an agent reads and drives a page and its cross-site frame while the operator sees each action", async () => {
  await start();
  const display = await openDisplay(`${origin}/agent`);
  const views = await shownViews();
  const first = await snapshot(display);
  expect(first).toMatch(/^# Agent fixture\n# http:\/\/127\.0\.0\.1:\d+\/agent\n\n/);
  const name = ref(first, /textbox "Name"/);
  const apply = ref(first, /button "Apply"/);
  expect(first).toMatch(/# OOPIF [a-z2-9]{4} origin=http:\/\/localhost:\d+/);
  const childName = ref(first, /textbox "Child name"/);
  const send = ref(first, /button "Send"/);
  expect(childName).toMatch(/^@[a-z2-9]{4}:\d+$/);

  // Records the overlay host as the page sees it, whenever it is drawn.
  await inDisplay(`${origin}/agent`, `new MutationObserver(() => {
    const host = document.querySelector('hide-agent-overlay');
    if (host) window.overlaySeen = { parent: host.parentElement === document.documentElement, hidden: host.getAttribute('aria-hidden'), events: getComputedStyle(host).pointerEvents };
  }).observe(document.documentElement, { childList: true }); true`);
  const filled = await acted(["fill", display, name, "한글 에이전트"]);
  expect(filled.changed).toContain("한글 에이전트");
  expect(filled.next).toBe(`hide browser snapshot ${display} --diff`);
  const clicked = await acted(["click", display, apply]);
  expect(clicked.changed).toContain("applied: 한글 에이전트");
  // The operator saw the cursor: drawn over the page, hidden from assistive
  // technology, letting clicks through, and gone after the last action.
  expect(await inDisplay(`${origin}/agent`, "window.overlaySeen")).toEqual({ parent: true, hidden: "true", events: "none" });
  await expect.poll(() => inDisplay<boolean>(`${origin}/agent`, "document.querySelector('hide-agent-overlay') === null"), { timeout: 10_000 }).toBe(true);

  await json(["fill", display, childName, "inside the frame"]);
  const childClick = await acted(["click", display, send]);
  expect(childClick.changed).toContain("child: inside the frame");
  await json(["wait", display, "--text", "child: inside the frame"]);

  const diff = await snapshot(display, "--diff");
  expect(diff).toMatch(/\+.*child: inside the frame/);
  const quiet = await snapshot(display, "--diff");
  expect(quiet).toContain("# diff: no changes since previous snapshot");
  const grep = await snapshot(display, "--grep", "Apply");
  expect(grep).toContain('button "Apply"');
  expect(grep).not.toContain('textbox "Name"');
  // A ref from a frame that navigated names nothing in its new document.
  const tag = send.slice(1).split(":")[0]!;
  await json(["eval", display, "document.getElementById('child').src += '?2'"]);
  await expect.poll(async () => /# OOPIF ([a-z2-9]{4})/.exec(await snapshot(display))?.[1], { timeout: 10_000 }).not.toBe(tag);
  expect(await json(["click", display, send])).toMatchObject({ ok: false, error: { code: "ref_stale" } });

  const console_ = await browserCli(["console", display]);
  expect(console_.out).toContain("[log] agent fixture ready");
  expect(console_.out).toContain("[warning] agent fixture warning");
  const network = await browserCli(["network", display]);
  expect(network.out).toContain("headers and bodies are not available");
  expect(await json(["eval", display, "document.title"])).toMatchObject({ ok: true, value: { value: "Agent fixture" } });
  const shot = path.join(fixture.root, "agent.png");
  const captured = await acted(["screenshot", display, shot]);
  expect(fs.readFileSync(shot).subarray(1, 4).toString()).toBe("PNG");
  expect((captured.image as { width: number }).width).toBeGreaterThan(0);
  // The display stays, still the View in front, and nothing holds its
  // debugger once a command ends.
  expect(await inDisplay<string>(`${origin}/agent`, "document.title")).toBe("Agent fixture");
  expect(await shownViews()).toEqual(views);
});

test("hide browser: a dialog is reported, never answered, and holds the display until the operator answers it", async () => {
  await start();
  const display = await openDisplay(`${origin}/agent`);
  // Playwright dismisses a dialog nobody listens for; listening leaves it to
  // the test, which answers it the way the operator would.
  await expect.poll(() => app!.context().pages().some((page) => page.url() === `${origin}/agent`)).toBe(true);
  const page = app!.context().pages().find((page) => page.url() === `${origin}/agent`)!;
  const shown: Dialog[] = [];
  page.on("dialog", (dialog) => { shown.push(dialog); });
  const alert = ref(await snapshot(display, "--interactive"), /button "Alert"/);
  const clicked = await json(["click", display, alert]);
  expect(clicked).toMatchObject({ ok: true, value: { dialog: { type: "alert", message: "Hello from the fixture" } } });
  expect(shown.map((dialog) => dialog.message())).toEqual(["Hello from the fixture"]);
  const held = await json(["snapshot", display]);
  expect(held).toMatchObject({ ok: false, error: { code: "dialog_open", display } });
  expect(message(held)).toContain("operator must answer the dialog");
  await shown[0]!.accept();
  const confirm = ref(await snapshot(display), /button "Frame confirm"/);
  // A cross-origin frame's dialog holds only that frame, which a later command
  // cannot tell from a script that never yields: it is noted, not a failure.
  expect(await json(["click", display, confirm])).toMatchObject({ ok: true, value: { dialog: { type: "confirm", message: "From the frame" } } });
  expect(await snapshot(display)).toMatch(/# OOPIF unresponsive origin=http:\/\/localhost:\d+/);
  await expect.poll(() => shown.length).toBe(2);
  await shown[1]!.dismiss();
  expect(await snapshot(display)).toContain('button "Frame confirm"');
});

test("hide browser: a native HTML5 drag replays through the gateway and drops no files", async () => {
  await start();
  const url = `${origin}/drag`;
  const display = await openDisplay(url);
  const text = await snapshot(display);
  expect(await json(["drag", display, ref(text, /button "Drag me"/), ref(text, /button "Drop here"/), "--mode", "html5"])).toMatchObject({ ok: true });
  expect(await inDisplay<string>(url, "document.querySelector('output').textContent")).toBe("dropped: hello files: 0");
});

test("hide browser: a cross-origin frame that never answers is noted and the rest of the page is read", async () => {
  hung = false;
  await start();
  const display = await openDisplay(`${origin}/hung`);
  await expect.poll(() => hung, { timeout: 15_000 }).toBe(true);
  const text = await snapshot(display);
  expect(text).toContain('button "Still readable"');
  expect(text).toMatch(/# OOPIF unresponsive origin=http:\/\/localhost:\d+ - no answer in time/);
  expect(text).not.toMatch(/# OOPIF [a-z2-9]{4} /);
});

test("hide browser: a selected View of a Workspace behind another answers input and pixels at once, and nothing arrives when it comes forward", async () => {
  const other = path.join(fixture.root, "second-checkout");
  fs.mkdirSync(other, { recursive: true });
  // The second project is made without being shown, as the fixture's stays in front.
  await withControl(stack.daemon, async (control) => {
    await openProject(control, other, "second-checkout");
    await focusTab(control, fixture, fixture.tab);
  });
  await start();
  const url = `${origin}/agent`;
  const display = await openDisplay(url);
  const first = await snapshot(display);
  const name = ref(first, /textbox "Name"/);
  const apply = ref(first, /button "Apply"/);
  // Counts what the page receives, whenever it does.
  await inDisplay(url, `window.received = { clicks: 0, inputs: 0 }; document.addEventListener("click", () => window.received.clicks++, true); document.addEventListener("input", () => window.received.inputs++, true); true`);
  const received = () => inDisplay<string>(url, `JSON.stringify([window.received, document.querySelector("output").textContent])`);
  // The operator goes to another Workspace; this one's View stays its area's
  // selected View, and the host hides it behind the front one once the core's
  // snapshot names that Workspace, which is after the click returns.
  const checkoutRow = (name: string) => shell!.locator("[data-project]", { hasText: name }).locator("[data-checkout]").first();
  await (await showProjectRow(shell!, checkoutRow("second-checkout"))).click({ position: { x: 12, y: 8 } });
  const viewVisible = () => app!.evaluate(({ BrowserWindow }, address) => BrowserWindow.getAllWindows()[0]!.contentView.children.flatMap((view) => {
    const contents = (view as { webContents?: Electron.WebContents }).webContents;
    return contents && !contents.isDestroyed() && contents.getURL() === address ? [(view as Electron.View).getVisible()] : [];
  }), url);
  await expect.poll(viewVisible).toEqual([false]);

  // The hidden page is still a visible document to Chromium, so the first
  // input is answered at once: nothing times out, and nothing is left to be
  // delivered once the Workspace returns.
  expect(await inDisplay<string>(url, "document.visibilityState")).toBe("visible");
  expect(await json(["fill", display, name, "from behind"])).toMatchObject({ ok: true });
  expect(await json(["click", display, apply, "--no-verify"])).toMatchObject({ ok: true });
  const shot = path.join(fixture.root, "behind.png");
  expect(await json(["screenshot", display, shot])).toMatchObject({ ok: true });
  expect(fs.readFileSync(shot).subarray(1, 4).toString()).toBe("PNG");
  const behind = await received();
  expect(JSON.parse(behind)).toEqual([{ clicks: 1, inputs: 1 }, "applied: from behind"]);

  // No agent can bring it forward; the operator coming back does.
  await (await showProjectRow(shell!, checkoutRow("fixture"))).click({ position: { x: 12, y: 8 } });
  await expect.poll(viewVisible).toEqual([true]);
  await snapshot(display);
  await inDisplay(url, "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))");
  expect(await received()).toBe(behind);
});

test("hide browser: a press the page was too busy to answer took effect, and no release arrives later", async () => {
  await start();
  const url = `${origin}/busy`;
  const display = await openDisplay(url);
  const press = ref(await snapshot(display), /button "Press"/);
  const failed = await json(["click", display, press, "--no-verify"]);
  // The press was sent and is what held the page: it took effect, though the
  // command could not see it, so the advice is to look before repeating it.
  expect(failed).toMatchObject({ ok: false, error: { code: "page_unresponsive" } });
  expect(message(failed)).toContain("may already have taken effect");
  expect(message(failed)).toContain(`hide browser snapshot ${display} --diff`);
  const log = () => inDisplay<string[]>(url, "window.log");
  await expect.poll(async () => (await log().catch((): string[] => [])).includes("down-done"), { timeout: 30_000 }).toBe(true);
  // Once the page yields, no release or click arrives later: the command ended
  // without sending one, and its session ending delivers none.
  await inDisplay(url, "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(done, 0))))");
  expect(await log()).toEqual(["down", "down-done"]);
});

test("hide browser: a busy, hidden, file or missing display and a stale ref are refused with what to do next", async () => {
  await start();
  const display = await openDisplay(`${origin}/agent`);
  // Another debugger on the display: the gateway admits one client.
  const connected = JSON.parse((await browserCli(["connect", "--display", display])).out.trim()) as { value: { browser_ws_url: string } };
  const holder = new WebSocket(connected.value.browser_ws_url);
  await new Promise((resolve, reject) => { holder.once("open", resolve); holder.once("error", reject); });
  try {
    const targets = await new Promise<{ result: { targetInfos: { targetId: string; type: string }[] } }>((resolve) => {
      holder.once("message", (data) => resolve(JSON.parse(data.toString())));
      holder.send(JSON.stringify({ id: 1, method: "Target.getTargets" }));
    });
    const page = targets.result.targetInfos.find((target) => target.type === "page")!;
    await new Promise((resolve) => {
      holder.once("message", resolve);
      holder.send(JSON.stringify({ id: 2, method: "Target.attachToTarget", params: { targetId: page.targetId, flatten: true } }));
    });
    expect(await json(["snapshot", display])).toMatchObject({ ok: false, error: { code: "display_busy" } });
  } finally { holder.terminate(); }
  await expect.poll(async () => (await browserCli(["snapshot", display])).status, { timeout: 15_000 }).toBe(0);

  expect(await json(["click", display, "@999"])).toMatchObject({ ok: false, error: { code: "ref_stale" } });
  // A View behind another tab of its area reads, but never takes input unseen.
  const apply = ref(await snapshot(display), /button "Apply"/);
  await openDisplay(`${origin}/front`);
  const hidden = await json(["click", display, apply]);
  expect(hidden).toMatchObject({ ok: false, error: { code: "display_hidden" } });
  expect(message(hidden)).toContain("ask the operator to show it");
  expect((await json(["screenshot", display, path.join(fixture.root, "hidden.png")])).error).toMatchObject({ code: "display_hidden" });
  expect(await snapshot(display)).toContain('button "Apply"');
  // A phone's still of it is the host's own capture of the page as it is
  // (`BrowserViews.still`, a plain `capturePage()`): behind another tab it
  // still draws a picture, where the debugger's screenshot above is refused.
  const still = await app!.evaluate(async ({ BrowserWindow }, address) => {
    for (const view of BrowserWindow.getAllWindows()[0]!.contentView.children) {
      const contents = (view as { webContents?: Electron.WebContents }).webContents;
      if (!contents || contents.isDestroyed() || contents.getURL() !== address) continue;
      const image = await contents.capturePage();
      return { visible: (view as Electron.View).getVisible(), empty: image.isEmpty(), width: image.getSize().width };
    }
    return null;
  }, `${origin}/agent`);
  expect(still).toMatchObject({ visible: false, empty: false });
  expect(still!.width).toBeGreaterThan(0);
  // A checkout's HTML file is driven by the pane as a web page is (operator decision 2026-11-28).
  const checkout = path.join(fixture.root, "fixture");
  const file = path.join(checkout, "agent-file.html");
  fs.writeFileSync(file, `<!doctype html><meta charset="utf-8"><title>Local file</title><h1>Local file</h1>
<button onclick="document.querySelector('output').textContent='pressed'">Press</button><output></output>`);
  const fileDisplay = await openDisplay(pathToFileURL(file).href);
  const fileRead = await snapshot(fileDisplay);
  expect(fileRead).toContain("# Local file");
  expect((await acted(["click", fileDisplay, ref(fileRead, /button "Press"/)])).changed).toContain("pressed");
  // While the pane drives it, a script it runs cannot move the page to a file outside the checkout and read it.
  const canary = path.join(fixture.root, "private-canary.html");
  fs.writeFileSync(canary, "<title>Private</title><p>PRIVATE-FILE-CANARY</p>");
  await json(["eval", fileDisplay, `location.href = ${JSON.stringify(pathToFileURL(canary).href)}`]);
  await expect.poll(() => hostLog(run.env).some((line) => line.event === "browser.navigation_refused" && line.reason === "checkout_boundary")).toBe(true);
  const held = await snapshot(fileDisplay);
  expect(held).toContain("# Local file");
  expect(held).not.toContain("PRIVATE-FILE-CANARY");
  // A shell bound only to the checkout, not to a pane, is told who drives a file page.
  const shellEnv: NodeJS.ProcessEnv = { ...run.env };
  for (const key of ["HIDE_PANE_ID", "HIDE_CAP_REF"]) delete shellEnv[key];
  // Asynchronous, so the test's own bound ends a CLI that never answers.
  const outsidePane = await new Promise<{ failed: boolean; stdout: string }>((resolve) => {
    execFile(HIDE_CLI, ["browser", "snapshot", fileDisplay], { cwd: checkout, env: shellEnv, encoding: "utf8" }, (error, stdout) => resolve({ failed: error !== null, stdout }));
  });
  expect(outsidePane.failed, outsidePane.stdout).toBe(true);
  expect(JSON.parse(outsidePane.stdout.trim().split("\n").at(-1)!)).toMatchObject({ ok: false, error: { code: "file_page_pane_only" } });
  expect(await json(["snapshot", "browser-missing"])).toMatchObject({ ok: false, error: { code: "display_missing" } });
});

test("hide browser: a page unloaded past the live-page cap reports unloaded, and an agent's command loads it again without moving the operator's Views (PRD browser-tab-idle-unload B2, B9, B10)", async () => {
  await start();
  const live = (address: string) => app!.evaluate(({ BrowserWindow }, address) => BrowserWindow.getAllWindows()[0]!.contentView.children.flatMap((view) => {
    const contents = (view as { webContents?: Electron.WebContents }).webContents;
    return contents && !contents.isDestroyed() && contents.getURL() === address ? [(view as Electron.View).getVisible()] : [];
  }), address);
  const state = async (display: string) => {
    const { out } = await hideCli(["view", "show", display]);
    return (JSON.parse(out.trim().split("\n").at(-1)!) as { value: { view: { page: { state: string } } } }).value.view.page.state;
  };
  // Twelve pages live at once: the thirteenth shown closes the one shown least recently.
  const displays: string[] = [];
  for (let index = 1; index <= 13; index++) displays.push(await openDisplay(`${origin}/unload-${index}`));
  const [oldest, next] = [displays[0]!, displays[1]!];
  await expect.poll(() => live(`${origin}/unload-1`)).toEqual([]);
  await expect.poll(() => state(oldest)).toBe("unloaded");
  expect(await state(displays[12]!)).toBe("loaded");

  const views = await shownViews();
  const read = await snapshot(oldest);
  expect(read).toMatch(new RegExp(`^# Agent fixture\\n# ${origin.replaceAll(".", "\\.")}/unload-1\\n`));
  // Loaded again hidden, behind the page the operator sees, and nothing on the screen moved.
  expect(await live(`${origin}/unload-1`)).toEqual([false]);
  expect(await shownViews()).toEqual(views);
  await expect.poll(() => state(oldest)).toBe("loaded");
  // It is live again, so the next one shown least recently made room.
  await expect.poll(() => state(next)).toBe("unloaded");
});
