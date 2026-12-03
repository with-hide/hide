import { expect, test, type Page } from "@playwright/test";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { agentPane, reportedMarker } from "./agent-pane";
import { startFixture, type AgentFixture } from "./engine-fixture";
import { seedLedger, startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace, screenshot } from "./wire";

// PRD Hide Bot 2 (Doop drawings ①, ④, ⑦, ⑬, tabs.html) on an isolated engine
// and hided: `+` beside 봇 makes a bot whose tile opens its own room, with 개요
// at the right saying it has gathered nothing (B4, B7, B21); and a thread that
// started sessions keeps `답글 n` at the strip's left while its session tabs
// slide under it, the chosen one sliding into sight (B39), gathers what its
// sessions opened on one line under the replies tab (B47), and opens a chip of
// a session it did not start as a quick view whose `‹` and Escape step back to
// the thread, then to 개요 (B23, B24). The stack runs no Hide Bot agent: the
// thread and the spawns it made are written into the stack's state before it
// starts, as the core keeps them; both panes run the stand-in agent, and the
// thread's live session opens a file from its own pane as a real agent's
// `hide file open` does.

const POSTED = 1_796_000_000_000;
const digest = (value: string) => createHash("sha256").update(value).digest("hex");

/** Hide Bot switched on. */
function deskStore(): string {
  return JSON.stringify({
    schema_version: 1,
    selection: { agent: "claude", model: null, effort: null },
    settings: { enabled: true, default_agent: "claude", location: "desk", cap: 8, permission: "allow_all" },
    conversation: { generation: 1, dropped: 0, next_id: 1, items: [] },
    sessions: [],
    choices: [],
    read: true,
    changed_at_ms: 1,
  });
}

/** How many sessions thread 1 started: past what the strip shows at the panel's width, so its tabs slide. */
const SPAWNS = 7;
const intent = (at: number) => `rooms-intent-${at}`;

/**
 * The ledger with Hide Bot registered and its spawns: the last runs in `live`, the fixture's second pane; the ones
 * before it ran in panes that are gone, whose tabs stay dimmed.
 */
function ledger(node: string, live: string, repo: string, liveSession: string): string {
  const desk = { pane_id: "hide:desk", name: "hide:desk", kind: "hide", device_id: node, session: digest("hide:desk") };
  const agents: unknown[] = [{ id: "agent-1", name: "hide:desk", machine: node, host_scope: "hide", native_machine: "hide", session: "hide:desk", instance: "hide:desk", pane: "hide:desk", parent: null, origin: null, project: null, actor: desk, ended: false, forked: false }];
  const spawns: unknown[] = [];
  for (let at = 0; at < SPAWNS; at += 1) {
    const running = at === SPAWNS - 1;
    const pane = running ? live : `gone-${at}`;
    const session = running ? liveSession : `gone-session-${at}`;
    const name = `rooms-session-${at}`;
    // One counter numbers agents and spawns alike: spawn-2, agent-3, spawn-4, agent-5, …
    const spawn = 2 + 2 * at;
    agents.push({ id: `agent-${spawn + 1}`, name, machine: node, host_scope: "claude", native_machine: "claude", session, instance: pane, pane, parent: null, origin: "agent-1", project: repo, actor: { pane_id: pane, name, kind: "claude", device_id: node, session: digest(session) }, ended: !running, forked: false });
    spawns.push({ names: { workspace: "pending", tab: "pending" }, id: `spawn-${spawn}`, parent: "agent-1", mode: "handoff", machine: null, intent: intent(at), name, kind: "claude", repo, branch: "main", requested_path: null, args: [], path: repo, pane, terminal: null, typed: 0, shell: null, child: `agent-${spawn + 1}`, completed: true, auto_watch_id: null, reserved_at_unix_ms: at + 1 });
  }
  return JSON.stringify({ version: 1, next_id: 2 + 2 * SPAWNS, letters: [], watches: [], agents, spawns, spawn_placement_revision: 1 });
}

/** Thread 1: the operator's post, and a reply naming `other`, a session the thread did not start. */
function threadFiles(other: string): { index: string; body: string } {
  const text = "1.3.1 릴리스 준비됐어?";
  const reply = `세션을 띄웠어요. 설치 화면은 @session(${other} Agent one)에서 보고 있어요.`;
  const index = {
    schema_version: 1,
    next_number: 2,
    lines: [{
      number: 1, opener: { kind: "operator" }, at_ms: POSTED, last_at_ms: POSTED + 60_000, agent: "claude", text, replies: 1, files: 0,
      preview: { kind: "text", text: reply }, last_reply: 2, seen: 2,
      spawned: Array.from({ length: SPAWNS }, (_, at) => ({ intent: intent(at), at_ms: POSTED + at })),
    }],
  };
  const body = {
    schema_version: 1,
    number: 1,
    head: { item: 1, text, mentions: [], attachments: [], at_ms: POSTED },
    conversation: { generation: 1, dropped: 0, next_id: 3, items: [
      { kind: "reply", id: 2, agent: "claude", text: reply, at_ms: POSTED + 60_000, state: "done", thought_ms: null, mentions: [{ pane_id: other, name: "Agent one", agent_kind: "claude", mark: null }], missions: [] },
    ] },
    queued: [],
  };
  return { index: JSON.stringify(index), body: JSON.stringify(body) };
}

type AgentRunner = Awaited<ReturnType<typeof agentPane>>;
type Stack = { page: Page; engine: AgentFixture; daemon: Daemon; agent: AgentRunner | null };

/**
 * Hide Bot on, and with `thread` its thread 1 and spawns: both shell panes run the stand-in agent, the second the
 * thread's live session on the session it reported, whose `hide` runs come back as `agent`.
 */
async function startRooms(page: Page, name: string, thread: boolean): Promise<Stack> {
  const engine = await startFixture({ agents: false });
  const repo = path.join(engine.root, "fixture");
  const first = await startHided(engine, name);
  const [other, live] = engine.panes;
  let agent: AgentRunner | null = null;
  if (thread) {
    await agentPane(engine, first.stateDir, other);
    agent = await agentPane(engine, first.stateDir, live);
  }
  const daemon = await first.restart((stateDir) => {
    fs.mkdirSync(path.join(stateDir, "desk", "threads"), { recursive: true });
    fs.writeFileSync(path.join(stateDir, "desk", "desk.json"), deskStore());
    if (!thread) return;
    seedLedger(stateDir, ledger(first.node, live, repo, fs.readFileSync(reportedMarker(engine.root, live), "utf8")));
    const { index, body } = threadFiles(other);
    fs.writeFileSync(path.join(stateDir, "desk", "threads", "index.json"), index);
    fs.writeFileSync(path.join(stateDir, "desk", "threads", "1.json"), body);
  });
  await page.goto("about:blank");
  await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
  await enterWorkspace(page, "fixture");
  return { page, engine, daemon, agent };
}

const room = (page: Page) => page.locator("[data-desk-room]");

test("+ beside 봇 makes a bot whose tile opens its own room, where 개요 says it gathered nothing yet (PRD Hide Bot 2 B4, B7, B21) @platform", async ({ page }) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { engine, daemon } = await startRooms(page, "hide-bot-rooms-make", false);
  try {
    await expect(page.locator("[data-sidebar-bot]")).toHaveCount(1);
    await page.locator("[data-sidebar-bots-add]").click();
    await expect(page.locator("[data-bot-settings]")).toBeVisible();
    await page.locator("[data-bot-settings-name]").fill("Release");
    await page.locator("[data-bot-settings-save]").click();
    await expect(page.locator("[data-bot-settings]")).toHaveCount(0);

    // The made bot's tile stands beside Hide's, chosen, and its room is in front, named at its head.
    const tiles = page.locator("[data-sidebar-bot]");
    await expect(tiles).toHaveCount(2);
    const made = tiles.nth(1);
    await expect(made).toContainText("Release");
    await expect(page.locator("[data-desk-screen]")).toBeVisible();
    await expect(page.locator("[data-desk-chat-head]")).toContainText("Release");
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
    await expect(page.locator("[data-desk-glance-part]")).toHaveCount(0);
    await expect(page.locator("[data-desk-glance-empty]")).toBeVisible();
    await screenshot(page, "hide-bot-rooms-made");

    // Hide's tile opens Hide's room, whose list the new bot's posts never join.
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator("[data-desk-chat-head]")).toContainText("Hide");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("a thread's session tabs slide under 답글 n, its replies tab gathers the file a session opened, and another session's chip opens as a quick view that steps back (PRD Hide Bot 2 B23, B24, B39, B47) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1280, height: 860 });
  const { engine, daemon, agent } = await startRooms(page, "hide-bot-rooms-thread", true);
  try {
    const [other] = engine.panes;
    // The live session opens a file as an agent does, while the operator is in Hide Bot's room.
    await page.locator('[data-sidebar-bot="hide"]').click();
    fs.writeFileSync(path.join(engine.root, "fixture", "install-check.md"), "# install check\n");
    const opened = await agent!(["file", "open", "install-check.md"]);
    expect(opened.status, opened.out).toBe(0);

    await page.locator('[data-desk-thread-row="1"]').click();
    const thread = page.locator('[data-hide-bot-thread="1"]');
    await expect(thread).toBeVisible();

    // `답글 n` stands outside the row that slides; every session tab is in it and none is folded away.
    const slide = thread.locator("[data-desk-thread-slide]");
    await expect(slide.locator("[data-desk-thread-tab]")).toHaveCount(SPAWNS);
    await expect(slide.locator('[data-desk-thread-tab="replies"]')).toHaveCount(0);
    await expect(slide).toHaveAttribute("data-desk-thread-slide", "overflow");
    const scrolled = () => slide.evaluate((box) => box.scrollLeft);
    expect(await scrolled()).toBe(0);

    // The replies tab gathers the View the live session opened, on the session tab's own line.
    const shelf = thread.locator("[data-desk-shelf]");
    await expect(shelf).toBeVisible();
    await expect(shelf).toContainText("1");
    await screenshot(page, "hide-bot-rooms-shelf");

    // The last tab, the live session's, chosen, slides into sight whole, and the replies tab has not moved.
    const replies = thread.locator('[data-desk-thread-tab="replies"]');
    const before = await replies.boundingBox();
    const last = slide.locator("[data-desk-thread-tab]").last();
    await last.evaluate((tab) => (tab as HTMLElement).click());
    // The strip slides smoothly: the tab's right edge comes inside the strip's once the slide ends.
    const overhang = async () => {
      const box = (await slide.boundingBox())!;
      const tab = (await last.boundingBox())!;
      return tab.x + tab.width - (box.x + box.width);
    };
    await expect.poll(overhang).toBeLessThanOrEqual(1);
    expect(await scrolled()).toBeGreaterThan(0);
    expect(await replies.boundingBox()).toEqual(before);

    // A chip of a session the thread did not start opens as a quick view, naming the thread it came from.
    await replies.click();
    // The reply's one session chip, drawn with that session's own name.
    await thread.locator("[data-desk-session-chip]").click();
    const crumb = page.locator("[data-desk-quick-crumb]");
    await expect(crumb).toBeVisible();
    await expect(crumb.locator("[data-desk-quick-back]")).toContainText("#1");
    await expect(page.locator(`[data-desk-thread-panel="${other}"]`)).toBeVisible();
    await screenshot(page, "hide-bot-rooms-quick");

    // Escape steps back once: to the thread whose chip opened it, then to 개요.
    await page.locator("[data-desk-chat-column] [data-desk-composer-input]").focus();
    await page.keyboard.press("Escape");
    await expect(page.locator('[data-hide-bot-thread="1"]')).toBeVisible();
    await expect(crumb).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(room(page)).toHaveAttribute("data-desk-room", "glance");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

/** One `hide mission` command run as the thread's live session, which must succeed. */
async function mission(agent: AgentRunner, args: string[]): Promise<void> {
  const ran = await agent(args);
  expect(ran.out.trim().split("\n").at(-1) ?? "", args.join(" ")).toContain('"ok":true');
}

test("a thread's session that leads a mission wears the mission mark on its tab, its chip leads the replies tab's line, and 개요's mission row opens the thread on that tab with the mission beside (PRD Hide Bot 2 B47, B48, B50) @platform", async ({ page }) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { daemon, engine, agent } = await startRooms(page, "hide-bot-rooms-mission", true);
  try {
    await page.locator('[data-sidebar-bot="hide"]').click();
    // The core reads this machine's projects just after it starts; until then it answers that it is still reading.
    await expect.poll(async () => (await agent!(["mission", "create", "--title", "1.3.1 릴리스"])).out, { timeout: 20_000 }).toContain('"ok":true'); // wait-ok: the core has read this machine's projects
    await mission(agent!, ["mission", "plan", "--json", JSON.stringify({ scope: "pr", nodes: [{ key: "notes", title: "릴리스 노트", kind: "general", criteria: ["노트가 있다"] }] })]);
    await mission(agent!, ["mission", "start"]);

    // 개요 lists the mission first, naming the thread that started it.
    const missions = page.locator('[data-desk-glance-part="missions"]');
    await expect(missions).toBeVisible();
    const row = missions.locator("[data-desk-glance-mission]");
    await expect(row).toHaveCount(1);
    await expect(row).toContainText("1.3.1 릴리스");
    await expect(row.locator("[data-desk-glance-thread]")).toContainText("#1");
    await screenshot(page, "hide-bot-rooms-glance-mission");

    // Its press opens thread 1 on its Conductor's tab, which wears the mission mark, with the mission map beside.
    await row.locator("[data-mission-chip]").click();
    const thread = page.locator('[data-hide-bot-thread="1"]');
    await expect(thread).toBeVisible();
    const conductor = thread.locator("[data-desk-thread-slide] [data-desk-thread-tab]").last();
    await expect(conductor).toHaveAttribute("aria-selected", "true");
    await expect(conductor.locator("[data-desk-thread-tab-mission]")).toBeVisible();
    await expect(page.locator("[data-mission-map]")).toBeVisible();
    await screenshot(page, "hide-bot-rooms-mission-map");

    // The replies tab's line leads with the mission's chip.
    await thread.locator('[data-desk-thread-tab="replies"]').click();
    await expect(thread.locator("[data-desk-shelf] [data-mission-chip]")).toContainText("1.3.1 릴리스");
  } finally {
    daemon.stop();
    engine.stop();
  }
});
