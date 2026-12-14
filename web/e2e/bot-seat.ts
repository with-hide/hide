// Install the stand-in bot adapter in the isolated daemon's home before it restarts.
// A plain post gets a reply. Only the mission spec sends an "exercise" prompt.
import fs from "node:fs";
import path from "node:path";
import { toPage } from "../../desktop/src/main/wirePath";
import { bundledExecutable } from "./bundled-app";
import { deskStore } from "./hide-bot-stack";
import { fixtureExecutable } from "./platform-fixture";
import type { AgentFixture } from "./engine-fixture";
import type { DeskSection } from "../src/snapshot";
import type { Daemon } from "./hided-fixture";
import { connectControl, useControl } from "./hided-control.mjs";

export async function prepareBotSeat(engine: AgentFixture, first: Daemon) {
  const repo = toPage(fs.realpathSync.native(path.join(engine.root, "fixture")));
  const name = "@agentclientprotocol/claude-agent-acp";
  const version = JSON.parse(fs.readFileSync("../contracts/desk-adapters/claude/package.json", "utf8")).dependencies[name];
  const dir = path.join(first.home, ".hide", "desk-adapters", "claude-" + version);
  const pkg = path.join(dir, "node_modules", name);
  // Desk starts the seat with the account environment. On Windows its
  // USERPROFILE can differ from first.home. Exchange files beside the
  // temporary adapter so neither process has to guess the other's home.
  const seat = path.join(pkg, "dist");
  fs.mkdirSync(seat, { recursive: true });
  fs.copyFileSync("../web/e2e/bot-mission-seat.cjs", path.join(seat, "index.js"));
  fs.writeFileSync(path.join(seat, "fixture.json"), JSON.stringify({ cli: bundledExecutable("hide"), repo }));
  fs.writeFileSync(path.join(pkg, "package.json"), JSON.stringify({ name, version }));
  fs.writeFileSync(path.join(dir, ".hide-installed"), "");
  fs.copyFileSync(process.execPath, path.join(engine.root, "bin", fixtureExecutable("node")));
  const daemon = await first.restart((stateDir) => {
    fs.mkdirSync(path.join(stateDir, "desk", "threads"), { recursive: true });
    fs.writeFileSync(path.join(stateDir, "desk", "desk.json"), deskStore());
  });
  try {
    await useControl(await connectControl({ ...daemon, clientKind: "web" }), async (control) => {
      const onboarding = (rest: Record<string, unknown>) => (rest.ui_state as { agent_onboarding?: string })?.agent_onboarding;
      await control.until((rest) => onboarding(rest) === "pending", "kit installed");
      control.send("agent_onboarding_apply", { agents: ["claude-code"], finish: true });
      await control.until((rest) => onboarding(rest) === "done", "onboarding");
      await control.until((_, { desk }) => (desk as DeskSection | null)?.agents.some((agent) => agent.id === "claude" && agent.state === "ready"), "bot seat ready");
    });
    return { daemon, seat };
  } catch (error) {
    daemon.stop();
    throw error;
  }
}
