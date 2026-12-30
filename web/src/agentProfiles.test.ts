import { afterEach, describe, expect, it } from "vitest";
import { setAgentCopies } from "./agentAdapters";
import { catalogFor } from "./agentPicker";
import { agentProfilesView, preselectedProfile, signInStart, startItems } from "./agentProfiles";
import type { AgentUsage, LimitCell } from "./generated/hided-ws";
import type { AgentProfileWire, MachineAgentProfiles, SnapshotRest } from "./snapshot";
import type { StartTarget, StartTargets } from "./startTargets";

const NOW = 1_800_000_000_000;

function wire(id: string, fields: Partial<AgentProfileWire> = {}): AgentProfileWire {
  return { id, kind: "claude-code", name: id, account: `/accounts/${id}`, program: null, env_keys: [], version: 1, install: "own", folder: `/accounts/${id}`, hook: null, skill: null, startable: true, login: null, ...fields };
}

function weekly(used: number): LimitCell {
  return { state: "reading", freshness: "fresh", observed_at_ms: NOW, value: { windows: [{ kind: "weekly", scope: { kind: "all" }, outcome: { state: "open", used_percent: used, resets_at_s: NOW / 1000 + 3600 } }] } };
}

const machine = (profiles: AgentProfileWire[]): MachineAgentProfiles => ({ state: "listed", version: 1, profiles, defaults: {} });

describe("agentProfilesView", () => {
  it("shows each account's usage left once and a dash where another row holds the account (B23)", () => {
    const usage: AgentUsage = {
      agent: "claude",
      limits: weekly(60),
      consumption: { state: "unsupported" },
      profiles: [{ id: "work", limits: weekly(28.4) }, { id: "gateway", shared: true }, { id: "fresh", limits: { state: "loading" } }],
    };
    const view = agentProfilesView(machine([wire("work"), wire("gateway", { account: null, program: "claude-gateway" }), wire("fresh")]), "claude-code", "Claude Code", usage, NOW)!;
    expect(view.profiles.map((row) => [row.id, row.usageLeft])).toEqual([
      ["default", 40],
      ["work", 72],
      ["gateway", "shared"],
      ["fresh", null],
    ]);
  });

  it("reads each profile's sign-in and its program's folder warning from its machine (B10, B25)", () => {
    const view = agentProfilesView(machine([wire("new", { login: "signed_out" }), wire("odd", { login: "unknown" }), wire("gate", { wrapper_folder: true }), wire("old")]), "claude-code", "Claude Code")!;
    expect(view.profiles.map((row) => [row.id, row.login, row.wrapperFolder])).toEqual([
      ["default", null, false],
      ["new", "signed_out", false],
      ["odd", "unknown", false],
      ["gate", null, true],
      ["old", null, false],
    ]);
  });

  it("leaves a device's rows without usage, which is read on this machine alone", () => {
    const view = agentProfilesView(machine([wire("work")]), "claude-code", "Claude Code")!;
    expect(view.profiles.every((row) => row.usageLeft === null)).toBe(true);
  });
});

describe("signInStart", () => {
  const checkout = (deviceId: string, path: string, primary: boolean, disabled: StartTarget["disabled"] = null): StartTarget => ({
    key: `checkout:${deviceId}:${path}`, deviceId, label: path, disabled, kind: "checkout", checkoutPath: path, workspaceId: path, checkoutId: path, branch: "main", primary,
  });
  const targets = (defaultKey: string | null, ...items: StartTarget[]): StartTargets => ({
    groups: ["mac", "box"].map((deviceId) => ({ deviceId, deviceLabel: deviceId, connected: true, projects: [], items: items.filter((item) => item.deviceId === deviceId) })),
    frontDeviceId: "mac", defaultKey, currentKey: null,
  });

  it("starts the profile's agent where a start over Settings would, on the profile's own machine (B10)", () => {
    const all = targets("checkout:mac:/blog", checkout("mac", "/site", true), checkout("mac", "/blog", true), checkout("box", "/srv", false), checkout("box", "/api", true));
    expect(signInStart(all, "mac", "claude-code")).toEqual({ provider: "claude", checkoutPath: "/blog" });
    // Another machine's default is not this one's: its main checkout is.
    expect(signInStart(all, "box", "codex")).toEqual({ provider: "codex", checkoutPath: "/api" });
  });

  it("leaves it to the start panel where the machine has no checkout to start in", () => {
    expect(signInStart(targets(null, checkout("box", "/srv", true, "not_connected")), "box", "claude-code")).toBeNull();
    expect(signInStart(targets(null), "mac", "claude-code")).toBeNull();
  });
});

describe("startItems", () => {
  afterEach(() => setAgentCopies(undefined));
  const usage = {
    nodes: [{ node: "mac", agents: [{ agent: "claude", limits: weekly(60), consumption: { state: "unsupported" }, profiles: [{ id: "work", limits: weekly(28.4) }, { id: "work-too", shared: true, limits: weekly(28.4) }, { id: "gateway", shared: true }, { id: "fresh", limits: { state: "loading" } }] }] }],
  } as unknown as Parameters<typeof startItems>[2];
  const rest = (profiles: AgentProfileWire[]) =>
    ({ navigator: { devices: [{ id: "mac", kit: { profiles: machine(profiles) } }, { id: "box", kit: { profiles: machine(profiles) } }] } }) as unknown as SnapshotRest;
  const claude = (menu: ReturnType<typeof startItems>) => menu.items.filter((item) => item.kind === "claude").map((item) => [item.profile, item.name, item.left]);

  it("lists each agent's built-in item and then its profiles, with the percent left of each item's account and none for an account it cannot read (B2, B3)", () => {
    const menu = startItems(rest([wire("work"), wire("work-too", { account: "/accounts/work" }), wire("gateway", { account: null, program: "claude-gateway" }), wire("fresh")]), "mac", usage, NOW);
    // Two items of one account show that account's figure twice; the default account's wrapper shows the agent's own.
    expect(claude(menu)).toEqual([["default", null, 40], ["work", "work", 72], ["work-too", "work-too", 72], ["gateway", "gateway", 40], ["fresh", "fresh", null]]);
    expect(menu).toMatchObject({ showLeft: true, listed: true });
    // An agent with no profile is its built-in item alone.
    expect(menu.items.filter((item) => item.kind === "codex")).toEqual([{ kind: "codex", profile: "default", name: null, badge: null, version: null, left: null }]);
  });

  it("names the built-in item by whose it is beside others, and marks each item but the one a start uses by itself", () => {
    const listed = machine([wire("work")]);
    const items = (over: Partial<typeof listed>) => {
      const state = { navigator: { devices: [{ id: "mac", kit: { profiles: { ...listed, ...over } } }] } } as unknown as SnapshotRest;
      return startItems(state, "mac", usage, NOW).items.filter((item) => item.kind === "claude").map((item) => [item.name, item.badge]);
    };
    const who = { "claude-code": { default: { name: "me@example.com" } } };
    expect(items({ who })).toEqual([["me@example.com", null], ["work", "work"]]);
    // The mark follows the operator's default; one of a machine that cannot say whose the built-in account is still says it is another.
    expect(items({ who, defaults: { "claude-code": "work" } })).toEqual([["me@example.com", "me@example.com"], ["work", null]]);
    expect(items({ defaults: { "claude-code": "work" } })).toEqual([[null, "default"], ["work", null]]);
    // The one account of an agent has nothing to be told from.
    expect(items({ who, profiles: [] })).toEqual([[null, null]]);
  });

  it("is the agent names alone while the machine lists no profile, and has no figure for a device (B1, B6)", () => {
    const none = startItems(rest([]), "mac", usage, NOW);
    expect(none.showLeft).toBe(false);
    expect(none.items.every((item) => item.name === null && item.profile === "default")).toBe(true);
    // The usage read is this machine's: a device's items carry none.
    expect(claude(startItems(rest([wire("work")]), "box", usage, NOW))).toEqual([["default", null, null], ["work", "work", null]]);
    // A machine whose profiles were never read lists the built-in items and names no profile for a start.
    expect(startItems({ navigator: { devices: [{ id: "old" }] } } as unknown as SnapshotRest, "old", null, NOW)).toMatchObject({ showLeft: false, listed: false });
  });

  it("offers a copy with a folder of its own as an agent of its own, only on a machine that has it (mission-187)", () => {
    setAgentCopies([
      { id: "mine", name: "Mine", based_on: "claude-code", start: "starts" },
      { id: "plain", name: "Plain", based_on: "claude-code", start: "no_folder" },
    ]);
    const own = wire("file-mine", { kind: "mine", name: "Mine", version: 7 });
    const state = {
      navigator: { devices: [{ id: "mac", kit: { profiles: machine([wire("work"), own]) } }, { id: "box", kit: { profiles: machine([wire("work")]) } }] },
      status: { start_profiles: { project: { device_id: "mac", root: "/project", profiles: { "claude-code": "work" } } } },
    } as unknown as SnapshotRest;
    const copies = (deviceId: string) => startItems(state, deviceId, usage, NOW).items.filter((item) => ["mine", "plain"].includes(item.kind));
    expect(copies("mac")).toEqual([{ kind: "mine", profile: "file-mine", name: null, badge: null, version: 7, left: null }]);
    expect(copies("box")).toEqual([]);
    expect(claude(startItems(state, "mac", usage, NOW)).map(([id]) => id)).toEqual(["default", "work"]);
    // It runs as itself whatever the project chose for the agent it copies, and offers the models read in its own folder.
    expect(preselectedProfile(state, "mac", "project", "mine")).toBe("file-mine");
    const lists = { providers: [{ agent: "claude-code", state: "ready", models: ["base"], profile_models: [{ profile: "file-mine", version: 7, models: ["own"] }] }] } as unknown as Parameters<typeof catalogFor>[0];
    expect(catalogFor(lists, "mine", { id: "file-mine", version: 7 }, null, null)).toMatchObject({ state: "ready", models: ["own"] });
  });

  it("preselects the core's final automatic choice without repeating its priority (D-03)", () => {
    const state = {
      status: { start_profiles: { project: { device_id: "mac", root: "/project", profiles: { "claude-code": "p-new" } } } },
    } as unknown as SnapshotRest;
    expect(preselectedProfile(state, "mac", "project", "claude")).toBe("p-new");
    expect(preselectedProfile(state, "mac", "project", "codex")).toBe("default");
    expect(preselectedProfile(state, "other", "project", "claude")).toBe("default");
  });
});
