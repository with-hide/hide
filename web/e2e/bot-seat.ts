// Install the stand-in bot adapter in the isolated daemon's home before it restarts.
// A plain post gets a reply. Only the mission spec sends an "exercise" prompt.
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { toPage } from "../../desktop/src/main/wirePath";
import { bundledExecutable } from "./bundled-app";
import { fixtureExecutable, fixtureProgram } from "./platform-fixture";
import type { AgentFixture } from "./engine-fixture";
import type { Daemon } from "./hided-fixture";
import { connectControl, useControl } from "./hided-control.mjs";

/** A desk store with Hide Bot on, on Claude Code, as an earlier Desk wrote it. */
export function deskStore(): string {
  return JSON.stringify({
    schema_version: 1,
    selection: { agent: "claude", model: null, effort: null },
    settings: { enabled: true, default_agent: "claude", location: "desk", cap: 8 },
    conversation: { generation: 1, dropped: 0, next_id: 1, items: [] },
    sessions: [],
    choices: [],
    read: true,
    changed_at_ms: 1,
  });
}

/** The snapshot's `desk` section as far as a seat's readiness reads it. */
type DeskAgents = { agents: { id: string; state: string }[] };

export async function prepareBotSeat(engine: AgentFixture, first: Daemon) {
  const seat = installBotSeat(engine, first.home);
  const daemon = await first.restart((stateDir) => seedDeskStore(stateDir));
  try {
    await botSeatReady(daemon, { firstRun: true });
    return { daemon, seat };
  } catch (error) {
    daemon.stop();
    throw error;
  }
}

/** The agents a stand-in can sit in for, by the adapter Desk installs for each. */
const ADAPTERS = { claude: "@agentclientprotocol/claude-agent-acp", codex: "@agentclientprotocol/codex-acp" } as const;

/**
 * The stand-in seat installed in `home` as Desk installs `agent`'s adapter, before a daemon starts there; answers the
 * folder it exchanges files in.
 */
export function installBotSeat(engine: AgentFixture, home: string, agent: keyof typeof ADAPTERS = "claude"): string {
  const repo = toPage(fs.realpathSync.native(path.join(engine.root, "fixture")));
  const name = ADAPTERS[agent];
  const version = JSON.parse(fs.readFileSync(`../contracts/desk-adapters/${agent}/package.json`, "utf8")).dependencies[name];
  const lock = fs.readFileSync(`../contracts/desk-adapters/${agent}/package-lock.json`);
  const digest = createHash("sha256").update(lock).digest("hex").slice(0, 16);
  const dir = path.join(home, ".hide", "desk-adapters", `${agent}-${version}-${digest}`);
  const pkg = path.join(dir, "node_modules", name);
  // Desk starts the seat with the account environment. On Windows its
  // USERPROFILE can differ from home. Exchange files beside the
  // temporary adapter so neither process has to guess the other's home.
  const seat = path.join(pkg, "dist");
  fs.mkdirSync(seat, { recursive: true });
  // Read from the web or the desktop package folder alike: both stand beside `contracts` and `web`.
  fs.copyFileSync("../web/e2e/bot-mission-seat.cjs", path.join(seat, "index.js"));
  fs.writeFileSync(path.join(seat, "fixture.json"), JSON.stringify({ cli: bundledExecutable("hide"), repo }));
  fs.writeFileSync(path.join(pkg, "package.json"), JSON.stringify({ name, version }));
  fs.writeFileSync(path.join(dir, ".hide-installed"), "");
  fs.copyFileSync(process.execPath, path.join(engine.root, "bin", fixtureExecutable("node")));
  return seat;
}

type KitDevice = { id: string; kind: string; kit?: { agents: { id: string; availability: string }[] } };

/**
 * A second agent for the bot beside Claude Code, Codex with the same stand-in, ready to be picked: installed while the
 * daemon is down (`daemon.restart`), then turned on for its machine as Settings › Agents does. Answers its folder.
 */
export async function addCodexSeat(engine: AgentFixture, running: Daemon): Promise<{ daemon: Daemon; seat: string }> {
  let seat = "";
  const daemon = await running.restart(() => {
    fixtureProgram(path.join(engine.root, "bin"), "codex", 'console.log("codex-cli 0.174.0");');
    seat = installBotSeat(engine, running.home, "codex");
  });
  await useControl(await connectControl({ ...daemon, clientKind: "web" }), async (control) => {
    // Turned on only once the kit found it.
    const found = (devices: KitDevice[] | undefined) => devices?.find((device) => device.kit?.agents.some((agent) => agent.id === "codex" && agent.availability === "available"));
    const { id } = await control.until((rest) => found((rest.navigator as { devices?: KitDevice[] } | undefined)?.devices), "codex found");
    control.send("kit_agent_set", { device_id: id, agent: "codex", enabled: true });
    await control.until((_: unknown, { desk }: { desk?: unknown }) => (desk as DeskAgents | null)?.agents.some((agent) => agent.id === "codex" && agent.state === "ready"), "codex ready", 60_000); // wait-ok: the kit's pass reads the agent it turned on
  });
  return { daemon, seat };
}

/** The agent on `daemon` asks before each command, as 권한 `물어보기` has it. */
export const asksFirst = async (daemon: Daemon) => useControl(await connectControl({ ...daemon, clientKind: "web" }), async (control) => control.send("agent_permission_set", { device_id: daemon.node, agent: "claude", mode: "ask" }));

/** What a seat's next message has it do in place of a plain reply: ask leave to run a command, ask the operator and write on a moment later, say half of a reply and the rest once [`goOn`] says so, work on with no end, run `hide` commands and say something, fail, end with nothing, or have its process end once [`die`] says so. */
export type SeatTurn = { run: string; options: { optionId: string; name: string; kind: string }[] } | { ask: string; choices: string[]; /** Its card is all there is: the turn ends without a word, as a bot is told to. */ only?: true } | { half: string; rest: string } | { goesOn: true } | { hide: string[][]; says: string } | { fails: string; /** What the agent adds to its refusal, such as which one it is. */ data?: Record<string, unknown> } | { nothing: true } | { dies: true };

/** Has the stand-in at `seat` do `turn` for the next message it is handed, once (`bot-mission-seat.cjs`). */
export function nextTurn(seat: string, turn: SeatTurn): void {
  fs.writeFileSync(path.join(seat, "next-turn.json"), JSON.stringify(turn));
}

/** Lets the turn given `half` say the rest and end. */
export function goOn(seat: string): void {
  fs.writeFileSync(path.join(seat, "go-on"), "");
}

/** Ends every bot's room of a daemon that is down, with the agent in it, as the computer's restart does: what they did is cut, not gone on with. */
export function cutRooms(stateDir: string): void {
  const folder = path.join(stateDir, "bot-rooms");
  if (!fs.existsSync(folder)) return;
  for (const name of fs.readdirSync(folder).filter((file) => file.endsWith(".json"))) {
    const record = JSON.parse(fs.readFileSync(path.join(folder, name), "utf8")) as { holder: { pid: number } | null; program: { pid: number } | null };
    for (const one of [record.holder, record.program]) {
      try {
        if (one) process.kill(one.pid, "SIGKILL");
      } catch (error) {
        // The one ended with the other.
        if ((error as NodeJS.ErrnoException).code !== "ESRCH") throw error;
      }
    }
  }
}

/** Ends the process of the turn given `dies`. */
export function die(seat: string): void {
  fs.writeFileSync(path.join(seat, "die"), "");
}

/** Whether the seat at `seat` was handed the message `nextTurn` waited for; one that was not does nothing special for its next. For a daemon that is down. */
export function tookTurn(seat: string): boolean {
  const file = path.join(seat, "next-turn.json");
  if (!fs.existsSync(file)) return true;
  fs.unlinkSync(file);
  return false;
}

/** Hide Bot on, on Claude Code, in the state folder `stateDir` before its daemon starts. */
export function seedDeskStore(stateDir: string): void {
  fs.mkdirSync(path.join(stateDir, "desk", "threads"), { recursive: true });
  fs.writeFileSync(path.join(stateDir, "desk", "desk.json"), deskStore());
}

/**
 * Waits for the daemon's bot seat to be ready. A home with no kit record (`firstRun`) is first asked the first-run agent
 * choice, answered with Claude Code; a desktop fixture's home has its record and asks nothing, so Claude Code is turned
 * on for its machine `node` as Settings › Agents does. A `restarted` daemon holds its record and refuses a message until
 * it has read its agent again.
 */
export async function botSeatReady(daemon: Pick<Daemon, "origin" | "token">, how: { firstRun: true } | { node: string } | { restarted: true }): Promise<void> {
  await useControl(await connectControl({ ...daemon, clientKind: "web" }), async (control) => {
    const onboarding = (rest: Record<string, unknown>) => (rest.ui_state as { agent_onboarding?: string })?.agent_onboarding;
    if ("firstRun" in how) {
      await control.until((rest) => onboarding(rest) === "pending", "kit installed");
      control.send("agent_onboarding_apply", { agents: ["claude-code"], finish: true });
      await control.until((rest) => onboarding(rest) === "done", "onboarding");
    } else if ("node" in how) {
      control.send("kit_agent_set", { device_id: how.node, agent: "claude-code", enabled: true });
    }
    const ready = (_: unknown, { desk }: { desk?: unknown }) => (desk as DeskAgents | null)?.agents.some((agent) => agent.id === "claude" && agent.state === "ready");
    if (!("node" in how)) await control.until(ready, "bot seat ready");
    else await control.until(ready, "bot seat ready", 90_000); // wait-ok: the kit's first pass reads the agent it turned on
  });
}
