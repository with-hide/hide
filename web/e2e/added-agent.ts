// An agent the operator adds with a definition file, for an e2e daemon: the file in the home's `.hide/agents`
// with `[acp] run`, and the program it names on the fixture's PATH, installed as npm installs a command.
import fs from "node:fs";
import path from "node:path";
import type { DeskSection } from "../src/snapshot";
import type { EngineServer } from "./engine-fixture";
import { connectControl, useControl } from "./hided-control.mjs";
import type { Daemon } from "./hided-fixture";
import { fixtureNpmCommand } from "./platform-fixture";

/** The kind the file adds and the name it is listed under. */
export const ADDED = { id: "echo", name: "Echo Agent" };

/** Writes the definition file and its program; the daemon reads the file at its next start. */
export function installAddedAgent(engine: Pick<EngineServer, "root">, home: string): void {
  const agents = path.join(home, ".hide", "agents");
  fs.mkdirSync(agents, { recursive: true });
  fs.writeFileSync(path.join(agents, `${ADDED.id}.toml`), [
    "schema = 1",
    `id = "${ADDED.id}"`,
    `name = "${ADDED.name}"`,
    'executables = ["echo-agent"]',
    'hooks = "none"',
    "",
    "[acp]",
    'run = ["echo-agent", "--acp"]',
    "",
  ].join("\n"));
  fixtureNpmCommand(path.join(engine.root, "bin"), "echo-agent", fs.readFileSync(path.resolve("e2e", "echo-agent.cjs"), "utf8"));
}

/** Waits until Hide Bot lists the added agent with its program in place. */
export async function addedAgentReady(daemon: Daemon): Promise<void> {
  await useControl(await connectControl({ ...daemon, clientKind: "web" }), (control) =>
    control.until((_, { desk }) => (desk as DeskSection | null)?.agents.some((agent) => agent.id === ADDED.id && agent.state === "ready"), "the added agent ready"));
}

/**
 * Writes one more definition file into the home's `.hide/agents`: `run` its `[acp] run`, or none for an agent Hide Bot
 * cannot talk to. The daemon reads it at its next start, or when Settings › Agents opens.
 */
export function writeDefinition(home: string, id: string, name: string, run: string[] | null): void {
  const agents = path.join(home, ".hide", "agents");
  fs.mkdirSync(agents, { recursive: true });
  fs.writeFileSync(path.join(agents, `${id}.toml`), [
    "schema = 1",
    `id = "${id}"`,
    `name = "${name}"`,
    `executables = ["${id}"]`,
    'hooks = "none"',
    ...(run ? ["", "[acp]", `run = ${JSON.stringify(run)}`] : []),
    "",
  ].join("\n"));
}
