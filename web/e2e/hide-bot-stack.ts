// A Hide Bot stack for e2e (PRD Hide Bot 2): an isolated engine and hided with Hide Bot on and, when asked, Hide's
// thread 1 with the sessions it started written into the stack's state before it starts, as the core keeps them. No
// Hide Bot agent runs; both shell panes run the stand-in agent, the second the thread's live session on the session
// it reported, whose `hide` runs come back as `agent`, so a file it opens is a real agent's `hide file open`.

import type { Page } from "@playwright/test";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { toPage } from "../../desktop/src/main/wirePath";
import { agentPane, reportedMarker } from "./agent-pane";
import { startedAgentIn } from "./daemon-actions";
import { startFixture, type AgentFixture } from "./engine-fixture";
import { connectStateDir, useControl } from "./hided-control.mjs";
import { seedLedger, startHided, type Daemon } from "./hided-fixture";
import { enterWorkspace } from "./wire";

const POSTED = 1_796_000_000_000;
const digest = (value: string) => createHash("sha256").update(value).digest("hex");

/** Hide Bot switched on. */
export function deskStore(): string {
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
export const SPAWNS = 7;
const intent = (at: number) => `rooms-intent-${at}`;

/**
 * The ledger with Hide Bot registered and its spawns: the last runs in `live`, the fixture's second pane; with `also`,
 * the one before it runs in that pane, the fixture's first, on its reported session; the others ran in panes that are
 * gone, whose tabs stay dimmed.
 */
function ledger(node: string, live: string, repo: string, liveSession: string, also: { pane: string; session: string } | null): string {
  const desk = { pane_id: "hide:desk", name: "hide:desk", kind: "hide", device_id: node, session: digest("hide:desk") };
  const agents: unknown[] = [{ id: "agent-1", name: "hide:desk", machine: node, host_scope: "hide", native_machine: "hide", session: "hide:desk", instance: "hide:desk", pane: "hide:desk", parent: null, origin: null, project: null, actor: desk, ended: false, forked: false }];
  const spawns: unknown[] = [];
  for (let at = 0; at < SPAWNS; at += 1) {
    const second = also !== null && at === SPAWNS - 2;
    const running = at === SPAWNS - 1 || second;
    const pane = at === SPAWNS - 1 ? live : second ? also.pane : `gone-${at}`;
    const session = at === SPAWNS - 1 ? liveSession : second ? also.session : `gone-session-${at}`;
    const name = `rooms-session-${at}`;
    // One counter numbers agents and spawns alike: spawn-2, agent-3, spawn-4, agent-5, …
    const spawn = 2 + 2 * at;
    agents.push({ id: `agent-${spawn + 1}`, name, machine: node, host_scope: "claude", native_machine: "claude", session, instance: pane, pane, parent: null, origin: "agent-1", project: repo, actor: { pane_id: pane, name, kind: "claude", device_id: node, session: digest(session) }, ended: !running, forked: false });
    spawns.push({ names: { workspace: "pending", tab: "pending" }, id: `spawn-${spawn}`, parent: "agent-1", mode: "handoff", machine: null, intent: intent(at), name, kind: "claude", repo, branch: "main", requested_path: null, args: [], path: repo, pane, terminal: null, typed: 0, shell: null, child: `agent-${spawn + 1}`, completed: true, auto_watch_id: null, reserved_at_unix_ms: at + 1 });
  }
  return JSON.stringify({ version: 1, next_id: 2 + 2 * SPAWNS, letters: [], watches: [], agents, spawns, spawn_placement_revision: 1 });
}

/** One thread's index line and body: the operator's post and Hide Bot's reply, which may name sessions. */
export function threadOf(number: number, text: string, reply: string, mentions: unknown[], spawned: unknown[]): { line: unknown; body: unknown } {
  const at = POSTED + (number - 1) * 600_000;
  const repliedAt = at + 60_000;
  const line = {
    number, opener: { kind: "operator" }, at_ms: at, last_at_ms: repliedAt, last_reply_at_ms: repliedAt, agent: "claude", text, replies: 1, files: 0,
    preview: { kind: "text", text: reply }, last_reply: 2, seen: 2, spawned,
  };
  const body = {
    schema_version: 1,
    number,
    head: { item: 1, text, mentions: [], attachments: [], at_ms: at },
    conversation: { generation: 1, dropped: 0, next_id: 3, items: [
      { kind: "reply", id: 2, agent: "claude", text: reply, at_ms: repliedAt, state: "done", thought_ms: null, mentions, missions: [] },
    ] },
    queued: [],
  };
  return { line, body };
}

/**
 * Thread 1: the operator's post, and a reply naming `other`, a session the thread did not start; with `second`, a
 * thread 2 that started nothing.
 */
function threadFiles(other: string, second: boolean): { index: string; bodies: string[] } {
  const first = threadOf(
    1,
    "1.3.1 릴리스 준비됐어?",
    `세션을 띄웠어요. 설치 화면은 @session(${other} Agent one)에서 보고 있어요.`,
    [{ pane_id: other, name: "Agent one", agent_kind: "claude", mark: null }],
    Array.from({ length: SPAWNS }, (_, at) => ({ intent: intent(at), at_ms: POSTED + at })),
  );
  const made = second ? [first, threadOf(2, "릴리스 노트 초안 봐 줘", "초안은 아직 없어요.", [], [])] : [first];
  const index = { schema_version: 1, next_number: made.length + 1, lines: made.map((thread) => thread.line) };
  return { index: JSON.stringify(index), bodies: made.map((thread) => JSON.stringify(thread.body)) };
}

/** Every agent session the engine saved in `stateDir`'s `engine/session.json`. */
function savedAgentSessions(stateDir: string): string[] {
  type Saved = { workspaces: { tabs: { panes: { agent?: { session?: string } | null }[] }[] }[] };
  const saved = JSON.parse(fs.readFileSync(path.join(stateDir, "engine", "session.json"), "utf8")) as Saved;
  return saved.workspaces.flatMap((workspace) => workspace.tabs.flatMap((tab) => tab.panes.flatMap((pane) => pane.agent?.session ?? [])));
}

export type AgentRunner = Awaited<ReturnType<typeof agentPane>>;
export type Stack = { page: Page; engine: AgentFixture; daemon: Daemon; agent: AgentRunner | null };

/** Thread files written as the core keeps them: its index and each thread's body, numbered from 1. */
export type ThreadFiles = { index: string; bodies: string[] };

/**
 * Hide Bot on, and with `thread` its thread 1 and spawns, and with `second` a thread 2 beside it: both shell panes run
 * the stand-in agent, the second thread 1's live session on the session it reported, whose `hide` runs come back as
 * `agent`, and with `bothLive` the first pane's agent is a session thread 1 started too. Without `thread`, `seeded` is
 * written as Hide's threads instead.
 */
export async function startRooms(page: Page, name: string, thread: boolean, second = false, seeded: ThreadFiles | null = null, bothLive = false): Promise<Stack> {
  const engine = await startFixture({ agents: false });
  // The project's folder as the core spells it, as `openProject` registered it: a spawn the core records holds that
  // spelling, `/` between names on Windows too, and a session's card finds its project by it.
  const repo = toPage(fs.realpathSync.native(path.join(engine.root, "fixture")));
  const first = await startHided(engine, name);
  const [other, live] = engine.panes;
  let agent: AgentRunner | null = null;
  if (thread) {
    await agentPane(engine, first.stateDir, other);
    agent = await agentPane(engine, first.stateDir, live);
  }
  const daemon = await first.restart((stateDir) => {
    // The first daemon has ended: what its engine saved is what the next one restores, so each agent's reported
    // session is in it however the daemon ended (#3505).
    if (thread) {
      const saved = savedAgentSessions(stateDir);
      for (const pane of [other, live]) {
        const reported = fs.readFileSync(reportedMarker(engine.root, pane), "utf8");
        if (!saved.includes(reported)) throw new Error(`the first daemon's saved session lacks ${pane}'s reported agent session; it saved ${JSON.stringify(saved)}`);
      }
    }
    fs.mkdirSync(path.join(stateDir, "desk", "threads"), { recursive: true });
    fs.writeFileSync(path.join(stateDir, "desk", "desk.json"), deskStore());
    if (!thread && seeded) {
      fs.writeFileSync(path.join(stateDir, "desk", "threads", "index.json"), seeded.index);
      seeded.bodies.forEach((body, at) => fs.writeFileSync(path.join(stateDir, "desk", "threads", `${at + 1}.json`), body));
    }
    if (!thread) return;
    const also = bothLive ? { pane: other, session: fs.readFileSync(reportedMarker(engine.root, other), "utf8") } : null;
    seedLedger(stateDir, ledger(first.node, live, repo, fs.readFileSync(reportedMarker(engine.root, live), "utf8"), also));
    const { index, bodies } = threadFiles(other, second);
    fs.writeFileSync(path.join(stateDir, "desk", "threads", "index.json"), index);
    bodies.forEach((body, at) => fs.writeFileSync(path.join(stateDir, "desk", "threads", `${at + 1}.json`), body));
  });
  // The restarted core reads its panes' agents and their sessions from the engine's saved session and the holders it
  // adopts, after `restart` returns; until it has read the live session's, `hide` run as that agent is refused
  // `native_identity_required`.
  if (thread) {
    const session = fs.readFileSync(reportedMarker(engine.root, live), "utf8");
    await useControl(await connectStateDir(daemon.stateDir), (control) =>
      control.until((rest) => startedAgentIn(rest, live)?.session_id === session || undefined, `${live} on its reported native session, read by the restarted core`, 30_000));
  }
  await page.goto("about:blank");
  await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
  await enterWorkspace(page, "fixture");
  return { page, engine, daemon, agent };
}
