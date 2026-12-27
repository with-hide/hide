import { describe, expect, it } from "vitest";
import "../chapters";
import chapter from "../chapters/agents";
import type { CoreEvent } from "../world";
import { AGENTS_WORLD, LEAD, REV, type AgentsModel } from "./agents";

const step = (id: string) => chapter.steps.find((one) => one.id === id)!;
const doneAt = (id: string, model: AgentsModel) => step(id).done!(model);
const typedInto = (pane_id: string, text: string): CoreEvent => ({ kind: "key", payload: { pane_id, bytes_base64: btoa(text) } });
const apply = (model: AgentsModel, event: CoreEvent) => AGENTS_WORLD.apply(model, event)!;
/** An agent's own turn ending: the beat the world asks for, played. */
const beat = (model: AgentsModel) => apply(model, AGENTS_WORLD.later!(model)!.event);
const rows = (model: AgentsModel) => AGENTS_WORLD.snapshot(model, Date.now()).rest.navigator!.agents!;
const row = (model: AgentsModel, pane: string) => rows(model).find((one) => one.pane_id === pane)!;
const cards = (model: AgentsModel) => AGENTS_WORLD.snapshot(model, Date.now()).rest.navigator!.devices![0]!.agent_scope.tasks!.cards;
const focus = (pane_id: string, extra: Record<string, unknown> = {}): CoreEvent => ({ kind: "focus_pane", payload: { pane_id, origin: "operator", ...extra } });

const started = () => apply(AGENTS_WORLD.initial(), typedInto(LEAD, "start a reviewer\r"));
const asking = () => beat(beat(started()));
const answered = () => apply(apply(asking(), focus(REV)), typedInto(REV, "yes\r"));
const looking = () => beat(answered());

describe("the several-agents flow's script (UI_BEHAVIOR, Practice window)", () => {
  it("starts the reviewer as an agent of its own, in a tab of its own, on the lead's first words", () => {
    const model = started();
    expect([step("words").begun!(model), doneAt("words", model)]).toEqual([true, false]);
    expect(AGENTS_WORLD.panes(model)).toEqual([LEAD, "docs", REV]);
    expect(row(model, REV).delegated).toBeFalsy();
  });

  it("puts a finished agent in Unread and only the one that asks in Needs You", () => {
    const model = asking();
    expect(doneAt("words", model)).toBe(true);
    const states = Object.fromEntries(cards(model).map((card) => [card.root, card.state]));
    expect(states).toEqual({ [REV]: "needs_you", [LEAD]: "working", docs: "done" });
    expect(cards(model)[0]!.root).toBe(REV);
  });

  it("is looked at when the reviewer is opened while it asks, and answers when the terminal does", () => {
    expect(doneAt("ask", asking())).toBe(false);
    expect(doneAt("ask", apply(asking(), focus(REV)))).toBe(true);
    expect([step("answer").begun!(answered()), doneAt("answer", answered())]).toEqual([true, false]);
    expect(AGENTS_WORLD.apply(asking(), typedInto("docs", "yes\r"))).toBeNull();
  });

  it("marks the reviewer 볼 것 and shows its file in focus mode only when its chip is pressed", () => {
    const model = looking();
    expect(doneAt("answer", model)).toBe(true);
    expect(row(model, REV).mark).toBe("look");
    // Something to read in Unread, never Needs You (operator decision 2026-12-03).
    expect(row(model, REV).group).toBe("done");
    expect(cards(model).find((card) => card.root === REV)?.state).toBe("done");
    const look = row(model, REV).look!;
    expect(look.label).toBe("review-notes.md");
    // The row goes to the agent only and leaves the View unseen (operator decision 2026-11-23).
    expect(doneAt("look", apply(model, focus(REV)))).toBe(false);
    const seen = apply(model, { kind: "pair_view", payload: { pane_id: REV, display_id: look.view_id, bring_forward: true } });
    expect(doneAt("look", seen)).toBe(true);
    expect(row(seen, REV).mark).toBe("quiet");
    const drawn = AGENTS_WORLD.snapshot(seen, Date.now());
    expect(drawn.rest.workspace_view!.tray.pair).toMatchObject({ pane_id: REV, alone: false });
    expect(drawn.frames!.documents!.file1!.contents_utf8).toContain("Review of the checkout fix");
    // ⌘. leaves.
    expect(AGENTS_WORLD.snapshot(apply(seen, { kind: "pair_view", payload: {} }), Date.now()).rest.workspace_view!.tray.pair ?? null).toBeNull();
  });
});
