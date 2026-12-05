import { expect, test } from "@playwright/test";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { agentPane, reportedMarker } from "./agent-pane";
import { chooseCoreLanguage, coreLog, newTab, tabOfPane, withControl } from "./daemon-actions";
import { dumpOnFailure } from "./failure-dump";
import { startFixture } from "./engine-fixture";
import { seedLedger, startHided } from "./hided-fixture";
import { chooseTheme, enterWorkspace, screenshot } from "./wire";

// Operator decision 2026-12-04 (Doop 'Bot group tab 12-04'): each bot has its own group in a checkout, and each of
// its threads one tab there. A thread's three sessions, started each in a tab of its own, gather into the tab the
// first one made, the later two split into it one at a time by the core's own engine; the sidebar draws the
// operator's own tab under the checkout with no '그룹 없음' header, then the bot's group with its face and name,
// the thread tab's line `#12 <title>` and the three sessions under it. The thread, its bot and its spawns are
// written into the stack's state before its last start, since the stack runs no Hide Bot agent.

const POSTED = 1_796_000_000_000;
const THREAD = 12;
const TITLE = "1.3.3 릴리스 점검";
const digest = (value: string) => createHash("sha256").update(value).digest("hex");
const intent = (at: number) => `bot-group-tab-${at}`;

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

/** Hide and a bot of the operator's, `b1` named 리뷰 봇, whose room thread 12 is in (its line names the bot). */
function botList(): string {
  const bot = (id: string, name: string, at: number) => ({ id, name, agent: "claude", selection: { agent: "claude", model: null, effort: null }, memory: false, at_ms: at });
  return JSON.stringify({ schema_version: 1, next_id: 2, bots: [bot("hide", "Hide", 1), bot("b1", "리뷰 봇", 2)] });
}

/** The ledger with thread 12 registered as the seat its sessions answer to, and its delegations, one in each of `panes` on the session it reported. */
function ledger(node: string, repo: string, panes: { pane: string; session: string }[]): string {
  const seat = `hide:thread:${THREAD}`;
  const thread = { pane_id: seat, name: seat, kind: "hide", device_id: node, session: digest(seat) };
  const agents: unknown[] = [{ id: "agent-1", name: seat, machine: node, host_scope: "hide", native_machine: "hide", session: seat, instance: seat, pane: seat, parent: null, origin: null, project: null, actor: thread, ended: false, forked: false }];
  const spawns: unknown[] = [];
  panes.forEach(({ pane, session }, at) => {
    const name = `bot-group-session-${at}`;
    const spawn = 2 + 2 * at;
    agents.push({ id: `agent-${spawn + 1}`, name, machine: node, host_scope: "claude", native_machine: "claude", session, instance: pane, pane, parent: "agent-1", origin: null, project: repo, actor: { pane_id: pane, name, kind: "claude", device_id: node, session: digest(session) }, ended: false, forked: false });
    spawns.push({ names: { workspace: "pending", tab: "pending" }, id: `spawn-${spawn}`, parent: "agent-1", mode: "delegation", machine: null, intent: intent(at), name, kind: "claude", repo, branch: "main", requested_path: null, args: [], path: repo, pane, terminal: null, typed: 0, shell: null, child: `agent-${spawn + 1}`, completed: true, auto_watch_id: null, reserved_at_unix_ms: at + 1 });
  });
  return JSON.stringify({ version: 1, next_id: 2 + 2 * panes.length, letters: [], watches: [], agents, spawns, spawn_placement_revision: 1 });
}

/** Thread 12 of 리뷰 봇: the operator's post and the sessions it started, in order. */
function threadFiles(sessions: number, asking: string): { index: string; body: string } {
  const reply = "빌드, 서명, 노타라이즈를 세션 셋에 나눠 맡겼어요.";
  // A later reply names one of the sessions as a chip.
  const ask = `@session(${asking} 서명)이 인증서를 물어요.`;
  const index = {
    schema_version: 1,
    next_number: THREAD + 1,
    lines: [{
      number: THREAD, bot: "b1", opener: { kind: "operator" }, at_ms: POSTED, last_at_ms: POSTED + 120_000, agent: "claude", text: TITLE, replies: 2, files: 0,
      preview: { kind: "text", text: ask }, last_reply: 3, seen: 3,
      spawned: Array.from({ length: sessions }, (_, at) => ({ intent: intent(at), at_ms: POSTED + at })),
    }],
  };
  const body = {
    schema_version: 1,
    number: THREAD,
    head: { item: 1, text: TITLE, mentions: [], attachments: [], at_ms: POSTED },
    conversation: { generation: 1, dropped: 0, next_id: 4, items: [
      { kind: "reply", id: 2, agent: "claude", text: reply, at_ms: POSTED + 60_000, state: "done", thought_ms: null, mentions: [], missions: [] },
      { kind: "reply", id: 3, agent: "claude", text: ask, at_ms: POSTED + 120_000, state: "done", thought_ms: null, mentions: [{ pane_id: asking, name: "서명" }], missions: [] },
    ] },
    queued: [],
  };
  return { index: JSON.stringify(index), body: JSON.stringify(body) };
}

test("a bot thread's sessions gather in its thread tab, drawn under the bot's group with no ungrouped header", async ({ page }) => {
  test.setTimeout(240_000);
  const engine = await startFixture({ agents: false });
  const repo = path.join(engine.root, "fixture");
  const first = await startHided(engine, "bot-group-tab");
  const [mine] = engine.panes;
  // Each of the thread's sessions starts in a tab of its own, as a spawn opens it.
  const started = await withControl(first, async (control) => {
    await chooseCoreLanguage(control, "ko");
    const tabs = [];
    for (const label of ["s1", "s2", "s3"]) tabs.push(await newTab(control, engine, label));
    return tabs;
  });
  await agentPane(engine, first.stateDir, mine);
  for (const { pane } of started) await agentPane(engine, first.stateDir, pane);
  // The engine saves its panes a moment after a change: a restart before that save brings the last session back
  // without the session it reported, and so outside its thread.
  const sessions = started.map(({ pane }) => fs.readFileSync(reportedMarker(engine.root, pane), "utf8"));
  const saved = path.join(first.stateDir, "engine", "session.json");
  await expect.poll(() => fs.existsSync(saved) && sessions.every((session) => fs.readFileSync(saved, "utf8").includes(session)), { message: "the engine saved every session", timeout: 20_000 }).toBe(true); // wait-ok: the engine's saved session names every reported session
  const daemon = await first.restart((stateDir) => {
    fs.mkdirSync(path.join(stateDir, "desk", "threads"), { recursive: true });
    fs.writeFileSync(path.join(stateDir, "desk", "desk.json"), deskStore());
    fs.writeFileSync(path.join(stateDir, "desk", "bots.json"), botList());
    seedLedger(stateDir, ledger(first.node, repo, started.map(({ pane }) => ({ pane, session: fs.readFileSync(reportedMarker(engine.root, pane), "utf8") }))));
    const { index, body } = threadFiles(started.length, started[1]!.pane);
    fs.writeFileSync(path.join(stateDir, "desk", "threads", "index.json"), index);
    fs.writeFileSync(path.join(stateDir, "desk", "threads", `${THREAD}.json`), body);
  });
  // The first session's tab is the thread's, and the other two are split into it, one after the other.
  // A wait that gives up says where each session is, the bot groups the core keeps, and what it logged of Desk, the
  // ledger and the placement.
  const where = () => withControl(daemon, (control) => control.until((rest) => ({
    tabs: started.map(({ pane }) => tabOfPane(rest, pane)),
    groups: (rest as { workspace_view?: { agent_layout?: { groups?: unknown } } }).workspace_view?.agent_layout?.groups ?? null,
  }), "the last snapshot", 5_000));
  const logged = () => coreLog(daemon).split("\n").filter((line) => /"component":"(desk|delivery|lineage|agent_groups)"|relocate|pane_control|move/.test(line)).slice(-60);
  const threadTab = await dumpOnFailure("thread sessions in one tab", () => ({ started, where: where(), logged: logged() }), () => withControl(daemon, (control) => control.until((rest) => {
    const tab = tabOfPane(rest, started[0]!.pane);
    return tab && started.every(({ pane }) => tabOfPane(rest, pane) === tab) ? tab : undefined;
  }, "the thread's three sessions in one tab", 60_000)));
  expect(threadTab).toBe(started[0]!.tab);

  await page.goto("about:blank");
  await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
  await enterWorkspace(page, "fixture");
  // The operator's own tab stands under the checkout: a bot's group is not a named group, so no ungrouped header.
  await expect(page.locator(`[data-agent-open="${mine}"]`)).toBeVisible();
  await expect(page.locator('[data-sidebar-group-select="ungrouped"]')).toHaveCount(0);
  const group = page.locator('[data-sidebar-bot-group="b1"]');
  await expect(group.locator('[data-sidebar-group-select]')).toContainText("리뷰 봇");
  const line = group.locator(`[data-sidebar-thread-tab="${THREAD}"]`);
  await expect(line).toContainText(`#${THREAD}`);
  await expect(line).toContainText(TITLE);
  for (const { pane } of started) await expect(group.locator(`[data-agent-open="${pane}"]`)).toBeVisible();
  // The tab strip names the thread tab after its thread.
  await line.locator("[data-sidebar-tab]").click();
  const title = page.locator(`[data-tab="${threadTab}"] [data-tab-thread="${THREAD}"]`);
  await expect(title).toContainText(TITLE);
  // Whole, with no count of its sessions, and the bot group's bar draws no group chooser (operator 2026-12-04).
  await expect.poll(() => title.evaluate((node) => [...node.querySelectorAll<HTMLElement>(".truncate")].every((part) => part.scrollWidth <= part.clientWidth))).toBe(true);
  await expect(page.locator(`[data-tab="${threadTab}"] [data-agent-pane-count]`)).toHaveCount(0);
  await expect(page.locator("[data-agent-group-selector]")).toHaveCount(0);
  for (const theme of ["dark", "light"] as const) {
    await chooseTheme(page, theme);
    await screenshot(page, `bot-group-tab-${theme}`);
  }

  // Back to the thread: the crumb above the panes, and the first item of the tab's menu, in the bot room's words.
  const opened = page.locator(`[data-desk-thread-open="${THREAD}"][aria-current="true"]`);
  const crumb = page.locator(`[data-thread-tab-crumb="${THREAD}"]`);
  await expect(crumb).toContainText("리뷰 봇");
  await expect(crumb).toContainText(`#${THREAD}`);
  await crumb.getByRole("button").click();
  await expect(opened).toBeVisible();
  // The sidebar's thread tab line brings the tab back to the front.
  await line.locator("[data-sidebar-tab]").click();
  await page.locator(`[data-tab="${threadTab}"]`).click({ button: "right" });
  await expect(page.getByRole("menuitem").first()).toHaveText("스레드 열기");
  await expect(page.getByRole("menuitem", { name: "이름 바꾸기" })).toHaveCount(0);
  await page.getByRole("menuitem", { name: "스레드 열기", exact: true }).click();
  await expect(opened).toBeVisible();

  // And into the tab again (final.html ⑥⑦): 작업공간 ↗ on the thread's head, led by a mark per session standing in the
  // tab, brings its tab to the front, and the chip of a session the thread started opens on that session's own pane
  // there, with no tab of its own; that pane's head leads back to the thread by its `#n` (final.html ⑤).
  await expect(page.locator("[data-desk-thread-workspace] [data-desk-thread-workspace-mark]")).toHaveCount(started.length);
  await page.locator("[data-desk-thread-workspace-open]").click();
  await expect(crumb).toBeVisible();
  await expect(page.locator(`[data-tab="${threadTab}"][aria-selected="true"]`)).toHaveCount(1);
  const tabs = await page.locator("[data-tab-bar] [data-tab]").count();
  await crumb.getByRole("button").click();
  await expect(opened).toBeVisible();
  await page.locator("button[data-desk-session-chip]").last().click();
  await expect(crumb).toBeVisible();
  await expect.poll(() => page.evaluate(() => window.__hideProbe?.paneId() ?? null)).toBe(started[1]!.pane);
  await expect(page.locator(`[data-tab="${threadTab}"][aria-selected="true"]`)).toHaveCount(1);
  await expect(page.locator("[data-tab-bar] [data-tab]")).toHaveCount(tabs);
  await page.locator(`[data-pane-view="${started[1]!.pane}"] [data-pane-thread="${THREAD}"]`).click();
  await expect(opened).toBeVisible();
});
