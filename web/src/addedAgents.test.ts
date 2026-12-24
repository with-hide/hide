import { afterEach, expect, it } from "vitest";
import { addAgentPrompt, unableAgents } from "./addedAgents";
import { agentLogo, agentMarkOf, setAddedLogos } from "./agentLogos";
import { initializeInterfaceI18n } from "./i18n/instance";
import type { AddedAgent } from "./snapshot";

const t = initializeInterfaceI18n("en").getFixedT(null, "translation");
const added = (id: string, over: Partial<AddedAgent> = {}): AddedAgent => ({ id, name: id.toUpperCase(), file: `${id}.toml`, path: `/h/${id}.toml`, talk: { test: "passed", reason: null, cause: null }, on: true, ...over });

afterEach(() => setAddedLogos(undefined));

it("dims in a bot's agent menu only an added agent that is on and cannot talk: no [acp], a failed test or one Hide could not run (mission-164)", () => {
  const definitions = {
    rejected: [],
    unreadable: null, set_aside: [], set_aside_total: 0,
    added: [
      added("ok"),
      added("slow", { talk: { test: "pending", reason: null, cause: null } }),
      added("mute", { talk: null }),
      added("broken", { talk: { test: "failed", reason: "it did not answer initialize", cause: null } }),
      added("gone", { talk: { test: "untested", reason: "gone-cli", cause: "program_missing" } }),
      added("off", { talk: { test: "untested", reason: null, cause: "switched_off" }, on: false }),
    ],
  };
  expect(unableAgents(definitions, t)).toEqual([
    { id: "mute", label: "MUTE", reason: "Can't talk" },
    { id: "broken", label: "BROKEN", reason: "it did not answer initialize" },
    { id: "gone", label: "GONE", reason: "Hide didn't find gone-cli on this computer." },
  ]);
  expect(unableAgents(undefined, t)).toEqual([]);
});

it("draws the picture an added agent's file names, and never a picture in place of a built-in agent's own mark (mission-164)", () => {
  expect(agentMarkOf("claw")).toBeNull();
  setAddedLogos({ claw: "data:image/png;base64,AAAA", codex: "data:image/png;base64,BBBB" });
  expect(agentMarkOf("claw")).toEqual({ id: "claw", logo: "data:image/png;base64,AAAA", label: "claw", plated: false });
  expect(agentLogo("claw")).toBe("data:image/png;base64,AAAA");
  expect(agentLogo("codex")).not.toBe("data:image/png;base64,BBBB");
});

it("fills the name into the request Hide Bot is asked, as written", () => {
  const prompt = addAgentPrompt("  Hermes <beta> ", t);
  expect(prompt.startsWith("Add an agent to Hide: Hermes <beta>. Read `hide guide adding-an-agent`")).toBe(true);
  expect(prompt).toContain("`hide agent catalog`");
});
