// The mobile companion on an isolated engine and a debug hided, either engine (PRD
// mobile-companion D-11; mission-127): Settings › Devices' QR window shows the
// one relay QR; an iPhone-sized touch page on the built phone app pairs with
// its code over a loopback relay, lists the agents in four groups, opens a
// detail, and its reply and quick keys reach the pane's PTY; a loopback push
// endpoint decrypts what hided sends and proves the pause switch, the viewing
// rule and the legacy phone's lack of clear replay; revoke, the phone limit, the seven-day revoke, the
// unreachable line and the empty list follow; the start sheet starts an agent
// in a checkout and in Home and keeps its text while the phone is away; and
// no code, credential or key reaches the log.
//
// Nothing here reaches the production relay or the operator's Tailscale: the
// relay is `loopback-relay.ts`, the fixture daemon runs no tailscale CLI, and
// the push endpoint is a local server only a debug hided accepts. The session
// is encrypted end to end, so what the phone was told is read in its page
// (`recordPhoneFrames`).

import { devices, expect, test, type Browser, type BrowserContext, type Page } from "@playwright/test";
import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { agentPane } from "./agent-pane";
import { startFixture, type AgentFixture } from "./engine-fixture";
import { agentIn, checkoutAt, closePane, coreLog, focusTab, loggedCount, openProject, sendKeys, tabOfPane, untilLogged, withControl } from "./daemon-actions";
import { initGithubRepository } from "./github-remote";
import { fakeGh, git, head, moveHead, writes } from "./work-prs-fixture";
import { elsewhereTab, finishUnseenTurn, sessionIn, setAgentAsking, setAgentSession, setAgentState } from "./fixture-agents";
import { claudeProjects, continueFixtureTranscript, labelMarker } from "./pane-fixture";
import { startLoopbackRelay, routeToRelay, type LoopbackRelay } from "./loopback-relay";
import { connectButton, forgetPhoneFrames, phoneFrames, phoneRow, qrName, recordPhoneFrames } from "./phone-pair";
import { startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace, screenshot, sendEvent, THIS_MACHINE } from "./wire";
import { closePhoneQr, disconnectPhone, openPhoneGroup, openPhoneQr } from "./phone-settings";
import { quietFor } from "./wait";
import { deskStore } from "./hide-bot-stack";

test.describe.configure({ timeout: 240_000 });

type Push = { authorization: string; payload: { title: string; state: "needs_you" | "done"; place: string; tag: string; device_id: string; pane_id: string; clear: string[] } };

/** A push service on loopback that decrypts RFC 8291 aes128gcm with the phone's own keys. */
async function pushService() {
  const ecdh = crypto.createECDH("prime256v1");
  ecdh.generateKeys();
  const auth = crypto.randomBytes(16);
  const received: Push[] = [];
  const decrypt = (body: Buffer) => {
    const salt = body.subarray(0, 16);
    const idLength = body[20] ?? 0;
    const serverKey = body.subarray(21, 21 + idLength);
    const record = body.subarray(21 + idLength);
    const secret = ecdh.computeSecret(serverKey);
    const info = Buffer.concat([Buffer.from("WebPush: info\0"), ecdh.getPublicKey(), serverKey]);
    const ikm = Buffer.from(crypto.hkdfSync("sha256", secret, auth, info, 32));
    const cek = Buffer.from(crypto.hkdfSync("sha256", ikm, salt, Buffer.from("Content-Encoding: aes128gcm\0"), 16));
    const nonce = Buffer.from(crypto.hkdfSync("sha256", ikm, salt, Buffer.from("Content-Encoding: nonce\0"), 12));
    const decipher = crypto.createDecipheriv("aes-128-gcm", cek, nonce);
    decipher.setAuthTag(record.subarray(record.length - 16));
    const plain = Buffer.concat([decipher.update(record.subarray(0, record.length - 16)), decipher.final()]);
    return plain.subarray(0, plain.lastIndexOf(2)).toString("utf8");
  };
  const server = http.createServer((request, response) => {
    const chunks: Buffer[] = [];
    request.on("data", (chunk: Buffer) => chunks.push(chunk));
    request.on("end", () => {
      try {
        received.push({ authorization: String(request.headers.authorization ?? ""), payload: JSON.parse(decrypt(Buffer.concat(chunks))) as Push["payload"] });
        response.writeHead(201);
      } catch {
        response.writeHead(400);
      }
      response.end();
    });
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const port = (server.address() as { port: number }).port;
  const b64 = (bytes: Buffer) => bytes.toString("base64url");
  return {
    endpoint: `http://127.0.0.1:${port}/push/phone-one`,
    p256dh: b64(ecdh.getPublicKey()),
    auth: b64(auth),
    received,
    close: () => server.close(),
  };
}

/**
 * An iPhone-sized touch page on the built phone app, whose relay is `relay`.
 * Chromium has no push service of its own here, so the page's PushManager
 * hands out the loopback endpoint's subscription and the permission answer is
 * "granted" once asked. The phone's own language is English unless a test
 * asks for another.
 */
async function phoneContext(browser: Browser, relay: LoopbackRelay, push?: { endpoint: string; p256dh: string; auth: string }, locale = "en-US"): Promise<BrowserContext> {
  const iphone = devices["iPhone 13"];
  const context = await browser.newContext({
    viewport: iphone.viewport,
    deviceScaleFactor: iphone.deviceScaleFactor,
    userAgent: iphone.userAgent,
    isMobile: true,
    hasTouch: true,
    colorScheme: "dark",
    locale,
  });
  await routeToRelay(context, relay);
  await recordPhoneFrames(context);
  if (push) {
    await context.addInitScript((subscription) => {
      const record = { subscribed: 0, unsubscribed: 0, permission: "default" as NotificationPermission };
      (window as unknown as { __push: typeof record }).__push = record;
      let current: unknown = null;
      const fake = (applicationServerKey: ArrayBuffer) => ({
        endpoint: subscription.endpoint,
        options: { applicationServerKey, userVisibleOnly: true },
        toJSON: () => ({ endpoint: subscription.endpoint, keys: { p256dh: subscription.p256dh, auth: subscription.auth } }),
        unsubscribe: async () => {
          record.unsubscribed += 1;
          current = null;
          return true;
        },
      });
      Object.defineProperty(Notification, "permission", { configurable: true, get: () => record.permission });
      Notification.requestPermission = async () => {
        record.permission = "granted";
        return "granted";
      };
      PushManager.prototype.subscribe = async function (options) {
        const key = options!.applicationServerKey as BufferSource;
        const bytes = ArrayBuffer.isView(key) ? new Uint8Array(key.buffer, key.byteOffset, key.byteLength) : new Uint8Array(key);
        record.subscribed += 1;
        current = fake(bytes.slice().buffer);
        return current as PushSubscription;
      };
      PushManager.prototype.getSubscription = async function () {
        return current as PushSubscription | null;
      };
    }, push);
  }
  return context;
}

const SESSION = "0f0e0d0c-0b0a-4000-8000-000000000001";

/** One Claude transcript record: an operator's prompt or the agent's text. */
function turn(type: "user" | "assistant", text: string, minute: number): string {
  const timestamp = `2026-09-29T${String(9 + Math.floor(minute / 60)).padStart(2, "0")}:${String(minute % 60).padStart(2, "0")}:00Z`;
  return JSON.stringify(
    type === "user"
      ? { type, sessionId: SESSION, userType: "external", promptId: `prompt-${minute}`, timestamp, message: { role: "user", content: text } }
      : { type, sessionId: SESSION, timestamp, message: { role: "assistant", content: [{ type: "text", text }] } },
  );
}

function toolOutput(text: string): string {
  return JSON.stringify({ type: "user", sessionId: SESSION, timestamp: "2026-09-29T10:05:00Z", message: { role: "user", content: [{ type: "tool_result", content: text }] } });
}

/** The fixture's titles, which the core keeps on every label it makes. */
function title(fixture: AgentFixture, pane: string): string {
  return pane === fixture.panes[0] ? "Agent one" : "Agent two";
}

/**
 * The agent writes its question to the current session before it stops, as
 * a real turn does. Replacing the session after stopping publishes an ended
 * turn on the old session first, which can already send a done notification.
 */
async function ask(fixture: AgentFixture, daemon: Daemon, pane: string, question: string): Promise<void> {
  await setAgentState(daemon, pane, "working");
  continueFixtureTranscript(fixture, await sessionIn(daemon, pane), { task: title(fixture, pane), reply: question, question: true });
  await setAgentAsking(daemon, pane);
}

async function work(daemon: Daemon, pane: string): Promise<void> {
  await setAgentState(daemon, pane, "working");
}

/** Settings › Devices' phone group on a fresh page. */
async function openMobileSettings(page: Page, daemon: Daemon): Promise<void> {
  // A fresh document: the same address with only a new fragment would not reload.
  await page.goto("about:blank");
  await page.goto(`${daemon.origin}/#token=${daemon.token}`);
  await expect(page.locator("[data-sidebar-overview]")).toBeVisible({ timeout: 20_000 });
  await openPhoneGroup(page);
}

/** Changes the phone pause switch on Settings > Notifications (PRD settings-left-nav B6), and returns to Devices. */
async function choosePush(page: Page, mode: "app_closed" | "always"): Promise<void> {
  await page.locator('[data-settings-tab="notifications"]').click();
  const toggle = page.locator("[data-phone-push-rest]");
  if ((await toggle.getAttribute("aria-checked")) !== String(mode === "app_closed")) await toggle.click();
  await expect(toggle).toHaveAttribute("aria-checked", String(mode === "app_closed"));
  await page.locator('[data-settings-tab="devices"]').click();
  await expect(page.locator('[data-mobile-tab="true"]')).toBeVisible();
}

/** The push mode Settings > Notifications shows, read there before returning to Devices. */
async function expectPush(page: Page, rest: boolean): Promise<void> {
  await page.locator('[data-settings-tab="notifications"]').click();
  await expect(page.locator("[data-phone-push-rest]")).toHaveAttribute("aria-checked", String(rest));
  await page.locator('[data-settings-tab="devices"]').click();
  await expect(page.locator('[data-mobile-tab="true"]')).toBeVisible();
}

/** The relay QR's `#pair=...` fragment, opened on the loopback relay's copy of the app's origin. */
function pairingUrl(address: string, relay: LoopbackRelay): string {
  expect(address.startsWith("https://app.withhide.dev/#pair=")).toBe(true);
  return `${relay.origin}/${new URL(address).hash}`;
}

/** Opens the QR window from Add device › Phone, the one action that makes a pairing code (B58), and reads the address it shows. */
async function shownPairingUrl(page: Page, relay: LoopbackRelay): Promise<string> {
  return pairingUrl(await openPhoneQr(page), relay);
}

type Listed = { kind: string; pane_id?: string; read?: boolean; children?: Listed[]; more_children?: Listed[] };

/** Whether a top row, or a child under it, is the pane. */
function lists(row: Listed, pane: string): boolean {
  return row.pane_id === pane || [...(row.children ?? []), ...(row.more_children ?? [])].some((child) => lists(child, pane));
}

/** The row of the pane, at the top or under its parent. */
function rowIn(rows: Listed[], pane: string): Listed | null {
  for (const row of rows) {
    if (row.pane_id === pane) return row;
    const child = rowIn([...(row.children ?? []), ...(row.more_children ?? [])], pane);
    if (child) return child;
  }
  return null;
}

type AgentsFrame = { type?: string; groups?: { group: string; rows: Listed[]; more?: Listed[] }[] };

/** The phone's last `agents` frame. */
function lastAgents(frames: string[]): AgentsFrame | null {
  for (let index = frames.length - 1; index >= 0; index -= 1) {
    const frame = JSON.parse(frames[index] ?? "{}") as AgentsFrame;
    if (frame.type === "agents") return frame;
  }
  return null;
}

/** The group the phone was last told a pane is in, from its own `agents` frames. */
function groupOf(frames: string[], pane: string): string | null {
  return lastAgents(frames)?.groups?.find((group) => [...group.rows, ...(group.more ?? [])].some((row) => lists(row, pane)))?.group ?? null;
}

/** Whether the phone was last told the pane's ask is one the operator read. */
function readOf(frames: string[], pane: string): boolean | null {
  for (const group of lastAgents(frames)?.groups ?? []) {
    const row = rowIn([...group.rows, ...(group.more ?? [])], pane);
    if (row) return row.read === true;
  }
  return null;
}

/** No push arrived past the first `count`. */
function noPushBeyond(received: Push[], count: number): void {
  expect(received).toHaveLength(count);
}

test("Settings > Mobile to a paired phone: list, detail, reply, quick keys, push rules and revoke", async ({ browser, page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const fixture = await startFixture();
  const relay = await startLoopbackRelay();
  const push = await pushService();
  let daemon: Daemon | null = null;
  const contexts: BrowserContext[] = [];
  try {
    daemon = await startHided(fixture, "mobile", undefined, relay.env);
    const [one, two] = fixture.panes;
    // The engine's clients look here while a turn ends, so it ends unseen.
    const elsewhere = await elsewhereTab(fixture, daemon);
    const finish = (pane: string) => finishUnseenTurn(fixture, daemon!, pane, elsewhere);

    // B1: nothing to turn on, no code and no relay until the QR window; push rests while the computer is in use by default.
    await openMobileSettings(page, daemon);
    await expect(page.locator('[data-mobile-tab="true"]').getByRole("switch")).toHaveCount(0);
    await expect(page.locator("[data-mobile-pairing], [data-mobile-qr]")).toHaveCount(0);
    await expect(page.locator("[data-phone-push-rest]")).toHaveCount(0);
    await expectPush(page, true);
    expect(relay.rooms()).toBe(0);

    // B58: the QR window brings the relay up and shows the one relay QR with its countdown.
    const firstUrl = await shownPairingUrl(page, relay);
    expect(relay.rooms()).toBe(1);
    // The QR is the phone app's address with the code (`pairingUrl`), with no address line under it (Doop ④).
    await expect(page.locator("[data-mobile-url]")).toHaveCount(0);
    await expect(page.locator("[data-mobile-countdown]")).toHaveText(/Expires in [45]:\d\d · Works once/);
    await screenshot(page, "mobile-settings-qr");

    // B10, B58: closing the QR window takes the code out of the page, and opening it again makes a new one that voids the one before it.
    await closePhoneQr(page);
    await expect(page.locator("[data-mobile-qr]")).toHaveCount(0);
    const pairUrl = await shownPairingUrl(page, relay);
    expect(pairUrl).not.toBe(firstUrl);
    const stale = await (await phoneContext(browser, relay, undefined, "ko-KR")).newPage();
    contexts.push(stale.context());
    await stale.goto(firstUrl);
    await connectButton(stale).tap();
    await expect(stale.locator('[data-phone-guidance="code_expired"]')).toHaveText("코드가 만료됐어요. Mac에서 QR을 다시 여세요.", { timeout: 20_000 });

    // Agent states before the phone opens, another tab shown so one's ask is not read on look: one asks, two works.
    await withControl(daemon, (control) => focusTab(control, fixture, elsewhere));
    await ask(fixture, daemon!, one, "배포 전에 테스트를 다시 돌릴까요?");
    await work(daemon!, two);

    // B11: the QR opens the pairing page; Connect lands on the list and the Mac lists the phone.
    const phoneContextOne = await phoneContext(browser, relay, push);
    contexts.push(phoneContextOne);
    const phone = await phoneContextOne.newPage();
    const macName = qrName((await page.locator("[data-mobile-qr]").getAttribute("data-mobile-qr"))!);
    await phone.goto(pairUrl);
    await expect(phone.getByRole("heading", { name: macName, exact: true })).toBeVisible();
    await expect(phone.getByText("QR expires in 5 minutes. Reopen it on your device if it expires.")).toBeVisible();
    await screenshot(phone, "mobile-phone-pair");
    await connectButton(phone).tap();
    await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible({ timeout: 20_000 });
    await expect(phone.locator('[data-phone-install-hint="true"]')).toBeVisible();
    await expect(page.locator("[data-mobile-phones]")).toHaveAttribute("data-mobile-phones", "1");
    await expect(page.locator("[data-mobile-phone-row] [data-device-status]")).toHaveText("●connected");
    // The spent code is gone with the window it closed; the next phone opens it again (B58).
    await expect(page.locator("[data-mobile-pair-dialog]")).toHaveCount(0);
    await expect(page.locator("[data-mobile-qr]")).toHaveCount(0);
    // B10: the code that paired is spent.
    const again = await (await phoneContext(browser, relay)).newPage();
    contexts.push(again.context());
    await again.goto(pairUrl);
    await connectButton(again).tap();
    await expect(again.locator('[data-phone-guidance="code_expired"]')).toBeVisible({ timeout: 20_000 });
    // Neither the code nor the credential is in the page address: the page keeps the computer, and its address names its room.
    expect(new URL(phone.url()).hash).toBe("");

    // B19, B20: the header and the four groups in order, each row's request line.
    // The header names the computer, without the `.local` a macOS network name ends with (`headName`).
    await expect(phone.locator("[data-phone-host-picker]")).toContainText(macName.replace(/\.local$/i, ""));
    await expect(phone.locator('[data-phone-group="needs_you"]').locator(`[data-phone-agent$="|${one}"]`)).toBeVisible({ timeout: 20_000 });
    // The row's press lies behind its content (Doop 01), so its line is read from the row itself.
    await expect(phone.locator(`[data-phone-row$="|${one}"] [data-phone-line]`)).toHaveText("배포 전에 테스트를 다시 돌릴까요?");
    // mission-131: the row is the desktop's row part at the phone's size: the agent's logo beside its mark, a touch target tall,
    // its title in the phone's title size.
    const body = phone.locator(`[data-phone-row$="|${one}"] [data-session-row-body="phone"]`);
    await expect(body.locator("[data-agent-mark]")).toBeVisible();
    expect((await body.boundingBox())!.height).toBeGreaterThanOrEqual(44);
    expect(await body.locator("[data-session-row-head]").evaluate((head) => {
      const probe = Object.assign(document.createElement("span"), { className: "text-title" });
      document.body.append(probe);
      const title = getComputedStyle(probe).fontSize;
      probe.remove();
      return getComputedStyle(head).fontSize === title;
    })).toBe(true);
    await expect(phone.locator("[data-phone-group] h2").first()).toContainText("Needs You");
    // 작업 중 stands under 내 차례 in the 에이전트 tab's one list (mission-135).
    await expect(phone.locator('[data-phone-group="working"]').locator(`[data-phone-agent$="|${two}"]`)).toBeVisible();
    // B21: live; two asks and joins one under Needs You without a reload.
    await ask(fixture, daemon!, two, "어느 브랜치에 올릴까요?");
    await expect(phone.locator('[data-phone-group="needs_you"] [data-phone-group-count]')).toHaveText("2", { timeout: 20_000 });
    // B41: an idle list sends nothing; the phone hears only changes.
    const agentFrames = async () => (await phoneFrames(phone)).filter((frame) => frame.includes('"type":"agents"')).length;
    const idleStart = await agentFrames();
    await quietFor(page, 3_000, "an idle phone list is sent no agents frame");
    expect((await agentFrames()) - idleStart).toBeLessThanOrEqual(1);
    await screenshot(phone, "mobile-phone-list");

    // The agent's conversation: the pane reports one's Claude session, whose
    // transcript holds 70 turns with tool output and injected context among them.
    const transcript = path.join(claudeProjects(fixture), "e2e", `${SESSION}.jsonl`);
    fs.mkdirSync(path.dirname(transcript), { recursive: true });
    const turns = Array.from({ length: 70 }, (_, index) => turn(index % 2 === 0 ? "user" : "assistant", `turn ${String(index).padStart(2, "0")}`, index));
    // The first request carries what the fixture provider answers, so the
    // session keeps the agent's title.
    turns[0] = turn("user", `turn 00 ${labelMarker({ task: "Agent one" })}`, 0);
    turns[69] = turn("assistant", "turn 69 **굵게**\n\n- 항목 하나\n- 항목 둘\n\n```\ncode line\n```", 69);
    turns.splice(66, 0, toolOutput("SECRET-TOOL-OUTPUT"), turn("user", "<system-reminder>INJECTED-CONTEXT</system-reminder>", 66));
    fs.writeFileSync(transcript, `${turns.join("\n")}\n`);
    await setAgentSession(fixture, daemon, one, SESSION);

    // B24: the detail shows the head and the agent's newest 30 messages, newest at the bottom.
    const history = [...Array.from({ length: 260 }, (_, index) => `line ${String(index + 1).padStart(3, "0")}`), `wide ${"w".repeat(300)}`].join("\n");
    await withControl(daemon, async (control) => sendKeys(control, one, `${history}\n`));
    await (await phoneRow(phone, one)).tap();
    const detail = phone.locator("[data-phone-detail]");
    await expect(detail).toHaveAttribute("data-phone-detail", new RegExp(`\\|${one}$`));
    await expect(detail).toContainText("Agent one");
    const conversation = phone.locator("[data-phone-conversation]");
    // The desktop's conversation (`ThreadView`) draws the rows near its viewport, in its own scroll box.
    const scroller = conversation.locator("[data-desk-thread-conversation]");
    const said = conversation.locator('[data-desk-thread-line="user"], [data-desk-thread-line="agent"]');
    await expect(conversation).toHaveAttribute("data-phone-conversation", "30", { timeout: 20_000 });
    await expect(said.last()).toContainText("turn 69");
    await expect(conversation).not.toContainText("turn 39");
    // The agent's Markdown is drawn, not shown as marks.
    const newest = said.last();
    await expect(newest).toContainText("굵게");
    await expect(newest).toContainText("항목 둘");
    await expect(newest).toContainText("code line");
    await expect(newest).not.toContainText("**");
    // Pulling to the top brings the older pages, down to the first turn: the reader's own pull at the top, as a finger's or a
    // wheel's (the conversation keeps the place it holds through its own scrolls).
    const pull = () => scroller.evaluate((element) => {
      element.dispatchEvent(new WheelEvent("wheel", { deltaY: -400, bubbles: true }));
      element.scrollTop = 0;
    });
    await pull();
    await expect(conversation).toHaveAttribute("data-phone-conversation", "60", { timeout: 20_000 });
    await pull();
    await expect(conversation).toHaveAttribute("data-phone-conversation", "70", { timeout: 20_000 });
    await expect(phone.locator("[data-phone-older]")).toHaveCount(0);
    await expect.poll(async () => { await pull(); return said.first().textContent(); }).toContain("turn 00");
    // What the agent writes next arrives on its own, and a reader at the end is taken to it.
    await scroller.evaluate((element) => {
      element.scrollTop = element.scrollHeight;
    });
    fs.appendFileSync(transcript, `${turn("assistant", "turn 70 arrived", 70)}\n`);
    await expect(said.last()).toContainText("turn 70 arrived", { timeout: 20_000 });
    // Tool output and injected context never leave the Mac.
    expect((await phoneFrames(phone)).some((frame) => frame.includes("SECRET-TOOL-OUTPUT") || frame.includes("INJECTED-CONTEXT"))).toBe(false);
    expect(await scroller.evaluate((element) => element.scrollWidth - element.clientWidth)).toBeLessThanOrEqual(0);
    await scroller.evaluate((element) => {
      element.scrollTop = element.scrollHeight;
    });
    await screenshot(phone, "mobile-phone-conversation");

    // Terminal: the pane's recent rows.
    await phone.locator('[data-phone-view="terminal"]').tap();
    const rows = phone.locator('[aria-label="Recent terminal output"]');
    await expect(rows).toContainText("line 260", { timeout: 20_000 });
    await expect(rows).not.toContainText("line 001");
    const scrollback = phone.locator("[data-phone-scrollback]");
    expect(await scrollback.evaluate((element) => element.scrollHeight - element.scrollTop - element.clientHeight)).toBeLessThan(48);
    // B24: a line wider than the desktop pane comes as one line, which wraps at the phone's width
    // rather than at the pane's; nothing scrolls sideways.
    await expect(rows.locator("span", { hasText: `wide ${"w".repeat(300)}` }).first()).toBeVisible();
    expect(await scrollback.evaluate((element) => element.scrollWidth - element.clientWidth)).toBeLessThanOrEqual(0);
    expect(await phone.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)).toBeLessThanOrEqual(0);
    // B25: pulling to the top brings the older rows, up to what the pane holds.
    await expect(phone.getByText("Pull up to load more")).toBeVisible();
    await scrollback.evaluate((element) => {
      element.scrollTop = 0;
    });
    await expect(rows).toContainText("line 001", { timeout: 20_000 });
    await expect(scrollback).toHaveAttribute("data-phone-scrollback", "400");
    await expect(phone.getByText("Pull up to load more")).toHaveCount(0);
    await expect(rows).toContainText("fixture %");
    for (const name of ["Enter", "Escape", "Up arrow", "Down arrow", "Ctrl-C"]) await expect(phone.getByRole("button", { name, exact: true })).toBeVisible();
    // B38: fingers fit every control.
    for (const control of [phone.locator('[data-phone-key="enter"]'), phone.locator('[data-phone-send="true"]'), phone.locator('[data-phone-reply="true"]')]) {
      const box = await control.boundingBox();
      expect(box?.height ?? 0).toBeGreaterThanOrEqual(44);
    }

    // B26: an empty reply cannot be sent; a reply lands with Enter and the field clears.
    await expect(phone.locator('[data-phone-send="true"]')).toBeDisabled();
    await phone.locator('[data-phone-reply="true"]').fill("yes please");
    await phone.locator('[data-phone-send="true"]').tap();
    await expect(phone.locator('[data-phone-reply="true"]')).toHaveValue("", { timeout: 20_000 });
    await expect.poll(() => (fs.existsSync(fixture.inputLogs[0]) ? fs.readFileSync(fixture.inputLogs[0], "utf8") : "")).toMatch(/yes please[\r\n]/);
    // B27: exactly once.
    expect(fs.readFileSync(fixture.inputLogs[0], "utf8").split("yes please").length - 1).toBe(1);
    // B25: the echoed reply reaches the scrollback on its own.
    await expect(phone.locator('[aria-label="Recent terminal output"]')).toContainText("yes please", { timeout: 20_000 });
    // B26: one key each.
    const logLength = fs.readFileSync(fixture.inputLogs[0], "utf8").length;
    await phone.locator('[data-phone-key="escape"]').tap();
    await expect.poll(() => fs.readFileSync(fixture.inputLogs[0], "utf8").slice(logLength)).toBe("\u001b");
    await phone.locator('[data-phone-key="up"]').tap();
    // Up is CSI A, or SS3 A in the application cursor mode a TUI may set.
    await expect.poll(() => ["\u001b\u001b[A", "\u001b\u001bOA"].includes(fs.readFileSync(fixture.inputLogs[0], "utf8").slice(logLength))).toBe(true);
    // B27: a reply past one phone message is named before it is sent.
    await phone.locator('[data-phone-reply="true"]').fill("x".repeat(17_000));
    await expect(phone.locator('[data-phone-input-error="true"]')).toContainText("too long to send at once");
    await expect(phone.locator('[data-phone-send="true"]')).toBeDisabled();
    await phone.locator('[data-phone-reply="true"]').fill("");
    await scrollback.evaluate((element) => {
      element.scrollTop = element.scrollHeight;
    });
    await screenshot(phone, "mobile-phone-detail");

    // The phone owns receiving: turning its switch on registers the subscription.
    await choosePush(page, "always");
    await phone.locator('[data-phone-back="true"]').tap(); await phone.locator('[data-phone-settings-open]').tap();
    const enable = phone.getByRole("switch", { name: "Receive notifications", exact: true });
    await expect(enable).toBeVisible({ timeout: 20_000 });
    await enable.tap();
    await expect(enable).toHaveAttribute("aria-checked", "true", { timeout: 20_000 }); await phone.locator('[data-phone-back="settings"]').tap();
    await expect(page.locator("[data-mobile-phone-row] [data-device-line]")).toHaveText("Receiving notifications");

    // B31, B33 (always): two finishes, then asks; a finish is never pushed (2026-11-11), so the one push is the question.
    await finish(two); await ask(fixture, daemon!, two, "배포할까요?");
    await expect.poll(() => push.received.length, { timeout: 20_000 }).toBe(1);
    const asked = push.received[0]!;
    expect(asked.payload.title).toBe("Agent two");
    expect(asked.payload.state).toBe("needs_you");
    expect(asked.payload.tag).toBe(`${asked.payload.device_id}|${two}`);
    expect(asked.payload.pane_id).toBe(two);
    expect(JSON.stringify(asked.payload)).not.toContain("fixture %");
    expect(asked.authorization).toMatch(/^vapid t=[\w-]+\.[\w-]+\.[\w-]+, k=[\w-]+$/);

    // B33: while the phone views one, its ask is read as under the desktop's focus: listed read, never announced, resting.
    await (await phoneRow(phone, one)).tap();
    await expect(detail).toBeVisible();
    await work(daemon!, one);
    await expect.poll(async () => groupOf(await phoneFrames(phone), one)).toBe("working");
    await ask(fixture, daemon!, one, "정말 배포할까요?");
    await expect.poll(async () => groupOf(await phoneFrames(phone), one)).toBe("seen");
    // The ask is listed read, so the daemon raises no notice and logs no decision: the read row is the state to wait for.
    await expect.poll(async () => readOf(await phoneFrames(phone), one)).toBe(true);
    noPushBeyond(push.received, 1);
    await phone.locator('[data-phone-back="true"]').tap();

    // A browser tab reports no system activity and cannot replace desktop notices,
    // so the pause switch still sends here. Reading two ends its notice (B34).
    await choosePush(page, "app_closed");
    await work(daemon!, two);
    await expect.poll(async () => groupOf(await phoneFrames(phone), two)).toBe("working");
    await ask(fixture, daemon!, two, "브라우저가 열려 있을 때");
    await expect.poll(() => push.received.length, { timeout: 20_000 }).toBe(2); // wait-ok: the browser-open question reaches the phone push endpoint
    await expect.poll(async () => groupOf(await phoneFrames(phone), two)).toBe("needs_you");
    await page.keyboard.press("Escape");
    await expect(page.locator('[data-mobile-tab="true"]')).toHaveCount(0);
    const withdrawal = { kind: "notice.withdrawn", phone: true };
    const withdrawals = loggedCount(daemon, withdrawal);
    await page.locator(`nav[data-sidebar] [data-project] [data-agent-open="${two}"]`).click();
    await expect.poll(async () => readOf(await phoneFrames(phone), two), { timeout: 20_000 }).toBe(true);
    await expect.poll(async () => groupOf(await phoneFrames(phone), two)).toBe("seen"); // a read ask leaves Needs You (operator decision 2026-11-23)
    await untilLogged(daemon, withdrawal, withdrawals + 1, "the earlier phone notice withdrawal");
    await page.close();
    await work(daemon!, one);
    await expect.poll(async () => groupOf(await phoneFrames(phone), one)).toBe("working");
    await ask(fixture, daemon!, one, "데스크톱이 닫혔을 때");
    await expect.poll(() => push.received.length, { timeout: 20_000 }).toBe(3);
    const closed = push.received[2]!;
    expect(closed.payload.title).toBe("Agent one");
    expect(closed.payload.state).toBe("needs_you");
    // This web receiver registers without notice_state. A later push carries no earlier clear.
    expect(closed.payload.clear).toEqual([]);
    expect(closed.payload).not.toHaveProperty("notice_state");

    // B28: the pane closes under an open detail; the reply bar goes inert.
    await (await phoneRow(phone, two)).tap();
    await phone.locator('[data-phone-view="terminal"]').tap();
    await expect(phone.locator("[data-phone-scrollback]")).toBeVisible({ timeout: 20_000 });
    await withControl(daemon, (control) => closePane(control, two));
    await expect(phone.locator('[data-phone-rows-state="gone"]')).toHaveText("This pane is no longer open.", { timeout: 20_000 });
    await expect(phone.locator('[data-phone-reply="true"]')).toBeDisabled();
    await screenshot(phone, "mobile-phone-gone");
    await phone.locator('[data-phone-back="true"]').tap();

    // B15, B36: revoke from the Mac closes the phone at once and drops its subscription.
    const desk = await page.context().newPage();
    await openMobileSettings(desk, daemon);
    await disconnectPhone(desk);
    await expect(desk.locator("[data-mobile-phone]")).toHaveCount(0);
    await expect(phone.locator('[data-phone-guidance="revoked"]')).toHaveText("This phone's connection was revoked. Reopen the QR code on your Mac.", { timeout: 20_000 });
    await expect.poll(() => phone.evaluate(() => (window as unknown as { __push: { unsubscribed: number } }).__push.unsubscribed)).toBe(1);
    const phones = JSON.parse(fs.readFileSync(path.join(daemon.stateDir, "phones.json"), "utf8")) as { phones: unknown[] };
    expect(phones.phones).toHaveLength(0);
    await screenshot(phone, "mobile-phone-revoked");

    // With no phone left and no QR window open, the relay link goes.
    await expect.poll(() => relay.rooms(), { timeout: 20_000 }).toBe(0);

    // B40: each kind is its own record, and no secret reaches the log.
    const log = coreLog(daemon);
    for (const component of ["mobile_pairing", "mobile_phone", "mobile_push"]) expect(log).toContain(`"component":"${component}"`);
    const code = new URLSearchParams(pairUrl.slice(pairUrl.indexOf("#") + 1)).get("pair") ?? "";
    const paired = (await phoneFrames(phone)).map((frame) => JSON.parse(frame) as { type?: string; credential?: string }).find((frame) => frame.type === "paired");
    const credential = paired?.credential ?? "";
    expect(credential).not.toBe("");
    for (const secret of [code, JSON.parse(Buffer.from(code, "base64url").toString("utf8")).code as string, credential, push.p256dh, push.auth]) {
      if (secret) expect(log).not.toContain(secret);
    }
  } finally {
    for (const context of contexts) await context.close();
    push.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});

// The phone uses the real daemon and its computer's push worker; components cannot observe worker lookup and cleanup.
test("a phone retries failed notification cleanup and can receive again", async ({ browser, page }) => {
  const fixture = await startFixture({ agents: false });
  const relay = await startLoopbackRelay();
  const push = await pushService();
  let daemon: Daemon | null = null;
  let context: BrowserContext | null = null;
  try {
    daemon = await startHided(fixture, "mobile-receiving", undefined, relay.env);
    await openMobileSettings(page, daemon);
    context = await phoneContext(browser, relay, push);
    const phone = await context.newPage();
    await phone.goto(await shownPairingUrl(page, relay));
    await connectButton(phone).tap();
    await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible();
    await phone.locator('[data-phone-settings-open]').tap();
    const receive = phone.getByRole("switch", { name: "Receive notifications", exact: true });
    await receive.tap();
    await expect(receive).toHaveAttribute("aria-checked", "true");
    await phone.evaluate(() => {
      const get = navigator.serviceWorker.getRegistration.bind(navigator.serviceWorker);
      let fail = true;
      navigator.serviceWorker.getRegistration = async (scope) => {
        if (fail) { fail = false; throw new Error("fixture_worker_lookup"); }
        return get(scope);
      };
    });
    await receive.tap();
    await expect(phone.locator('[data-phone-notifications="failed"] [role="alert"]')).toContainText("Try again");
    await receive.tap();
    await expect(phone.locator('[data-phone-notifications="off"]')).toBeVisible();
    await expect.poll(() => phone.evaluate(() => (window as unknown as { __push: { unsubscribed: number } }).__push.unsubscribed)).toBe(1);
    await receive.tap();
    await expect(receive).toHaveAttribute("aria-checked", "true");
    await expect.poll(() => phone.evaluate(() => (window as unknown as { __push: { subscribed: number } }).__push.subscribed)).toBe(2);
  } finally {
    await context?.close(); push.close(); daemon?.stop(); fixture.stop(); await relay.stop();
  }
});

test("the phone caches group and row status words in the desktop language", async ({ browser, page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const fixture = await startFixture({ agents: false });
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  let context: BrowserContext | null = null;
  try {
    daemon = await startHided(fixture, "mobile-language", undefined, relay.env);
    await openMobileSettings(page, daemon);
    await choosePush(page, "app_closed");
    context = await phoneContext(browser, relay);
    const phone = await context.newPage();
    await phone.goto(await shownPairingUrl(page, relay));
    await connectButton(phone).tap();
    // The 에이전트 tab's empty line (mission-135): one list, no agent running.
    await expect(phone.locator('[data-phone-empty="agents"]')).toHaveText("No agents are running", { timeout: 20_000 });

    // The core's explicit language reaches the phone and gives way to the phone's own once unset.
    await page.locator('[data-settings-tab="general"]').click();
    await page.locator("[data-interface-language]").click();
    await page.locator('[data-language-option="ko"]').click();
    await expect(phone.locator("[data-phone-empty]")).toHaveText("실행 중인 에이전트가 없어요", { timeout: 20_000 });
    await expect(phone.locator("html")).toHaveAttribute("lang", "ko");
    // Group and row status words stay cached for notifications while the app is closed.
    await expect
      .poll(() =>
        phone.evaluate(async () => {
          const room = new URLSearchParams(location.search).get("host");
          const hit = await (await caches.open("hide-phone-words")).match(`/push/${room}/words.json`);
          return hit ? ((await hit.json()) as unknown) : null;
        }),
      )
      .toEqual({
        needs_you: "내 차례",
        done: "읽을 것",
        observer_unconfirmed: "관찰자가 경고를 확인하지 않았어요",
        letter_undelivered: "편지가 전달되지 않았어요",
        phone_paired: "새 폰이 연결됐어요",
        notice_batch_title: "내 차례 {{count}}건",
        notice_batch_body: "{{first}} 외 {{rest}}건",
        status_question: "확인할 것",
        status_approval: "승인",
        status_error: "막힘",
        status_working: "작업 중",
        status_done: "끝남",
        status_idle: "쉬는 중",
        status_look: "볼 것",
        status_unknown: "상태 모름",
        status_waiting: "대기",
        status_stopped: "멈춤",
        status_unfinished: "일 남음",
        subject_child_unanswered: "답하지 않고 멈춤 · {{child}} 질문 · 열어서 답하게 하기",
        subject_child_unanswered_here: "답하지 않고 멈춤 · {{child}} 질문 · 열어서 답하기",
        subject_human_turn: "사람 차례",
        subject_human_turn_auth: "인증",
        subject_human_turn_install: "설치 확인",
        subject_human_turn_permission: "허용",
        subject_input_unconfirmed_brief: "브리프 확인 안 됨",
        subject_input_unconfirmed_letter: "편지 확인 안 됨",
        subject_input_unconfirmed_brief_held: "브리프 못 받음",
        subject_input_unconfirmed_letter_held: "편지 못 받음",
        subject_mission_attention: "확인 필요",
        subject_mission_attention_close_refused: "작업은 끝남 · 확인 기록 빠짐",
        subject_mission_attention_conductor_failed: "Conductor가 실패로 기록함",
        subject_mission_attention_merged_unproven: "PR 머지됨, 통과 안 된 완료 기준이 있음",
        subject_mission_attention_pr_closed: "PR 머지 없이 닫힘",
        subject_mission_attention_unplanned_pr: "계획에 없던 PR",
        subject_mission_attention_wake_refused: "PR 일로 일꾼을 깨우지 못함",
        subject_mission_attention_worker_ended: "일꾼이 일을 남기고 끝남",
        subject_mission_decision: "판단",
        subject_plan_review: "작업 단계 검토 · {{count}}단계",
        subject_screen_another_account: "다른 계정 세션이라 멈췄어요",
        subject_screen_folder_trust: "이 폴더를 믿을지 묻고 있어요",
        subject_screen_refused_send: "보낸 말이 거부됐어요",
        subject_screen_sign_in: "로그인을 기다려요",
        subject_screen_usage_limit: "사용 한도에 닿았어요",
      });
    await page.locator("[data-interface-language]").click();
    await page.locator('[data-language-option="system"]').click();
    await expect(phone.locator("[data-phone-empty]")).toHaveText("No agents are running", { timeout: 20_000 });
    await expect(phone.locator("html")).toHaveAttribute("lang", "en");
  } finally {
    await context?.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});

test("an empty list, the unreachable line, the phone limit and the seven-day revoke", async ({ browser, page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const fixture = await startFixture({ agents: false });
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  const contexts: BrowserContext[] = [];
  try {
    daemon = await startHided(fixture, "mobile-limits", undefined, relay.env);
    await openMobileSettings(page, daemon);
    await choosePush(page, "app_closed");
    const phoneContextA = await phoneContext(browser, relay);
    contexts.push(phoneContextA);
    const phone = await phoneContextA.newPage();
    await phone.goto(await shownPairingUrl(page, relay));
    await connectButton(phone).tap();

    // B22: no agents, one line on the 에이전트 tab's list (mission-135).
    await expect(phone.locator('[data-phone-empty="agents"]')).toHaveText("No agents are running", { timeout: 20_000 });
    await screenshot(phone, "mobile-phone-empty");
    // B38: the phone's own light or dark setting decides the theme.
    await expect(phone.locator("html")).toHaveClass(/dark/);
    await phone.emulateMedia({ colorScheme: "light" });
    await expect(phone.locator("html")).not.toHaveClass(/dark/);
    await screenshot(phone, "mobile-phone-empty-light");
    await phone.emulateMedia({ colorScheme: "dark" });

    // B23, B8: the daemon goes away; the list dims under the unreachable line,
    // and the phone comes back on its own with the same credential.
    daemon = await daemon.restart(async () => {
      await expect(phone.locator('[data-phone-unreachable="true"]')).toContainText("has Hide turned off or is asleep · Retrying", { timeout: 20_000 });
      await screenshot(phone, "mobile-phone-unreachable");
    });
    await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible({ timeout: 30_000 });
    await expect(phone.locator('[data-phone-unreachable="true"]')).toHaveCount(0);

    // A Mac gone to sleep: hided stops answering and the phone's socket stays open. The phone asks
    // after 20 s of silence, hears nothing for 10 s, and shows the same line (30 s at most), then
    // connects again by itself once hided runs. Windows has no SIGSTOP and no mobile daemon (#315).
    if (process.platform !== "win32") {
      process.kill(daemon.pid, "SIGSTOP");
      try {
        await expect(phone.locator('[data-phone-unreachable="true"]')).toContainText("has Hide turned off or is asleep · Retrying", { timeout: 45_000 });
        await expect(phone.locator('[data-phone-connected="false"]')).toBeVisible();
        await screenshot(phone, "mobile-phone-silent-hided");
      } finally {
        process.kill(daemon.pid, "SIGCONT");
      }
      await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible({ timeout: 45_000 });
      await expect(phone.locator('[data-phone-unreachable="true"]')).toHaveCount(0);
    }

    // B23: opened with no network, the cached shell shows the same line instead of a blank page.
    await phone.reload();
    await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible({ timeout: 20_000 });
    await phoneContextA.setOffline(true);
    await phone.reload();
    await expect(phone.locator('[data-phone-unreachable="true"]')).toBeVisible({ timeout: 20_000 });
    await phoneContextA.setOffline(false);
    await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible({ timeout: 30_000 });

    // B29: the push mode survived the restart.
    await openMobileSettings(page, daemon);
    await expectPush(page, true);

    // B14: three more phones on record make four; a fifth is refused with the reason. They paired with the relay's QR
    // (`origin`), which every current phone did; a phone an older build paired through Tailscale counts toward no limit.
    const record = (id: string, lastSeen: number) => ({
      origin: "relay",
      id,
      name: `폰 ${id}`,
      credential_sha256: crypto.createHash("sha256").update(id).digest("hex"),
      paired_at_ms: lastSeen,
      last_seen_ms: lastSeen,
      notifications: "unasked",
      push: null,
    });
    daemon = await daemon.restart((stateDir) => {
      const file = path.join(stateDir, "phones.json");
      const current = JSON.parse(fs.readFileSync(file, "utf8")) as { phones: unknown[] };
      current.phones.push(record("b", Date.now()), record("c", Date.now()), record("d", Date.now()));
      fs.writeFileSync(file, JSON.stringify(current));
    });
    await openMobileSettings(page, daemon);
    await expect(page.locator("[data-mobile-phones]")).toHaveAttribute("data-mobile-phones", "4", { timeout: 20_000 });
    const fifth = await (await phoneContext(browser, relay)).newPage();
    contexts.push(fifth.context());
    await fifth.goto(await shownPairingUrl(page, relay));
    await connectButton(fifth).tap();
    await expect(fifth.locator('[data-phone-guidance="phone_limit"]')).toHaveText("You can connect up to 4 phones. Disconnect one in Settings > Devices on your Mac.", { timeout: 20_000 });
    await screenshot(page, "mobile-settings-ready");

    // B16: a phone away for eight days is revoked at start and told so when it opens.
    await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible({ timeout: 30_000 });
    const phoneId = (JSON.parse(fs.readFileSync(path.join(daemon.stateDir, "phones.json"), "utf8")) as { phones: { id: string; name: string }[] }).phones.find((entry) => !["b", "c", "d"].includes(entry.id))?.id;
    expect(phoneId).toBeTruthy();
    await phoneContextA.setOffline(true);
    daemon = await daemon.restart((stateDir) => {
      const file = path.join(stateDir, "phones.json");
      const current = JSON.parse(fs.readFileSync(file, "utf8")) as { phones: { id: string; last_seen_ms: number }[] };
      for (const entry of current.phones) if (entry.id === phoneId) entry.last_seen_ms = Date.now() - 8 * 24 * 60 * 60 * 1000;
      fs.writeFileSync(file, JSON.stringify(current));
    });
    await phoneContextA.setOffline(false);
    await expect(phone.locator('[data-phone-guidance="revoked"]')).toHaveText("This phone's connection was revoked. Reopen the QR code on your Mac.", { timeout: 30_000 });
    await openMobileSettings(page, daemon);
    await expect(page.locator("[data-mobile-phones]")).toHaveAttribute("data-mobile-phones", "3", { timeout: 20_000 });
  } finally {
    for (const context of contexts) await context.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});

test("the phone's start sheet starts an agent in a checkout, lists no Home, and keeps its text while the phone is away", async ({ browser, page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const fixture = await startFixture({ agents: false });
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  const contexts: BrowserContext[] = [];
  try {
    daemon = await startHided(fixture, "mobile-start", undefined, relay.env);
    await openMobileSettings(page, daemon);
    const phoneContextA = await phoneContext(browser, relay);
    contexts.push(phoneContextA);
    const phone = await phoneContextA.newPage();
    await phone.goto(await shownPairingUrl(page, relay));
    await connectButton(phone).tap();
    await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible({ timeout: 20_000 });

    // B42: + opens the sheet; where is a checkout on This Mac (no Home is listed), who the remembered kind and model.
    await phone.locator('[data-phone-start="true"]').tap();
    const sheet = phone.locator('[data-phone-start-sheet="true"]');
    await expect(sheet).toBeVisible();
    const project = sheet.locator("[data-phone-start-project]");
    await expect(project).not.toHaveAttribute("data-phone-start-target", "", { timeout: 20_000 });
    await expect(sheet.locator("[data-phone-start-device]")).toHaveText(THIS_MACHINE);
    await expect(sheet.locator('[data-phone-start-kind="claude"]')).toBeVisible();
    await expect(sheet.locator('[data-phone-start-submit="true"]')).toBeDisabled();
    // B46: the Korean text and a long checkout name stay inside the phone's width.
    await sheet.locator('[data-phone-start-text="true"]').fill("첫 지시 확인용 문장입니다. 아주 긴 한국어 문장이 줄을 바꿔도 시트 밖으로 나가지 않아야 합니다.");
    for (const control of ["project", "kind", "model"]) {
      const box = await sheet.locator(`[data-phone-start-${control}]`).boundingBox();
      expect(box && box.x >= 0 && box.x + box.width <= 390).toBe(true);
    }
    await screenshot(phone, "mobile-phone-start-sheet");

    // B43: a project of the checkout fixture, on its main checkout, with the model the catalog lists; the phone lands on that agent's detail.
    await project.tap();
    const projects = phone.locator('[data-phone-start-list="project"]');
    await expect(projects.locator("[data-phone-start-option]", { hasText: "Home" })).toHaveCount(0);
    await projects.locator("[data-phone-start-option]", { hasText: "fixture" }).first().tap();
    await expect(projects).toHaveCount(0);
    const model = sheet.locator("[data-phone-start-model]");
    await expect(model).toBeEnabled({ timeout: 20_000 });
    await model.tap();
    await phone.locator('[data-phone-start-list="model"] [data-phone-start-option="opus"]').tap();
    await expect(model).toHaveAttribute("data-phone-start-model", "opus");
    await sheet.locator('[data-phone-start-submit="true"]').tap();
    const detail = phone.locator("[data-phone-detail]");
    await expect(detail).toBeVisible({ timeout: 45_000 });
    const pane = ((await detail.getAttribute("data-phone-detail")) ?? "").split("|").slice(1).join("|");
    expect(pane).not.toBe("");
    await screenshot(phone, "mobile-phone-start-detail");

    // B44: the text was spent by the start; the remembered model is now the sheet's; offline keeps a new draft.
    await phone.locator('[data-phone-back="true"]').tap();
    await phone.locator('[data-phone-start="true"]').tap();
    await expect(sheet.locator('[data-phone-start-text="true"]')).toHaveValue("");
    await expect(model).toHaveAttribute("data-phone-start-model", "opus", { timeout: 20_000 });
    await sheet.locator('[data-phone-start-text="true"]').fill("오프라인 초안");
    await phoneContextA.setOffline(true);
    await expect(sheet.locator('[data-phone-start-unreachable="true"]')).toBeVisible({ timeout: 30_000 });
    await expect(sheet.locator('[data-phone-start-submit="true"]')).toBeDisabled();
    await expect(sheet.locator('[data-phone-start-text="true"]')).toHaveValue("오프라인 초안");
    await screenshot(phone, "mobile-phone-start-offline");
    await phoneContextA.setOffline(false);
    await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible({ timeout: 30_000 });

    // B42, B43: the first project's main checkout is the default target again; the start lands on its agent.
    await expect(project).not.toHaveAttribute("data-phone-start-target", "");
    await sheet.locator('[data-phone-start-submit="true"]').tap();
    await expect(detail).toBeVisible({ timeout: 45_000 });
    await expect(detail).not.toHaveAttribute("data-phone-detail", new RegExp(`\\|${pane}$`));
    await expect(sheet).toHaveCount(0);
  } finally {
    for (const context of contexts) await context.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});

/** A plan whose steps end in each kind of bottom line: a change by pull request whose merge the plan gives the operator, an outside pull request and branch, and research. */
const LINE_PLAN = {
  scope: "merge",
  nodes: [
    { key: "schema", title: "결제 DB · 환불 상태 열", kind: "change", delivery: "pr", operator_merge: "DB 변경은 직접 확인", criteria: ["마이그레이션이 돈다"] },
    { key: "outside", title: "바깥 PR", kind: "external", external: { pr: 34 } },
    { key: "lib", title: "바깥 브랜치", kind: "external", external: { branch: "feat/lib" } },
    { key: "cause", title: "원인 조사", kind: "research", criteria: ["원인을 한 줄로 적는다"] },
  ],
};

// PRD mission-destination D-51-D-54, B55-B57, B59: the core's own frame, through a phone paired with it, ends each step that
// changes code in the desktop's branch line without the branch name, to the branch the mission's results go to (the
// checkout's `main`), with the newest pull request and its count, lit by GitHub's answer as the PR list lights it, and the
// plan's merge a person before the destination; research ends in its kind, the head names the branch, and nothing spills
// past a card at the phone's width. A unit test cannot see that the core's frame carries what the card reads.
test("the phone's mission page ends each step in the desktop's line to the mission's destination from the core's frame", async ({ browser, page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const fixture = await startFixture({ family: true });
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  const contexts: BrowserContext[] = [];
  try {
    const repo = path.join(fixture.root, "fixture");
    fs.mkdirSync(repo, { recursive: true });
    initGithubRepository(repo);
    const gh = fakeGh(fixture.root);
    daemon = await startHided(fixture, "mobile-mission-lines", undefined, { ...relay.env, PATH: `${gh.bin}${path.delimiter}${fixture.fixturePath}` });
    const live = daemon;
    const checkout = fs.realpathSync(repo);
    const origin = path.join(fixture.root, "origin.git");
    git(fixture.root, ["init", "--bare", origin]);
    git(checkout, ["remote", "add", "origin", origin]);
    git(checkout, ["push", "-u", "origin", "main"]);
    // origin/HEAD names the default branch the catalog reads, which an outside branch goes to.
    git(checkout, ["remote", "set-head", "origin", "main"]);
    // The core reads the project's catalog for a client that shows it.
    await page.goto(`${live.origin}/#token=${live.token}`);
    await enterWorkspace(page, "fixture");
    const conductor = fixture.runAs(fixture.panes[0]);
    await withControl(live, (control) => control.until((rest) => rest.git_worktrees_loading === false || undefined, "the project catalog read"));
    for (const args of [["create", "--title", "결제 테이블 정리"], ["plan", "--json", JSON.stringify(LINE_PLAN)], ["start"], ["node", "schema", "--status", "working", "--pr", "32"], ["node", "schema", "--pr", "31"]]) {
      const ran = await conductor(["mission", ...args]);
      expect(JSON.parse(ran.out.trim().split("\n").at(-1) ?? "null")?.ok, `${args[0]}: ${ran.out}`).toBe(true);
    }
    await withControl(live, async (control) => {
      const at = await control.until((rest) => checkoutAt(rest, checkout), "the fixture checkout");
      control.send("github_request", { workspace_id: at.workspace, refresh: true });
    });

    await openMobileSettings(page, live);
    const phoneContextA = await phoneContext(browser, relay);
    contexts.push(phoneContextA);
    const phone = await phoneContextA.newPage();
    await phone.goto(await shownPairingUrl(page, relay));
    await connectButton(phone).tap();
    await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible({ timeout: 20_000 }); // wait-ok: the phone's pairing reaches connected
    await phone.locator('[data-phone-tab="missions"]').tap();
    // A mission's row is the same row part as a session's (mission-131).
    await expect(phone.locator('[data-phone-mission] [data-session-row-body="phone"]').first()).toBeVisible();
    await phone.locator("[data-phone-mission]").first().tap();
    // The page opens on its step list (Doop 14); the cards and their lines are the map's, one press away.
    await expect(phone.locator('[data-phone-mission-view="steps"]')).toBeVisible();
    await phone.locator("[data-phone-mission-map-toggle]").tap();

    await expect(phone.locator("[data-mission-destination]")).toHaveAttribute("data-mission-destination", "main");
    const card = (key: string) => phone.locator(`[data-mission-node="${key}"]`);
    // Pull request #31, ready as GitHub answered, after #32: the PR list's mergeable mark, the newest number and the other's count, to `main`, the operator's merge ahead.
    const line = (key: string) => card(key).locator("[data-node-line]");
    await expect(line("schema")).toHaveAttribute("data-line-mark", "mergeable", { timeout: 30_000 }); // wait-ok: GitHub's answer for #31 reaches the phone's frame
    await expect(line("schema")).toHaveText("#31 +1→main");
    await expect(line("schema")).toHaveAttribute("data-line-person", "ahead");
    await expect(card("schema").locator("[data-node-merge-turn]")).toHaveCount(0);
    await expect(card("schema")).toHaveAttribute("aria-label", /Where it goes: #31 \+1 → main · Mergeable · You merge it/);
    // A waiting pull request and branch say what they wait for in one sentence (option A of the operator's decision on pull
    // request 2848): the pull request's mark lit by GitHub's answer, `pull` until it came (the fake answers #34 open with its
    // checks passing), the branch to the default branch the catalog read; research ends in its kind.
    await expect(line("outside").locator("[data-line-icon]")).toHaveAttribute("data-line-mark", "mergeable", { timeout: 30_000 }); // wait-ok: GitHub's answer for #34 reaches the phone's frame
    await expect(line("outside")).toHaveText("if #34 merges");
    await expect(line("lib")).toHaveText("if feat/lib lands in main");
    await expect(line("cause")).toHaveAttribute("data-node-line", "result");
    await expect(line("cause")).toHaveText("Research");
    const spills = await phone.locator("[data-mission-node]").evaluateAll((cards) => cards.flatMap((one) => {
      const right = one.getBoundingClientRect().right + 1;
      const out = one.scrollWidth > one.clientWidth + 1 || [...one.querySelectorAll("[data-node-foot] *")].some((part) => part.getBoundingClientRect().right > right);
      return out ? [one.getAttribute("data-mission-node")] : [];
    }));
    expect(spills).toEqual([]);
    await screenshot(phone, "mobile-phone-mission-lines");
  } finally {
    for (const context of contexts) await context.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});

// Only this flow has real agents open Views and then leave them on the computer, and the phone read those Views through
// hided: the scope is hided's, the list and the engine's terminals the core's and the line the phone's, so no lower layer
// sees them together. Both agents are typed into their shells, so neither is registered, as most of the operator's are: one
// ends and its shell exits, so the engine closes its pane (an automation's cleanup closes a pane on the engine the same way,
// and neither is an editor's close, which takes the Views); the other is put to sleep. Each page is loaded anew on the
// agent, as a notification opens it.
test("a View still open after its agent ended, and after its pane closed, reads on the phone under the line that the agent is no longer listed", async ({ browser, page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  // A family's first agent spawned the second, so it is registered, as an automation's run is.
  const fixture = await startFixture({ family: true });
  fs.mkdirSync(path.join(fixture.root, "fixture"), { recursive: true });
  fs.writeFileSync(path.join(fixture.root, "fixture", "metrics.html"), "<!doctype html><title>Metrics</title><h1 id=\"heading\">Usage metrics</h1>\n");
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  const contexts: BrowserContext[] = [];
  try {
    daemon = await startHided(fixture, "mobile-look-ended", undefined, relay.env);
    const live = daemon;
    const [pane] = fixture.panes;
    const agent = fixture.runAs(pane);
    await openMobileSettings(page, live);
    // The agent opens it once a desktop page is there to show it.
    const opened = await agent(["file", "open", "metrics.html"]);
    expect(opened.status, opened.out).toBe(0);
    const context = await phoneContext(browser, relay);
    contexts.push(context);
    const phone = await context.newPage();
    await phone.goto(await shownPairingUrl(page, relay));
    await connectButton(phone).tap();
    await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible({ timeout: 20_000 }); // wait-ok: the phone's pairing reaches connected
    const row = await phoneRow(phone, pane);
    const tag = (await row.getAttribute("data-phone-agent"))!;
    await row.tap();
    const views = phone.locator('[data-phone-view="looks"]');
    if ((await views.getAttribute("data-state")) !== "active") await views.tap();
    await expect(phone.locator("[data-phone-look]")).toContainText("metrics.html");

    // The agent ends and leaves the list; its pane and the View it opened stay open on the computer.
    await withControl(live, (control) => sendKeys(control, pane, "\x03"));
    await withControl(live, (control) => control.until((rest) => (agentIn(rest, pane) ? undefined : true), "the agent leaving the list", 20_000));
    const line = phone.locator("[data-phone-agent-unlisted]");
    await expect(line).toHaveText("This agent is no longer in the list. Replies can't be sent.");
    await expect(phone.locator('[data-phone-reply="true"]')).toBeDisabled();

    // The View still reads, by what the pane opened, with no refusal and no 다시.
    await phone.locator("[data-phone-look]").first().tap();
    await expect(phone.frameLocator("[data-phone-look-html]").locator("#heading")).toHaveText("Usage metrics", { timeout: 20_000 }); // wait-ok: the View's read crosses hided and the phone's sandboxed frame
    await expect(line).toHaveText("This agent is no longer in the list. Replies can't be sent.");
    await expect(phone.locator("[data-phone-look-retry]")).toHaveCount(0);
    await screenshot(phone, "mobile-phone-look-after-agent-ended");

    // A page loaded on the agent's address finds it no longer listed, with its pane alive: the list is the pane's Views, and one reads.
    const at = new URL(phone.url());
    await phone.goto("about:blank");
    await phone.goto(`${at.origin}/?host=${at.searchParams.get("host")}&open=${encodeURIComponent(tag)}`);
    await expect(views).toBeVisible({ timeout: 20_000 }); // wait-ok: the loaded page reconnects and is told the unlisted pane's Views
    await views.tap();
    await phone.locator("[data-phone-look]").first().tap();
    await expect(phone.frameLocator("[data-phone-look-html]").locator("#heading")).toHaveText("Usage metrics", { timeout: 20_000 }); // wait-ok: the read after the page load
    await expect(phone.locator("[data-phone-look-retry]")).toHaveCount(0);

    // Reconnected, the phone opens the detail again; hided refuses it as gone and tells it the pane's Views once, so the list it
    // shows is the computer's and a read of it still works.
    await phone.locator('[data-phone-back="looks"]').tap();
    await forgetPhoneFrames(phone);
    daemon = await live.restart();
    await expect.poll(async () => (await phoneFrames(phone)).some((frame) => frame.includes('"type":"looks"') && frame.includes("metrics.html")), { timeout: 30_000 }).toBe(true); // wait-ok: the phone reconnects to the restarted hided and opens its detail again
    await phone.locator("[data-phone-look]").first().tap();
    await expect(phone.frameLocator("[data-phone-look-html]").locator("#heading")).toHaveText("Usage metrics", { timeout: 20_000 }); // wait-ok: the read after the reconnect
    await phone.locator('[data-phone-back="looks"]').tap();

    // Its pane closes with the View still open: the list keeps it, and it reads.
    await withControl(daemon, async (control) => {
      sendKeys(control, pane, "exit\r");
      await control.until((rest) => tabOfPane(rest, pane) === undefined || undefined, "the pane closed by its shell's exit", 30_000);
    });
    await phone.locator("[data-phone-look]").first().tap();
    await expect(phone.frameLocator("[data-phone-look-html]").locator("#heading")).toHaveText("Usage metrics", { timeout: 20_000 }); // wait-ok: the read after the pane closed
    await expect(line).toHaveText("This agent is no longer in the list. Replies can't be sent.");
    await screenshot(phone, "mobile-phone-look-after-pane-closed");
    await phone.locator('[data-phone-back="looks"]').tap();
    await forgetPhoneFrames(phone);
    daemon = await daemon.restart();
    await expect.poll(async () => (await phoneFrames(phone)).some((frame) => frame.includes('"type":"looks"') && frame.includes("metrics.html")), { timeout: 30_000 }).toBe(true); // wait-ok: the phone reconnects and opens the closed pane's detail again
    await phone.locator("[data-phone-look]").first().tap();
    await expect(phone.frameLocator("[data-phone-look-html]").locator("#heading")).toHaveText("Usage metrics", { timeout: 20_000 }); // wait-ok: the read after the second reconnect
  } finally {
    for (const context of contexts) await context.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});

test("a View an unregistered agent left open reads on the phone after its pane closed and while it sleeps", async ({ browser, page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const fixture = await startFixture({ agents: false });
  const write = (name: string, heading: string) => fs.writeFileSync(path.join(fixture.root, "fixture", name), `<!doctype html><title>${heading}</title><h1 id="heading">${heading}</h1>\n`);
  write("metrics.html", "Usage metrics");
  write("notes.html", "Sleep notes");
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  const contexts: BrowserContext[] = [];
  try {
    daemon = await startHided(fixture, "mobile-look-ended", undefined, relay.env);
    const live = daemon;
    const [closing, sleeping] = fixture.panes;
    const closer = await agentPane(fixture, live.stateDir, closing);
    const sleeper = await agentPane(fixture, live.stateDir, sleeping);
    await openMobileSettings(page, live);
    // The agents open them once a desktop page is there to show them.
    for (const [agent, file] of [[closer, "metrics.html"], [sleeper, "notes.html"]] as const) {
      const opened = await agent(["file", "open", file]);
      expect(opened.status, opened.out).toBe(0);
    }
    const context = await phoneContext(browser, relay);
    contexts.push(context);
    const phone = await context.newPage();
    await phone.goto(await shownPairingUrl(page, relay));
    await connectButton(phone).tap();
    await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible({ timeout: 20_000 }); // wait-ok: the phone's pairing reaches connected
    const tags: string[] = [];
    // The closing agent's View waits to be looked at, in 읽을 것; the sleeping one rests in 쉬는 중.
    for (const pane of [closing, sleeping]) {
      const row = await phoneRow(phone, pane);
      tags.push((await row.getAttribute("data-phone-agent"))!);
    }

    // One ends and its shell exits: the engine closes the pane, the View stays open on the computer.
    await withControl(live, async (control) => {
      sendKeys(control, closing, "\x03");
      await control.until((rest) => (agentIn(rest, closing) ? undefined : true), "the agent leaving the list", 20_000);
      sendKeys(control, closing, "exit\r");
      await control.until((rest) => tabOfPane(rest, closing) === undefined || undefined, "the pane closed by its shell's exit", 30_000);
    });
    // The other is put to sleep.
    await withControl(live, (control) => control.send("agent_sleep", { pane_id: sleeping }));
    await untilLogged(live, { kind: "agent_sleep.slept", pane_id: sleeping, outcome: "slept" }, 1, `the sleep of ${sleeping}`);

    const views = phone.locator('[data-phone-view="looks"]');
    const read = async (tag: string, heading: string, shot: string) => {
      const at = new URL(phone.url());
      await phone.goto("about:blank");
      await phone.goto(`${at.origin}/?host=${at.searchParams.get("host")}&open=${encodeURIComponent(tag)}`);
      await expect(phone.locator("[data-phone-view]").first()).toBeVisible({ timeout: 20_000 }); // wait-ok: the loaded page reconnects and opens the agent
      await screenshot(phone, `${shot}-opened`);
      await expect(views).toBeVisible({ timeout: 20_000 }); // wait-ok: the detail's list of Views arrives
      await views.tap();
      await phone.locator("[data-phone-look]").first().tap();
      await expect(phone.frameLocator("[data-phone-look-html]").locator("#heading")).toHaveText(heading, { timeout: 20_000 }); // wait-ok: the loaded page's connection and the View's read through hided
      await expect(phone.locator("[data-phone-look-retry]")).toHaveCount(0);
      await screenshot(phone, shot);
    };
    await read(tags[0]!, "Usage metrics", "mobile-phone-look-unregistered-pane-closed");
    await expect(phone.locator("[data-phone-agent-unlisted]")).toHaveText("This agent is no longer in the list. Replies can't be sent.");
    await expect(phone.locator('[data-phone-reply="true"]')).toBeDisabled();
    await read(tags[1]!, "Sleep notes", "mobile-phone-look-unregistered-asleep");
  } finally {
    for (const context of contexts) await context.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});

test("an automation's page on the phone runs, pauses and turns on again, and keeps its page while the computer is away", async ({ browser, page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const fixture = await startFixture({ agents: false });
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  const contexts: BrowserContext[] = [];
  try {
    daemon = await startHided(fixture, "mobile-automations", undefined, relay.env);
    const live = daemon;
    await openMobileSettings(page, live);
    const phoneContextA = await phoneContext(browser, relay);
    contexts.push(phoneContextA);
    const phone = await phoneContextA.newPage();
    await phone.goto(await shownPairingUrl(page, relay));
    await connectButton(phone).tap();
    await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible({ timeout: 20_000 }); // wait-ok: the phone's pairing reaches connected

    // Each call's answer is read, so a refusal names its code here rather than as a page that never comes.
    const answered = async (kind: string, payload: Record<string, unknown>, answer: string) => {
      const frame = (await sendEvent(page, daemon!, kind, payload, answer))?.payload as { ok?: boolean; code?: string; value?: { id?: string } } | undefined;
      expect(frame?.ok, `${kind}: ${frame?.code}`).toBe(true);
      return frame!.value;
    };
    const add = async (request: string, call: Record<string, unknown>) => (await answered("automation_call", { request_id: request, call: { call: "add", ...call } }, "automation_result"))!.id!;
    /** An automation's page, opened from its notification's start address as the phone app opens a tapped one (mission-131: the phone lists no automations). */
    const openPage = async (id: string) => {
      const at = new URL(phone.url());
      await phone.goto("about:blank");
      await phone.goto(`${at.origin}/?host=${at.searchParams.get("host")}&open=${encodeURIComponent(`hide:automation|${id}`)}`);
      await expect(phone.locator(`[data-phone-automation-page="${id}"]`)).toBeVisible({ timeout: 20_000 }); // wait-ok: the loaded page reconnects and opens the automation
    };

    // mission-131: the 에이전트 tab carries no 자동화 line, and no screen lists automations.
    await phone.locator('[data-phone-tab="agents"]').tap();
    await expect(phone.locator("[data-phone-automations-line]")).toHaveCount(0);

    // An automation made on the computer, as an agent's `hide automation add` makes it, opens on the phone with no runs yet.
    const sort = await add("e2e-sort", { name: "Sort new issues", task: "Sort the new issues by urgency.", schedule: { kind: "weekdays", time: "09:00" }, agent: { kind: "claude" } });
    await openPage(sort);
    const automationPage = phone.locator(`[data-phone-automation-page="${sort}"]`);
    await expect(automationPage).toContainText("Weekdays 09:00 · ");
    await expect(phone.locator('[data-phone-automation-records-state="empty"]')).toBeVisible();

    // B34: [멈춤] and [다시 켜기] reach the core and come back on the page.
    await automationPage.locator('[data-phone-automation-press="pause"]').tap();
    await expect(automationPage.locator("[data-phone-automation-paused]")).toContainText("Paused");
    await automationPage.locator('[data-phone-automation-press="resume"]').tap();
    await expect(automationPage.locator('[data-phone-automation-press="pause"]')).toBeVisible();

    // B34, B19: [지금 실행] from the page starts a run marked manual.
    await automationPage.locator('[data-phone-automation-press="run"]').tap();
    await expect(phone.locator('[data-phone-automation-record="run"] [data-phone-automation-tag="manual"]')).toHaveCount(1, { timeout: 20_000 }); // wait-ok: the core's run reaches the phone's frame
    await expect(phone.locator('[data-phone-automation-notice]')).toHaveCount(0);
    await screenshot(phone, "mobile-phone-automation-page");

    // B35: the computer goes away; the page stays dimmed under the unreachable line with its buttons off, and comes back on reconnect.
    // Hide Bot is switched on while it is away, for the bot automation below.
    daemon = await live.restart(async (stateDir) => {
      fs.mkdirSync(path.join(stateDir, "desk", "threads"), { recursive: true });
      fs.writeFileSync(path.join(stateDir, "desk", "desk.json"), deskStore());
      await expect(phone.locator('[data-phone-unreachable="true"]')).toBeVisible({ timeout: 20_000 }); // wait-ok: the phone notices the stopped hided by its lost socket
      await expect(automationPage.locator('[aria-busy="true"]')).toHaveCount(1);
      for (const button of await automationPage.locator("[data-phone-automation-press]").all()) await expect(button).toBeDisabled();
      await screenshot(phone, "mobile-phone-automation-unreachable");
    });
    await expect(phone.locator('[data-phone-unreachable="true"]')).toHaveCount(0, { timeout: 30_000 }); // wait-ok: the phone reconnects to the restarted hided
    await expect(automationPage.locator('[aria-busy="true"]')).toHaveCount(0);

    // mission-104 S-5: a once automation reads as its date with the clock on its page.
    const later = new Date(Date.now() + 30 * 24 * 3_600_000);
    const date = `${later.getFullYear()}-${String(later.getMonth() + 1).padStart(2, "0")}-${String(later.getDate()).padStart(2, "0")}`;
    const webhooks = await add("e2e-webhooks", { name: "Check webhooks", task: "Read the webhook logs.", schedule: { kind: "once", date, time: "09:00" }, agent: { kind: "claude" } });
    await openPage(webhooks);
    await expect(phone.locator(`[data-phone-automation-page="${webhooks}"] [data-phone-automation-once="true"]`)).toContainText(`${date.slice(5)} 09:00 · once`);

    // PRD bot-automation B20: an automation that writes to a Hide Bot bot leads its page's line with the bot's face and name, once
    // the phone lists the bot, which the 에이전트 tab's bot section shows (mission-131).
    await answered("desk_thread_call", { request_id: "e2e-bot", call: { bot_create: { name: "Morning triage" } } }, "desk_thread_result");
    const triage = await add("e2e-bot-automation", { name: "Triage issues", task: "Sort the new issues by urgency.", schedule: { kind: "weekdays", time: "08:00" }, bot: { id: "b1" } });
    await phone.locator('[data-phone-back="automations"]').tap();
    await phone.locator('[data-phone-tab="agents"]').tap();
    await expect(phone.locator('[data-phone-bot-section] [data-phone-bot="b1"]')).toBeVisible({ timeout: 20_000 }); // wait-ok: the bots reach the phone's frame
    await openPage(triage);
    await expect(phone.locator(`[data-phone-automation-page="${triage}"] [data-phone-automation-bot="b1"]`)).toContainText("Morning triage");
    await screenshot(phone, "mobile-phone-bot-automation-page");
  } finally {
    for (const context of contexts) await context.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});

test("the phone's PR tab lists a GitHub project's pull requests, refuses a merge whose head moved, then merges once on the head it read again", async ({ browser, page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const fixture = await startFixture({ agents: false });
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  const contexts: BrowserContext[] = [];
  try {
    // A GitHub project whose pull requests a fake `gh` answers and records every write of: nothing here reaches GitHub.
    const repo = path.join(fixture.root, "repo");
    fs.mkdirSync(repo);
    initGithubRepository(repo);
    fs.writeFileSync(path.join(repo, "README.md"), "# repo\n");
    git(repo, ["add", "README.md"]);
    git(repo, ["commit", "-m", "initial"]);
    const gh = fakeGh(fixture.root);
    daemon = await startHided(fixture, "mobile-prs", undefined, { ...relay.env, PATH: `${gh.bin}${path.delimiter}${fixture.fixturePath}` });
    await withControl(daemon, async (control) => {
      const project = await openProject(control, repo, "repo");
      control.send("github_request", { workspace_id: project.workspace, refresh: true });
    });
    await openMobileSettings(page, daemon);
    const phoneContextA = await phoneContext(browser, relay);
    contexts.push(phoneContextA);
    const phone = await phoneContextA.newPage();
    await phone.goto(await shownPairingUrl(page, relay));
    await connectButton(phone).tap();
    await expect(phone.locator('[data-phone-connected="true"]')).toBeVisible({ timeout: 20_000 });

    // B37: the open pull requests in the four groups, the merged one left out.
    await phone.locator('[data-phone-tab="prs"]').tap();
    const numbers = async (group: string) => (await phone.locator(`[data-phone-pr-group="${group}"] [data-phone-pr]`).evaluateAll((rows) => rows.map((row) => (row.getAttribute("data-phone-pr") ?? "").split("#")[1]))).sort();
    await expect.poll(() => numbers("ready"), { timeout: 30_000 }).toEqual(["31"]);
    expect(await numbers("failed")).toEqual(["32", "34"]);
    expect(await numbers("review")).toEqual(["33", "35", "36"]);
    await expect(phone.locator('[data-phone-pr$="#37"]')).toHaveCount(0);
    await screenshot(phone, "mobile-phone-prs");

    // B39-B41: the page reads the card, Merge asks once, and nothing is written until the confirmation is pressed.
    await phone.locator('[data-phone-pr$="#31"]').tap();
    await expect(phone.locator("[data-phone-pr-file]")).toHaveCount(2, { timeout: 30_000 });
    await expect(phone.locator("[data-phone-pr-merge]")).toBeEnabled();
    await phone.locator("[data-phone-pr-merge]").tap();
    await expect(phone.locator("[data-phone-pr-confirm]")).toBeVisible();
    await screenshot(phone, "mobile-phone-pr-confirm");
    expect(writes(gh.state)).toEqual([]);

    // B42, B43: a head that moved after the card was read is refused by GitHub, nothing merges, and the page says so in the desktop's words.
    const shown = head(gh.state, 31);
    const moved = `${shown.slice(0, 39)}e`;
    moveHead(gh.state, 31, moved);
    await phone.locator("[data-phone-pr-confirm-yes]").tap();
    await expect(phone.locator('[data-phone-pr-write="failed"]')).toBeVisible({ timeout: 30_000 });
    expect(writes(gh.state)).toHaveLength(1);
    expect(writes(gh.state)[0]).toEqual(expect.arrayContaining(["pr", "merge", "31", "--match-head-commit", shown]));
    await expect(phone.locator("[data-phone-pr-merge]")).toBeDisabled();
    await screenshot(phone, "mobile-phone-pr-refused");

    // Read again, the page shows the new head and one more confirmation merges on it: two writes in all, one per confirmed intent.
    await phone.locator("[data-phone-pr-look-again]").tap();
    // Look again reads the list and the card; the core takes a merge only once the list shows the head the card did.
    await expect(phone.locator("[data-phone-pr-page]")).toContainText("(moved)", { timeout: 30_000 });
    await expect(phone.locator("[data-phone-pr-page]")).toHaveAttribute("data-phone-pr-head", moved, { timeout: 30_000 });
    await expect(phone.locator("[data-phone-pr-merge]")).toBeEnabled();
    await phone.locator("[data-phone-pr-merge]").tap();
    await phone.locator("[data-phone-pr-confirm-yes]").tap();
    await expect.poll(() => writes(gh.state).length, { timeout: 30_000 }).toBe(2);
    expect(writes(gh.state)[1]).toEqual(expect.arrayContaining(["pr", "merge", "31", "--match-head-commit", moved]));
  } finally {
    for (const context of contexts) await context.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});

test("a session pinned on the phone stands first in 고정, in pin order, and leaves it on Unpin (with-hide/hide#3587)", async ({ browser, page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const fixture = await startFixture();
  const relay = await startLoopbackRelay();
  let daemon: Daemon | null = null;
  let context: BrowserContext | null = null;
  try {
    daemon = await startHided(fixture, "mobile-pin", undefined, relay.env);
    const [one, two] = fixture.panes;
    await openMobileSettings(page, daemon);
    context = await phoneContext(browser, relay);
    const phone = await context.newPage();
    await phone.goto(await shownPairingUrl(page, relay));
    await connectButton(phone).tap();
    await expect(phone.locator(`[data-phone-agent$="|${one}"]`)).toBeVisible({ timeout: 20_000 });
    await expect(phone.locator('[data-phone-group="pinned"]')).toHaveCount(0);

    const pin = async (pane: string) => {
      await phone.locator(`[data-phone-agent$="|${pane}"]`).first().tap();
      await phone.locator('[data-phone-pin="unpinned"]').tap();
      await expect(phone.locator('[data-phone-pin="pinned"]')).toBeVisible({ timeout: 20_000 });
      await phone.locator('[data-phone-back="true"]').tap();
    };
    await pin(two);
    await pin(one);
    const pinned = phone.locator('[data-phone-group="pinned"] [data-phone-agent]');
    await expect(pinned).toHaveCount(2, { timeout: 20_000 });
    // In the order they were pinned, whatever moved last; the group stands first.
    expect(await pinned.evaluateAll((rows) => rows.map((row) => row.getAttribute("data-phone-agent")!.split("|")[1]))).toEqual([two, one]);
    await expect(phone.locator("[data-phone-group]").first()).toHaveAttribute("data-phone-group", "pinned");
    await screenshot(phone, "mobile-phone-pinned");

    await phone.locator(`[data-phone-group="pinned"] [data-phone-agent$="|${two}"]`).tap();
    await phone.locator('[data-phone-pin="pinned"]').tap();
    await expect(phone.locator('[data-phone-pin="unpinned"]')).toBeVisible({ timeout: 20_000 });
    await phone.locator('[data-phone-back="true"]').tap();
    await expect(pinned).toHaveCount(1, { timeout: 20_000 });
  } finally {
    await context?.close();
    daemon?.stop();
    fixture.stop();
    await relay.stop();
  }
});
