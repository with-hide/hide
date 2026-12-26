import { afterEach, expect, it } from "vitest";
import { addAgentPrompt, addedRows, unableAgents } from "./addedAgents";
import { setAgentCopies } from "./agentAdapters";
import { agentLogo, agentMarkOf, setAddedLogos } from "./agentLogos";
import { initializeInterfaceI18n } from "./i18n/instance";
import type { AddedAgent, AgentCopy, MachineAgentProfiles } from "./snapshot";

const t = initializeInterfaceI18n("en").getFixedT(null, "translation");
const added = (id: string, over: Partial<AddedAgent> = {}): AddedAgent => ({ id, name: id.toUpperCase(), file: `${id}.toml`, path: `/h/${id}.toml`, talk: { test: "passed", reason: null, cause: null }, on: true, ...over });

afterEach(() => {
  setAddedLogos(undefined);
  setAgentCopies(undefined);
});

it("says on a copy's row what its file lacks to be started, and what a started copy still waits for (mission-187)", () => {
  const copy = (id: string, start: AgentCopy["start"], based_on = "pi"): AgentCopy => ({ id, name: id, based_on, start });
  const copies = [copy("ready", "starts"), copy("away", "starts"), copy("new", "starts"), copy("plain", "no_folder"), copy("fixed", "base_unsupported", "omp")];
  setAgentCopies(copies);
  const profile = (id: string, state: string, why: unknown = null) => ({ id: `file-${id}`, kind: id, hook: { state, why, location: null, repairs: false } });
  const profiles = {
    state: "listed", version: 1, defaults: {},
    profiles: [profile("ready", "installed"), profile("away", "absent", { cause: "program_missing", value: "away-cli" }), profile("new", "absent", { cause: "not_created_yet", value: "/h/.new" })],
  } as unknown as MachineAgentProfiles;
  const definitions = { rejected: [{ file: "bad.toml", path: "/h/bad.toml", reason: "bad.toml: name is missing" }], unreadable: null, set_aside: [], set_aside_total: 0, copies, added: copies.map((one) => added(one.id, { talk: null })) };
  const said = addedRows(definitions, profiles, t).map((row) => (row.kind === "agent" ? [row.agent.id, row.start] : [row.file, row.reason]));
  expect(said).toEqual([
    ["ready", null],
    ["away", expect.stringContaining("away-cli")],
    ["new", expect.stringContaining("/h/.new")],
    ["plain", expect.stringContaining("home")],
    ["fixed", "Hide knows it in a pane, but can't start a copy of omp."],
    ["bad.toml", "bad.toml: name is missing"],
  ]);
});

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
  // A copy draws the picture its own file names, and its base's mark without one.
  setAgentCopies([{ id: "claw", name: "Claw", based_on: "codex", start: "starts" }]);
  expect(agentMarkOf("claw")).toMatchObject({ logo: "data:image/png;base64,AAAA", label: "Claw" });
  setAddedLogos(undefined);
  expect(agentMarkOf("claw")?.id).toBe("codex");
});

it("fills the name into the request Hide Bot is asked, as written", () => {
  const prompt = addAgentPrompt("  Hermes <beta> ", t);
  expect(prompt.startsWith("Add an agent to Hide: Hermes <beta>. Read `hide guide adding-an-agent`")).toBe(true);
  expect(prompt).toContain("`hide agent catalog`");
});
