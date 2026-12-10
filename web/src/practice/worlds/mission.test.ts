import { describe, expect, it } from "vitest";
import { missionEntry } from "../../missionList";
import { awaitsOperator, paneChipWords, turnItems } from "../../missions";
import { missionListed, noticesOf } from "../../notices";
import { frontCard, type WorkspaceView } from "../../workspace";
import "../chapters";
import chapter from "../chapters/mission";
import type { CoreEvent } from "../world";
import { withNotices } from "../../noticeStandIn";
import { BEATS, CONDUCTOR, MISSION_WORLD, type MissionModel } from "./mission";

const doneAt = (id: string, model: MissionModel) => chapter.steps.find((step) => step.id === id)!.done!(model);
const typedInto = (pane_id: string, text: string): CoreEvent => ({ kind: "key", payload: { pane_id, bytes_base64: btoa(text) } });
/** The banner's answer, as `actions.answerMission` dispatches it. */
const answer = (payload: Record<string, unknown>): CoreEvent => ({ kind: "mission_answer", payload: { mission: "practice-mission", key: 1, ...payload } });
const apply = (model: MissionModel, event: CoreEvent) => MISSION_WORLD.apply(model, event)!;
/** The Conductor's own turn ending: the beat the world asks for, played. */
const beat = (model: MissionModel) => apply(model, MISSION_WORLD.later!(model)!.event);
const missionIn = (model: MissionModel) => MISSION_WORLD.snapshot(model, Date.now()).rest.missions!.items[0] ?? null;

const planning = () => apply(MISSION_WORLD.initial(), typedInto(CONDUCTOR, "a mission\r"));
const planned = () => beat(planning());
const running = () => apply(planned(), typedInto(CONDUCTOR, "go\r"));
const asking = () => beat(beat(running()));
/** The work after the answer runs to the end: the mail, the check, the report. */
const finish = (model: MissionModel) => beat(beat(beat(model)));
const answered = () => apply(asking(), answer({ option: 1 }));

describe("the mission flow's plan, approved before anything runs (UI_BEHAVIOR, Practice window)", () => {
  it("plans for a while before the plan stands", () => {
    const model = planning();
    expect(missionIn(model)).toBeNull();
    expect(doneAt("intro", model)).toBe(true);
    expect(doneAt("thinking", model)).toBe(false);
    expect(MISSION_WORLD.later!(model)!.at - model.times[1]!).toBe(BEATS[1]);
  });

  it("plans every part and asks for the go, with no worker started", () => {
    const model = planned();
    expect(doneAt("thinking", model)).toBe(true);
    expect(missionIn(model)!.status).toBe("planning");
    expect(missionIn(model)!.nodes.map((node) => node.status)).toEqual(Array(6).fill("planned"));
    expect(MISSION_WORLD.panes(model)).toEqual([CONDUCTOR]);
    expect(MISSION_WORLD.later!(model)).toBeNull();
  });

  it("starts the survey on the go, in its own tab, and asks nothing yet", () => {
    const model = running();
    expect(doneAt("approve", model)).toBe(true);
    expect(missionIn(model)!.status).toBe("running");
    expect(missionIn(model)!.question).toBeNull();
    expect(MISSION_WORLD.panes(model)).toHaveLength(2);
  });

  it("starts the next parts as the ones they wait on finish, two at a time", () => {
    const working = (model: MissionModel) => missionIn(model)!.nodes.filter((node) => node.status === "working").map((node) => node.key);
    expect(working(running())).toEqual(["survey"]);
    expect(working(beat(running()))).toEqual(["db", "screen"]);
    expect(working(asking())).toEqual(["screen", "api"]);
  });
});

describe("the mission flow's question, from 내 차례 to the map's banner (UI_BEHAVIOR, Practice window)", () => {
  it("comes a while into the run, with the Conductor's choices and the one it recommends", () => {
    const question = missionIn(asking())!.question!;
    expect(doneAt("running", asking())).toBe(true);
    expect(question.options![question.recommend! - 1]).toBeDefined();
  });

  it("stands in the Missions screen's 내 차례 with the pane chip's ! while it waits, from the notice list the player lays (mission-135)", () => {
    const drawn = (model: MissionModel) => {
      const snapshot = MISSION_WORLD.snapshot(model, Date.now());
      return { mission: snapshot.rest.missions!.items[0] ?? null, notices: noticesOf(withNotices(snapshot.rest, snapshot.notices)) };
    };
    const waiting = drawn(asking());
    expect(missionEntry(waiting.mission!, () => null, waiting.notices).group).toBe("turn");
    expect(paneChipWords(waiting.mission!, missionListed(waiting.notices, waiting.mission!.id)).state).toBe("turn");
    // Nothing in the practice is put away or asks after its close, so the list stands the mission in 내 차례 exactly while it asks.
    for (const model of [planning(), planned(), running(), asking(), answered(), finish(answered())]) {
      const { mission, notices } = drawn(model);
      if (mission) expect(missionEntry(mission, () => null, notices).group === "turn").toBe(turnItems(mission, () => null).some(awaitsOperator));
    }
  });

  it("is looked at when the Conductor is opened while it asks, by its 내 차례 row's answered open as by a click, and not before it asks", () => {
    const open = (request: Record<string, unknown>): CoreEvent => ({ kind: "focus_pane", payload: { pane_id: CONDUCTOR, origin: "operator", ...request } });
    expect(doneAt("needsyou", apply(asking(), open({ request_id: "r1" })))).toBe(true);
    expect(doneAt("needsyou", apply(asking(), open({})))).toBe(true);
    expect(doneAt("needsyou", beat(beat(apply(running(), open({ request_id: "r1" })))))).toBe(false);
  });

  it("changes the plan on a pressed choice or a written answer, and the Conductor reads which", () => {
    const model = asking();
    const chosen = missionIn(model)!.question!.options![0]!;
    for (const [given, words] of [[{ option: 1 }, chosen], [{ text: "  keep them apart  " }, "keep them apart"]] as const) {
      const after = apply(model, answer(given));
      expect(doneAt("answer", after)).toBe(true);
      expect(missionIn(after)!.decision).toBeNull();
      expect(MISSION_WORLD.screen(after, CONDUCTOR, 200)).toContain(`→ ${words}`);
    }
  });

  it("refuses an answer to another question, a choice it never gave, or one with nothing asked", () => {
    const model = asking();
    expect(MISSION_WORLD.apply(model, answer({ key: 2, option: 1 }))).toBeNull();
    expect(MISSION_WORLD.apply(model, answer({ option: 9 }))).toBeNull();
    expect(MISSION_WORLD.apply(model, answer({ text: "   " }))).toBeNull();
    expect(MISSION_WORLD.apply(running(), answer({ option: 1 }))).toBeNull();
  });

  it("still takes the answer said in the conversation", () => {
    expect(doneAt("answer", apply(asking(), typedInto(CONDUCTOR, "yes\r")))).toBe(true);
  });
});

describe("the mission flow's end: the report and Memory (UI_BEHAVIOR, Practice window)", () => {
  it("finishes a while after the answer, with the Conductor's report", () => {
    expect(doneAt("finishing", answered())).toBe(false);
    const done = finish(answered());
    expect(doneAt("finishing", done)).toBe(true);
    expect(missionIn(done)!.report).not.toBeNull();
    expect(MISSION_WORLD.later!(done)).toBeNull();
  });

  it("keeps the decision in Memory only once the work is done", () => {
    const cards = (model: MissionModel) => MISSION_WORLD.snapshot(model, Date.now()).frames!.memory!.project!.rows.length;
    expect(cards(finish(answered()))).toBe(cards(answered()) + 1);
  });

  it("adds the part that takes password sign-in out only when the answer drops it", () => {
    const keys = (model: MissionModel) => missionIn(model)!.nodes.map((node) => node.key);
    expect(keys(answered())).not.toContain("drop");
    const dropped = apply(asking(), answer({ option: 2 }));
    expect(keys(dropped)).toContain("drop");
    expect(missionIn(finish(dropped))!.nodes.every((node) => node.status === "done")).toBe(true);
  });
});

describe("the mission's card as a desk tab (operator decision 2026-11-09; PRD lane-desk-pair-view D-13)", () => {
  it("opens beside the pane from the chip and goes with its tab's ✕, the lane drawing it while it stands", () => {
    const rest = (model: MissionModel) => MISSION_WORLD.snapshot(model, Date.now()).rest;
    const open = apply(planned(), { kind: "detail_open", payload: { item: { kind: "mission", mission: "practice-mission" } } });
    expect(doneAt("chip", open)).toBe(true);
    expect(frontCard(rest(open).workspace_view as WorkspaceView)).toEqual({ kind: "mission", mission: "practice-mission" });
    expect(rest(open).workspace_view!.open).toBe(true);
    // A card of anything else is not this world's; the mission's card again changes nothing it shows.
    expect(MISSION_WORLD.apply(planned(), { kind: "detail_open", payload: { item: { kind: "cost", workspace_id: "w" } } })).toBeNull();
    const closed = apply(open, { kind: "view_layout", payload: { workspace: { device_id: "local", path: "/" }, action: "close", display_id: "card-0" } });
    expect(doneAt("leave", closed)).toBe(true);
    expect(frontCard(rest(closed).workspace_view as WorkspaceView)).toBeNull();
    expect(rest(closed).workspace_view!.open).toBe(false);
  });
});
