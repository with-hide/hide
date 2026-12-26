import { describe, expect, it } from "vitest";
import type { TFunction } from "i18next";
import { fileWords, pickWords } from "./deskComposer";
import { sessionBarSlots, sessionMentions, switchCommand } from "./sessionInput";
import type { DeskMentions } from "./snapshot";

const t = ((key: string, values?: Record<string, string>) => `${key}${values?.agent ? `:${values.agent}` : ""}${values?.value ? `:${values.value}` : ""}`) as unknown as TFunction<"translation">;
const picked = (value: string) => ({ value, from: "picked" as const });
const replied = (value: string) => ({ value, from: "replied" as const });
const recorded = (value: string) => ({ value, from: "recorded" as const });
const session = (id: string, parent: string | null = null) => ({ id, name: id, agent_kind: "claude", mark: "going" as const, detail: null, parent, project: "p", branch: null, last_prompt_at_unix_ms: null });

describe("a session's input", () => {
  it("names every session Desk's `@` lists but itself, and a child of itself stands at the top", () => {
    const section: DeskMentions = { sessions: [session("w1:p1"), session("w1:p2", "w1:p1"), session("w1:p3")], projects: [], threads: [] };
    const named = sessionMentions(section, null, "w1:p1")!;
    expect(named.sessions.map((one) => [one.id, one.parent])).toEqual([["w1:p2", null], ["w1:p3", null]]);
  });

  it("writes a pick as plain words in place of its `@` word, and a file with a space quoted", () => {
    expect(pickWords("고쳐줘 @gr 그리고", { start: 4, query: "gr" }, fileWords({ relative_path: "docs/a b.md" }))).toEqual({ text: '고쳐줘 @"docs/a b.md" 그리고', caret: 19 });
    expect(pickWords("@gr", { start: 0, query: "gr" }, fileWords({ relative_path: "scripts/grader.ts" }))).toEqual({ text: "@scripts/grader.ts ", caret: 19 });
  });

  it("lets the bar change only what the agent's own line changes, and says why for the rest", () => {
    const claude = sessionBarSlots("claude", { model: picked("opus") }, { state: "ready", models: ["sonnet"] }, false, t);
    expect(claude.model).toMatchObject({ value: "opus", fixed: null });
    expect(claude.model.choices.map((one) => one.id)).toEqual(["sonnet", "opus"]);
    expect(claude.effort.choices.map((one) => one.id)).toEqual(["low", "medium", "high", "xhigh", "max"]);
    // An effort the session's model does not take is not offered; a session that names no model keeps them all.
    const codex = { state: "ready" as const, models: ["gpt-6-luna"], runsDefault: "gpt-6-luna", efforts: { "gpt-6-luna": { takes: ["low", "high", "max"] } } };
    expect(sessionBarSlots("codex", { model: picked("gpt-6-luna") }, codex, false, t).effort.choices.map((one) => one.id)).toEqual(["low", "high", "max"]);
    expect(sessionBarSlots("codex", {}, codex, false, t).effort.choices.map((one) => one.id)).toContain("ultra");
    // One that takes none says so, not that Hide cannot change it.
    const haiku = { state: "ready" as const, models: ["haiku"], efforts: { haiku: { takes: [] } } };
    expect(sessionBarSlots("claude", { model: picked("haiku") }, haiku, false, t).effort).toMatchObject({ choices: [], fixed: expect.stringContaining("desk.bar.effortNone") });
    // A kind Hide has no adapter for changes neither here.
    const unknown = sessionBarSlots("aider", {}, null, false, t);
    expect(unknown.model.fixed).toBe("desk.bar.modelFixed:aider");
    expect(unknown.effort.fixed).toBe("desk.bar.effortFixed:aider");
    // omp changes its effort by a line, and its model only in its own picker.
    const omp = sessionBarSlots("omp", {}, null, false, t);
    expect([omp.model.fixed !== null, omp.effort.fixed]).toEqual([true, null]);
    // Grok's effort line names the model, so the effort waits for one the session names, proven by a reply or not.
    expect(sessionBarSlots("grok", {}, null, false, t).effort.fixed).toBe("desk.bar.effortNeedsModel:Grok");
    expect(sessionBarSlots("grok", { model: recorded("grok-4.7") }, null, false, t).effort.fixed).toBeNull();
    expect(switchCommand("/model --reasoning={effort}")).toBe("/model");
  });

  it("says why the model menu has no list instead of opening it empty, and lists agy's models by their names", () => {
    const agy = (catalog: Parameters<typeof sessionBarSlots>[2], signedOut = false) => sessionBarSlots("agy", {}, catalog, signedOut, t).model;
    expect(agy({ state: "loading" })).toMatchObject({ missing: "loading", choices: [] });
    expect(agy({ state: "unavailable", reason: "antigravity_not_authenticated" }, true)).toMatchObject({ missing: "signed_out", choices: [] });
    expect(agy({ state: "unavailable", reason: "antigravity_models_unreadable" })).toMatchObject({ missing: "unavailable", choices: [] });
    // A model the session started with does not stand in for a list that was not read.
    expect(sessionBarSlots("agy", { model: picked("gemini-4-neon-high") }, { state: "loading" }, false, t).model).toMatchObject({ value: "gemini-4-neon-high", missing: "loading", choices: [] });
    const listed = agy({ state: "ready", models: ["gemini-4-neon-high", "gemini-pro-orchestrator"], labels: { "gemini-4-neon-high": "Gemini 4 Neon (High)" } });
    expect(listed.missing).toBeNull();
    expect(listed.choices).toEqual([{ id: "gemini-4-neon-high", label: "Gemini 4 Neon (High)" }, { id: "gemini-pro-orchestrator", label: "gemini-pro-orchestrator" }]);
    // A slot the agent changes only in its own menu has no list to miss.
    expect(sessionBarSlots("omp", {}, { state: "loading" }, false, t).model.missing).toBeNull();
  });

  // one rule by where a value came from, the same for every agent.
  it("names a value a reply ran with as the default's, a picked one alone, and nothing for a merely recorded one", () => {
    const list = { state: "ready" as const, models: ["opus", "sonnet"], labels: { opus: "Opus 5.5", sonnet: "Sonnet 5.5" }, runs: { opus: "claude-opus-5-5", sonnet: "claude-sonnet-5-5" } };
    // Claude Code records `claude-opus-5-5`, which its list's `opus` runs as: the menu marks that row, the bar names it.
    const ran = sessionBarSlots("claude", { model: replied("claude-opus-5-5"), effort: replied("xhigh") }, list, false, t);
    expect(ran.model).toMatchObject({ value: "opus", label: "Opus 5.5", byDefault: "opus" });
    expect(ran.model.choices.map((one) => one.id)).toEqual(["opus", "sonnet"]);
    expect(ran.effort).toMatchObject({ value: "xhigh", label: "xhigh", byDefault: "xhigh" });
    // Picked in Hide: the value alone, and no row is the default's, whatever the records say.
    expect(sessionBarSlots("claude", { model: picked("sonnet") }, list, false, t).model).toMatchObject({ value: "sonnet", label: "Sonnet 5.5", byDefault: null });
    // The default its CLI says stays marked after a pick, and the effort's is the picked model's.
    const says = { ...list, runsDefault: "opus", efforts: { sonnet: { default: "high" } } };
    const chosen = sessionBarSlots("claude", { model: picked("sonnet"), effort: picked("max") }, says, false, t);
    expect([chosen.model.byDefault, chosen.effort.value, chosen.effort.byDefault]).toEqual(["opus", "max", "high"]);
    // Named by the records with no reply yet (a failed sign-in, a turn not answered): no name.
    expect(sessionBarSlots("pi", { model: recorded("anthropic/claude-haiku-5-5") }, { state: "ready", models: ["anthropic/claude-haiku-5-5"] }, false, t).model).toMatchObject({ value: null, label: null, byDefault: null });
    expect(sessionBarSlots("claude", {}, list, false, t).model).toMatchObject({ value: null, label: null, byDefault: null });
    // A model no list entry runs as is shown as written and joins the menu.
    const unlisted = sessionBarSlots("codex", { model: replied("gpt-6.1-sol") }, { state: "ready", models: ["gpt-6.2-sol"] }, false, t).model;
    expect(unlisted).toMatchObject({ value: "gpt-6.1-sol", label: "gpt-6.1-sol", byDefault: "gpt-6.1-sol" });
    expect(unlisted.choices.map((one) => one.id)).toEqual(["gpt-6.2-sol", "gpt-6.1-sol"]);
  });
});
