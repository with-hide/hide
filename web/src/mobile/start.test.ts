import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { initializeInterfaceI18n } from "../i18n/instance";
import { noticeText, type ServerFrame, type StartCatalog } from "./protocol";
import { setAgentCopies } from "../agentAdapters";
import { NO_CHOICE, delegateSelection, mayHaveStarted, selectionOf, startAccount, startChoices, startDevices, startFailure, startProblem } from "./start";
import { CLOSED_SHEET, applyFrame, patch, usePhone } from "./store";

/** The frame hided/src/mobile/start.rs sends, as its own test builds it, with a main checkout listed after another of its project. */
const FRAME = `{
  "type": "start_catalog",
  "targets": [
    {"id": "c2", "device_id": "local", "place": "hide · prd/a", "project": "hide", "project_id": "w1", "branch": "prd/a", "main": false, "device_label": null, "connected": true},
    {"id": "c1", "device_id": "local", "place": "hide · main", "project": "hide", "project_id": "w1", "branch": "main", "main": true, "device_label": null, "connected": true},
    {"id": "c4", "device_id": "local", "place": "notes", "project": "notes", "project_id": "w2", "branch": null, "main": true, "device_label": null, "connected": true},
    {"id": "rc1", "device_id": "mini", "place": "contong · main", "project": "contong", "project_id": "rw1", "branch": "main", "main": true, "device_label": "mini", "connected": false}
  ],
  "core_platform": "macos aarch64",
  "kinds": [
    {"id": "claude", "models": ["opus", "sonnet"]},
    {"id": "codex", "models": []}
  ],
  "remembered": {"kind": "codex", "models": {"claude": "sonnet"}}
}`;

const catalog = JSON.parse(FRAME) as StartCatalog;
const korean = initializeInterfaceI18n("ko").getFixedT(null, "translation");

describe("a copy with a folder of its own", () => {
  afterEach(() => setAgentCopies(undefined));

  it("is offered as an agent of its own where the machine has it, with the models its own folder lists (mission-187)", () => {
    setAgentCopies([{ id: "mine", name: "Mine", based_on: "claude-code", start: "starts" }]);
    const has = { ...catalog.targets[0]!, profiles: { mine: "Mine" } };
    const lacks = { ...catalog.targets[0]!, profiles: {} };
    const offers = (target: typeof has | typeof lacks) => startChoices(target).some((row) => row.id === "mine" && row.label === "Mine");
    expect([offers(has), offers(lacks)]).toEqual([true, false]);
    const sent: StartCatalog = { ...catalog, targets: [has], remembered: { kind: "mine", models: {} }, agents: [{ agent: "claude-code", device_id: null, state: "ready", models: ["base"], profile_models: [{ profile: "Mine", models: ["own"] }] }] as unknown as StartCatalog["agents"] };
    expect(selectionOf(sent, NO_CHOICE)).toMatchObject({ kind: "mine", catalog: { state: "ready", models: ["own"] } });
    expect(startAccount(has, "mine", null, 0)).toEqual({ profile: null, left: null });
    expect(selectionOf({ ...sent, targets: [lacks] }, NO_CHOICE).kind).toBe("claude");
  });
});

describe("startDevices", () => {
  it("lists each device's projects once, this Mac first, each with its main checkout first", () => {
    const devices = startDevices(catalog);
    expect(devices.map((device) => [device.deviceId, device.label, device.connected])).toEqual([["local", null, true], ["mini", "mini", false]]);
    expect(devices[0]!.projects.map((project) => [project.label, project.targets.map((target) => target.id)])).toEqual([["hide", ["c1", "c2"]], ["notes", ["c4"]]]);
    expect(devices[1]!.projects.map((project) => project.label)).toEqual(["contong"]);
  });

  it("keeps two projects of one name apart, and one id on two devices apart", () => {
    const twins: StartCatalog = { ...catalog, targets: [
      { id: "a", device_id: "local", place: "app · main", project: "app", project_id: "w1", branch: "main", main: true, device_label: null, connected: true },
      { id: "b", device_id: "local", place: "app · main", project: "app", project_id: "w2", branch: "main", main: true, device_label: null, connected: true },
      { id: "c", device_id: "mini", place: "app · main", project: "app", project_id: "w1", branch: "main", main: true, device_label: "mini", connected: true },
    ] };
    expect(startDevices(twins).map((device) => device.projects.length)).toEqual([2, 1]);
  });

  it("reads an older Mac's targets, which name no project, as a project each named by its place", () => {
    const older: StartCatalog = { ...catalog, targets: [
      { id: "c1", device_id: "local", place: "hide · main", device_label: null, connected: true },
      { id: "c2", device_id: "local", place: "hide · prd/a", device_label: null, connected: true },
    ] };
    const projects = startDevices(older)[0]!.projects;
    expect(projects.map((project) => [project.label, project.targets.map((target) => target.id)])).toEqual([["hide · main", ["c1"]], ["hide · prd/a", ["c2"]]]);
    expect(selectionOf(older, { ...NO_CHOICE, target: "c2" }).target?.branch).toBeUndefined();
  });

  it("lists nothing before the catalog arrives", () => {
    expect(startDevices(null)).toEqual([]);
  });
});

describe("selectionOf", () => {
  it("defaults to the first project's main checkout with the remembered kind and its model", () => {
    const selection = selectionOf(catalog, NO_CHOICE);
    expect(selection.target?.id).toBe("c1");
    expect(selection.project?.label).toBe("hide");
    expect(selection.kind).toBe("codex");
    // Codex lists no model: the model word is disabled on the default.
    expect(selection.catalog).toEqual({ state: "unavailable", reason: null });
    expect(selection.model).toBeNull();
  });

  it("follows a chosen checkout to its project", () => {
    expect(selectionOf(catalog, { ...NO_CHOICE, target: "c2" })).toMatchObject({ target: { id: "c2", branch: "prd/a" }, project: { label: "hide" } });
    expect(selectionOf(catalog, { ...NO_CHOICE, target: "rc1" }).project?.label).toBe("contong");
  });

  it("sends no model for a kind whose start takes none, even one remembered for it", () => {
    const unknown: StartCatalog = { ...catalog, remembered: { kind: "aider", models: { aider: "gpt-5" } } };
    expect(selectionOf(unknown, NO_CHOICE)).toMatchObject({ kind: "aider", model: null, catalog: null });
  });

  it("follows the operator's changes over the remembered choice", () => {
    const selection = selectionOf(catalog, { ...NO_CHOICE, target: "c1", kind: "claude" });
    expect(selection).toMatchObject({ kind: "claude", model: "sonnet" });
    expect(selection.target?.id).toBe("c1");
    expect(selectionOf(catalog, { ...NO_CHOICE, kind: "claude", model: "" }).model).toBeNull();
  });

  it("keeps a model the catalog no longer lists, and drops a target that left it", () => {
    expect(selectionOf(catalog, { ...NO_CHOICE, target: "gone", kind: "claude", model: "haiku" })).toMatchObject({ model: "haiku" });
    expect(selectionOf(catalog, { ...NO_CHOICE, target: "gone" }).target?.id).toBe("c1");
  });

  it("shows the remembered model while the catalog is missing", () => {
    const remembered: StartCatalog = { targets: catalog.targets, core_platform: catalog.core_platform, kinds: [], remembered: { kind: "claude", models: { claude: "opus" } } };
    const selection = selectionOf(remembered, NO_CHOICE);
    expect(selection).toMatchObject({ kind: "claude", model: "opus", catalog: { state: "unavailable" } });
    expect(selectionOf(null, NO_CHOICE)).toMatchObject({ target: null, kind: "claude", model: null, efforts: [] });
  });
});

// The frame of a computer that sends its own picker's lists and takes an effort (S1, S9): each machine's list and each profile's, by
// the desktop's rule. `FRAME` above is one from before it.
describe("the lists and the effort of a newer computer", () => {
  const list = (models: string[], runs: string, effort: string) => ({ models, model_labels: { opus: "Opus 5.6" }, cli_default_model: runs, model_efforts: { [runs]: { default: effort } } });
  const newer: StartCatalog = {
    ...catalog,
    targets: catalog.targets.map((target) => (target.project_id === "w2" ? { ...target, profiles: { claude: "work" } } : target)),
    kinds: [{ id: "claude", models: ["opus", "sonnet"], efforts: ["low", "high", "xhigh"] }, { id: "codex", models: [], efforts: ["low", "high"] }, { id: "grok", models: [], efforts: [] }],
    agents: [
      { agent: "claude-code", device_id: null, state: "ready", ...list(["opus", "sonnet"], "opus", "xhigh"), profile_models: [{ profile: "work", ...list(["glm"], "glm", "high") }] },
      { agent: "claude-code", device_id: "mini", state: "ready", ...list(["sonnet", "opus"], "sonnet", "low"), profile_models: [] },
    ],
    remembered: { kind: "claude", models: {}, efforts: { claude: "low", codex: "xhigh" } },
  };
  const at = (target: string, more: Partial<typeof NO_CHOICE> = {}) => selectionOf(newer, { ...NO_CHOICE, target, ...more });

  it("chooses from the list of the machine and the profile a start there runs with", () => {
    expect(at("c1").catalog).toMatchObject({ models: ["opus", "sonnet"], labels: { opus: "Opus 5.6" }, runsDefault: "opus" });
    expect(at("c4").catalog).toMatchObject({ models: ["glm"], runsDefault: "glm" });
    expect(at("rc1").catalog).toMatchObject({ models: ["sonnet", "opus"], runsDefault: "sonnet" });
    // A hand-over is chosen where its pull request's project is.
    expect(delegateSelection(newer, NO_CHOICE, "w2").catalog).toMatchObject({ models: ["glm"] });
    // One in a project the catalog left out names the models alone, never another project's defaults.
    const unlisted = delegateSelection(newer, NO_CHOICE, "w-left-out");
    expect(unlisted).toMatchObject({ target: null, kind: "claude", effort: "low" });
    expect(unlisted.catalog).toEqual({ state: "ready", models: ["opus", "sonnet"], labels: { opus: "Opus 5.6" } });
  });

  it("opens on the remembered effort while the agent takes it, and offers none to one that takes none", () => {
    expect(at("c1")).toMatchObject({ effort: "low", efforts: ["low", "high", "xhigh"] });
    expect(at("c1", { effort: "" }).effort).toBeNull();
    expect(at("c1", { effort: "high" }).effort).toBe("high");
    expect(at("c1", { kind: "codex" })).toMatchObject({ effort: null, efforts: ["low", "high"] });
    expect(at("c1", { kind: "grok", effort: "high" })).toMatchObject({ effort: null, efforts: [] });
  });

  it("draws an older computer as before: its models by their ids, no default named and no effort, even one remembered", () => {
    const older = selectionOf({ ...catalog, remembered: { kind: "claude", models: {}, efforts: { claude: "high" } } }, NO_CHOICE);
    expect(older).toMatchObject({ model: null, effort: null, efforts: [] });
    expect(older.catalog).toEqual({ state: "ready", models: ["opus", "sonnet"] });
  });

  it("keeps no list of one computer for another", () => {
    expect(at("c1").catalog?.state).toBe("ready");
    const unread: StartCatalog = { ...newer, agents: [{ agent: "claude-code", device_id: null, state: "unread", models: [], profile_models: [] }] };
    expect(selectionOf(unread, NO_CHOICE).catalog).toEqual({ state: "loading" });
  });
});

describe("startProblem", () => {
  it("matches what hided refuses, and lets a note run over lines", () => {
    expect(startProblem("  ")).toBe("empty");
    expect(startProblem("가".repeat(4001))).toBe("too_long");
    expect(startProblem("a\u001bb")).toBe("control_characters");
    expect(startProblem("테스트 고쳐줘\n그리고 PR")).toBeNull();
  });
});

describe("startFailure", () => {
  it("names the core's refusals and never shows a raw kind", () => {
    expect(noticeText(korean, startFailure("task_operation.busy"))).toContain("시작하는 중");
    expect(noticeText(korean, startFailure("something.new"))).toBe("시작하지 못했어요. 다시 시도하세요.");
    expect(noticeText(korean, startFailure(null))).toBe("시작하지 못했어요. 다시 시도하세요.");
  });
});

describe("the store", () => {
  beforeEach(() => patch({ startCatalog: null, startSheet: CLOSED_SHEET }));

  it("keeps the catalog frame hided sends", () => {
    applyFrame(JSON.parse(FRAME) as ServerFrame);
    expect(usePhone.getState().startCatalog?.targets.map((target) => target.id)).toEqual(["c2", "c1", "c4", "rc1"]);
    expect(usePhone.getState().startCatalog?.remembered.kind).toBe("codex");
  });
});

describe("mayHaveStarted", () => {
  it("keeps the request id only while the outcome is unknown, so a tap after a refusal is a new start", () => {
    for (const reason of ["timeout", "in_flight", "offline"]) expect(mayHaveStarted(reason)).toBe(true);
    for (const reason of ["task_operation.busy", "agent_failed", "start_failed", "unknown_target", null]) expect(mayHaveStarted(reason)).toBe(false);
  });
});
