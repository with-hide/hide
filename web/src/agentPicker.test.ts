import { beforeEach, describe, expect, it } from "vitest";
import { catalogFor, createCatalogObserver, defaultEffort, defaultModel, effortsFor, effortsWithSaved, effortToSend, forgetCatalogs, modelLabel, modelToSend, rememberedSelection, selectKind, takesModel } from "./agentPicker";
import type { AgentStartChoice, BackgroundAi } from "./snapshot";

const START: AgentStartChoice = { kind: "codex", models: { claude: "opus", codex: "gpt-6-astra" } };

/** A Hide AI row; `agent` is the kit's adapter id, which differs from the id for Claude Code and agy. */
const AGENT_OF: Record<string, string> = { claude: "claude-code", antigravity: "antigravity" };
const provider = (id: string, over: Record<string, unknown> = {}) => ({ id, label: id, agent: AGENT_OF[id] ?? id, state: "ready", headline: "", message: null, model: "", models: [], models_unavailable_reason: null, ...over });
const ai = (...providers: ReturnType<typeof provider>[]) => ({ provider: "claude", chosen: false, providers, unavailable_reason: null }) as unknown as BackgroundAi;

beforeEach(forgetCatalogs);

describe("the remembered selection (B29)", () => {
  it("opens on the last kind and that kind's model", () => {
    expect(rememberedSelection(START)).toEqual({ kind: "codex", model: "gpt-6-astra", effort: null });
  });

  it("opens on the effort chosen for that kind alone", () => {
    const start = { ...START, efforts: { codex: "high" } };
    expect(rememberedSelection(start)).toEqual({ kind: "codex", model: "gpt-6-astra", effort: "high" });
    expect(selectKind("claude", start).effort).toBeNull();
    expect(selectKind("terminal", start).effort).toBeNull();
  });

  it("opens on Claude and the CLI default before anything was chosen", () => {
    expect(rememberedSelection(undefined)).toEqual({ kind: "claude", model: null, effort: null });
    expect(rememberedSelection({ kind: null, models: {} })).toEqual({ kind: "claude", model: null, effort: null });
  });

  it("opens a supported kind after Cursor was retired without discarding other remembered models", () => {
    expect(rememberedSelection({ kind: "cursor", models: { claude: "opus", cursor: "old" } })).toEqual({ kind: "claude", model: "opus", effort: null });
  });
});

describe("switching the kind (B27)", () => {
  it("takes that kind's remembered model, never the other kind's", () => {
    expect(selectKind("claude", START)).toEqual({ kind: "claude", model: "opus", effort: null });
    expect(selectKind("codex", { kind: "claude", models: { claude: "opus" } })).toEqual({ kind: "codex", model: null, effort: null });
  });

  it("has no model for a terminal", () => {
    expect(selectKind("terminal", START)).toEqual({ kind: "terminal", model: null, effort: null });
  });
});

describe("an agent item's model list (agent-profiles-phase2 D-09, B8, B9)", () => {
  const read = (profile: string, version: number, over: Record<string, unknown> = {}) => ({ profile, version, models: [] as string[], models_fixed: false, models_unavailable_reason: null as string | null, ...over });
  const gateway = read("p-gw", 1, { models: ["opus", "sonnet"], model_labels: { opus: "glm-4.6" } });
  const failed = (profile: string, version: number) => read(profile, version, { models_unavailable_reason: "models_not_read" });

  it("lists a profile's own models by the names its agent shows, and a start passes the model", () => {
    const state = ai(provider("claude", { models: ["haiku", "sonnet"], profile_models: [gateway, failed("p-side", 1)] }));
    const catalog = catalogFor(state, "claude", { id: "p-gw", version: 1 });
    expect(catalog).toEqual({ state: "ready", models: ["opus", "sonnet"], labels: { opus: "glm-4.6" } });
    expect(modelLabel(catalog, "opus")).toBe("glm-4.6");
    expect(modelLabel(catalog, "sonnet")).toBe("sonnet");
    expect(catalogFor(state, "claude")).toEqual({ state: "ready", models: ["haiku", "sonnet"] });
    expect(catalogFor(state, "claude", null)).toEqual({ state: "ready", models: ["haiku", "sonnet"] });
  });

  it("offers the agent's own list, marked, when a profile's could not be read", () => {
    const state = ai(provider("claude", { models: ["haiku", "sonnet"], model_labels: { haiku: "Haiku" }, profile_models: [failed("p-side", 1)] }));
    expect(catalogFor(state, "claude", { id: "p-side", version: 1 })).toEqual({ state: "ready", models: ["haiku", "sonnet"], labels: { haiku: "Haiku" }, fromDefault: true });
  });

  it("drops a profile's list once a read of it fails, also after it was read before", () => {
    const listed = ai(provider("claude", { models: ["haiku"], profile_models: [gateway] }));
    expect(catalogFor(listed, "claude", { id: "p-gw", version: 1 })).toMatchObject({ models: ["opus", "sonnet"] });
    const expired = ai(provider("claude", { models: ["haiku"], profile_models: [failed("p-gw", 1)] }));
    expect(catalogFor(expired, "claude", { id: "p-gw", version: 1 })).toEqual({ state: "ready", models: ["haiku"], fromDefault: true });
  });

  it("never takes a list read before the profile was edited for its list", () => {
    const before = ai(provider("claude", { models: ["haiku"], profile_models: [gateway] }));
    catalogFor(before, "claude", { id: "p-gw", version: 1 });
    expect(catalogFor(before, "claude", { id: "p-gw", version: 2 })).toEqual({ state: "loading" });
    const after = ai(provider("claude", { models: ["haiku"], profile_models: [failed("p-gw", 2)] }));
    expect(catalogFor(after, "claude", { id: "p-gw", version: 2 })).toEqual({ state: "ready", models: ["haiku"], fromDefault: true });
  });

  it("keeps no list of a removed profile, so one made again with its id starts unread", () => {
    catalogFor(ai(provider("claude", { models: ["haiku"], profile_models: [gateway] })), "claude", { id: "p-gw", version: 1 });
    const removed = ai(provider("claude", { models: ["haiku"] }));
    expect(catalogFor(removed, "claude", { id: "p-gw", version: 1 })).toEqual({ state: "loading" });
    const rereading = ai(provider("claude", { state: "unread" }));
    expect(catalogFor(rereading, "claude")).toEqual({ state: "ready", models: ["haiku"] });
    expect(catalogFor(rereading, "claude", { id: "p-gw", version: 1 })).toEqual({ state: "loading" });
  });

  it("is loading while the profile is unread, and fails with its agent when the agent cannot answer", () => {
    expect(catalogFor(undefined, "claude", { id: "p-new", version: 1 })).toEqual({ state: "loading" });
    expect(catalogFor(ai(provider("claude", { state: "unread" })), "claude", { id: "p-new", version: 1 })).toEqual({ state: "loading" });
    const signedOut = ai(provider("claude", { state: "needs_login", models_unavailable_reason: "Claude is not signed in" }));
    expect(catalogFor(signedOut, "claude", { id: "p-new", version: 1 })).toEqual({ state: "unavailable", reason: "Claude is not signed in" });
  });
});

describe("the model catalog (B28)", () => {
  it("lists the chosen kind's models", () => {
    const state = ai(provider("claude", { models: ["haiku", "sonnet"] }), provider("codex", { models: ["gpt-6-astra"] }));
    expect(catalogFor(state, "claude")).toEqual({ state: "ready", models: ["haiku", "sonnet"] });
    expect(catalogFor(state, "codex")).toEqual({ state: "ready", models: ["gpt-6-astra"] });
  });

  it("lists agy's models though Herdr names it agy and Hide AI antigravity", () => {
    const state = ai(provider("antigravity", { models: ["gemini-3.8-flash-high", "claude-sonnet-4-6"] }));
    expect(catalogFor(state, "agy")).toEqual({ state: "ready", models: ["gemini-3.8-flash-high", "claude-sonnet-4-6"] });
  });

  it("is loading before the catalog answered", () => {
    expect(catalogFor(undefined, "claude")).toEqual({ state: "loading" });
    expect(catalogFor(ai(provider("claude", { state: "unread" })), "claude")).toEqual({ state: "loading" });
  });

  it("gives the reason when the catalog cannot list", () => {
    const state = ai(provider("codex", { state: "needs_login", models_unavailable_reason: "Codex is not signed in" }));
    expect(catalogFor(state, "codex")).toEqual({ state: "unavailable", reason: "Codex is not signed in" });
    // A provider that answered with no models and no reason leaves the wording to the picker, in the interface language.
    expect(catalogFor(ai(provider("claude", { state: "ready" })), "claude")).toEqual({ state: "unavailable", reason: null });
  });

  it("finishes loading when the chosen start has no model catalog provider", () => {
    expect(catalogFor(undefined, "omp")).toEqual({ state: "loading" });
    expect(catalogFor(ai(provider("claude")), "omp")).toEqual({ state: "unavailable", reason: null });
  });

  it("keeps the last list while the catalog is read again", () => {
    catalogFor(ai(provider("claude", { models: ["haiku"] })), "claude");
    expect(catalogFor(ai(provider("claude", { state: "unread" })), "claude")).toEqual({ state: "ready", models: ["haiku"] });
    expect(catalogFor(undefined, "claude")).toEqual({ state: "ready", models: ["haiku"] });
    expect(catalogFor(undefined, "codex")).toEqual({ state: "loading" });
  });
});

describe("the model a start sends", () => {
  it("is the chosen one, listed or not, and never another in its place", () => {
    expect(modelToSend({ kind: "claude", model: "opus" })).toBe("opus");
    expect(modelToSend({ kind: "claude", model: "retired" })).toBe("retired");
    expect(modelToSend({ kind: "claude", model: null })).toBeNull();
  });

  it("is none for a terminal", () => {
    expect(modelToSend({ kind: "terminal", model: null })).toBeNull();
  });

  it("is none for a kind Hide has no adapter for, even with a model remembered for it", () => {
    expect(takesModel("aider")).toBe(false);
    expect(modelToSend({ kind: "aider", model: "remembered" })).toBeNull();
    for (const kind of ["claude", "codex", "grok", "pi", "omp", "agy"] as const) expect(takesModel(kind)).toBe(true);
  });
});

describe("what a start that names none runs (S2, S3)", () => {
  const said = provider("claude", {
    models: ["opus", "sonnet", "haiku"],
    model_labels: { opus: "Opus 5.6" },
    cli_default_model: "opus",
    model_efforts: { opus: { default: "xhigh", takes: ["low", "high", "xhigh", "ultra"] }, sonnet: { default: "high" }, haiku: { takes: [] } },
  });

  it("names the default model by the list's own name, and the effort of the model chosen", () => {
    const catalog = catalogFor(ai(said), "claude");
    expect(defaultModel(catalog)).toBe("Opus 5.6");
    expect(defaultEffort({ kind: "claude", model: null }, catalog)).toBe("xhigh");
    expect(defaultEffort({ kind: "claude", model: "sonnet" }, catalog)).toBe("high");
    // Nothing is guessed for a model the CLI says nothing of, or before it said anything.
    expect(defaultEffort({ kind: "claude", model: "retired" }, catalog)).toBeNull();
    expect(defaultModel(catalogFor(ai(provider("claude", { models: ["opus"] })), "claude"))).toBeNull();
    expect(defaultModel({ state: "loading" })).toBeNull();
  });

  it("offers the efforts the agent takes at its start, less the ones its model does not", () => {
    const catalog = catalogFor(ai(said), "claude");
    expect(effortsFor({ kind: "claude", model: null }, catalog)).toEqual(["low", "high", "xhigh"]);
    expect(effortsFor({ kind: "claude", model: "sonnet" }, catalog)).toEqual(["low", "medium", "high", "xhigh", "max"]);
    expect(effortsFor({ kind: "claude", model: "haiku" }, catalog)).toEqual([]);
    for (const kind of ["terminal", "grok", "agy"] as const) expect(effortsFor({ kind, model: null }, null)).toEqual([]);
  });

  it("offers Codex's max, ultra and persistent where its model takes them, and keeps a saved one it does not take in sight", () => {
    const catalog = catalogFor(ai(provider("codex", {
      models: ["gpt-6-luna", "gpt-5.6-terra", "gpt-6.3-astra"],
      model_efforts: { "gpt-6-luna": { takes: ["low", "medium", "high", "xhigh", "max"] }, "gpt-5.6-terra": { takes: ["low", "medium", "high", "xhigh", "max", "ultra"] }, "gpt-6.3-astra": { takes: ["low", "medium", "high", "xhigh", "max", "ultra", "persistent"] } },
    })), "codex");
    expect(effortsFor({ kind: "codex", model: "gpt-6-luna" }, catalog)).toEqual(["low", "medium", "high", "xhigh", "max"]);
    expect(effortsFor({ kind: "codex", model: "gpt-5.6-terra" }, catalog)).toEqual(["low", "medium", "high", "xhigh", "max", "ultra"]);
    expect(effortsFor({ kind: "codex", model: "gpt-6.3-astra" }, catalog)).toEqual(["low", "medium", "high", "xhigh", "max", "ultra", "persistent"]);
    expect(effortsWithSaved({ kind: "codex", model: "gpt-6-luna", effort: "ultra" }, catalog)).toEqual(["low", "medium", "high", "xhigh", "max", "ultra"]);
    expect(effortsWithSaved({ kind: "codex", model: "gpt-6-luna", effort: null }, catalog)).not.toContain("ultra");
  });

  it("sends the effort chosen only while the agent and the model take it", () => {
    const catalog = catalogFor(ai(said), "claude");
    expect(effortToSend({ kind: "claude", model: "sonnet", effort: "medium" }, catalog)).toBe("medium");
    expect(effortToSend({ kind: "claude", model: "opus", effort: "medium" }, catalog)).toBeNull();
    expect(effortToSend({ kind: "claude", model: null, effort: "ultra" }, catalog)).toBeNull();
    expect(effortToSend({ kind: "grok", model: null, effort: "high" }, null)).toBeNull();
    expect(effortToSend({ kind: "claude", model: null, effort: null }, catalog)).toBeNull();
  });

  it("reads a device's own list, and says no default where that machine's was not read", () => {
    const there = { ...provider("claude", { models: ["sonnet", "opus"], cli_default_model: "sonnet", model_efforts: { sonnet: { default: "low" } }, profile_models: [{ profile: "p-gw", version: 1, models: ["glm"], cli_default_model: "glm" }] }), device_id: "mini" };
    const state = ai(said, there);
    const mini = catalogFor(state, "claude", null, "mini");
    expect(mini).toMatchObject({ models: ["sonnet", "opus"], runsDefault: "sonnet" });
    expect(defaultModel(catalogFor(state, "claude", { id: "p-gw", version: 1 }, "mini"))).toBe("glm");
    // A paired computer's lists are its own: the models are offered by name, with nothing of what runs there.
    const paired = catalogFor(state, "claude", { id: "p-gw", version: 1 }, "windows");
    expect(paired).toEqual({ state: "ready", models: ["opus", "sonnet", "haiku"], labels: { opus: "Opus 5.6" } });
    expect(effortsFor({ kind: "claude", model: null }, paired)).toContain("medium");
    // The device's list is never kept as this machine's.
    expect(defaultModel(catalogFor(state, "claude"))).toBe("Opus 5.6");
  });

  it("says no default of a profile whose own list could not be read", () => {
    const state = ai({ ...said, profile_models: [{ profile: "p-side", version: 1, models: [] }] } as never);
    const catalog = catalogFor(state, "claude", { id: "p-side", version: 1 });
    expect(catalog).toMatchObject({ fromDefault: true, models: ["opus", "sonnet", "haiku"] });
    expect(defaultModel(catalog)).toBeNull();
    expect(defaultEffort({ kind: "claude", model: "opus" }, catalog)).toBeNull();
  });
});

describe("the catalog observation", () => {
  it("opens with the first picker and closes with the last, so two pickers do not fight", () => {
    const sent: boolean[] = [];
    const observer = createCatalogObserver((observing) => sent.push(observing));
    const first = observer.acquire();
    const second = observer.acquire();
    expect(sent).toEqual([true]);
    first();
    expect(sent).toEqual([true]);
    second();
    expect(sent).toEqual([true, false]);
  });

  it("counts a release once, and opens again for a later picker", () => {
    const sent: boolean[] = [];
    const observer = createCatalogObserver((observing) => sent.push(observing));
    const release = observer.acquire();
    release();
    release();
    expect(observer.holders()).toBe(0);
    observer.acquire();
    expect(sent).toEqual([true, false, true]);
  });
});
