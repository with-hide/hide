import { describe, expect, it } from "vitest";
import { missionEntry } from "../../missionList";
import { awaitsOperator, missionAsks, paneChipWords, turnItems } from "../../missions";
import { missionListed, noticesOf } from "../../notices";
import { withNotices } from "../../noticeStandIn";
import { frontCard, type WorkspaceView } from "../../workspace";
import "../chapters";
import chapter from "../chapters/mission";
import type { CoreEvent } from "../world";
import { BEATS, CONDUCTOR, MISSION_ID, MISSION_WORLD, type MissionModel } from "./mission";

const step = (id: string) => chapter.steps.find((one) => one.id === id)!;
/** Where the learner stands in step `id`: yet to act, waiting on the world, or done. */
const at = (id: string, model: MissionModel) => (step(id).done!(model) ? "done" : step(id).begun?.(model) ? "waiting" : "open");
const typedInto = (pane_id: string, text: string): CoreEvent => ({ kind: "key", payload: { pane_id, bytes_base64: btoa(text) } });
/** The banner's answer, as `actions.answerMission` dispatches it. */
const answer = (payload: Record<string, unknown>): CoreEvent => ({ kind: "mission_answer", payload: { mission: MISSION_ID, key: 1, ...payload } });
const openMap: CoreEvent = { kind: "detail_open", payload: { item: { kind: "mission", mission: MISSION_ID } } };
const apply = (model: MissionModel, event: CoreEvent) => MISSION_WORLD.apply(model, event)!;
/** The Conductor's own turn ending: the beat the world asks for, played. */
const beat = (model: MissionModel) => apply(model, MISSION_WORLD.later!(model)!.event);
const rest = (model: MissionModel) => MISSION_WORLD.snapshot(model, Date.now()).rest;
const missionIn = (model: MissionModel) => rest(model).missions!.items[0] ?? null;

const planning = () => apply(MISSION_WORLD.initial(), typedInto(CONDUCTOR, "a mission\r"));
const planned = () => beat(planning());
const running = () => apply(planned(), typedInto(CONDUCTOR, "go\r"));
const asking = () => beat(beat(running()));
/** The work after the answer runs to the end: the mail, the check, the report. */
const finish = (model: MissionModel) => beat(beat(beat(model)));
const answered = () => apply(asking(), answer({ option: 1 }));

describe("the first chapter's plan, approved before anything runs (UI_BEHAVIOR, Practice window)", () => {
  it("plans for a while after the words, then the plan stands and asks for the go with no worker started", () => {
    expect(at("ask", MISSION_WORLD.initial())).toBe("open");
    expect(at("ask", planning())).toBe("waiting");
    expect(missionIn(planning())).toBeNull();
    const model = planning();
    expect(MISSION_WORLD.later!(model)!.at - model.times[1]!).toBe(BEATS[1]);
    expect(at("ask", planned())).toBe("done");
    expect(missionIn(planned())!.status).toBe("planning");
    expect(missionIn(planned())!.nodes.map((node) => node.status)).toEqual(Array(6).fill("planned"));
    expect(MISSION_WORLD.panes(planned())).toEqual([CONDUCTOR]);
    expect(MISSION_WORLD.later!(planned())).toBeNull();
  });

  it("starts the parts as the ones they wait on finish, two at a time, until the question comes", () => {
    const working = (model: MissionModel) => missionIn(model)!.nodes.filter((node) => node.status === "working").map((node) => node.key);
    expect(at("go", planned())).toBe("open");
    expect(at("go", running())).toBe("waiting");
    expect(working(running())).toEqual(["survey"]);
    expect(working(beat(running()))).toEqual(["db", "screen"]);
    expect(at("go", asking())).toBe("done");
    expect(working(asking())).toEqual(["screen", "api"]);
  });
});

describe("the first chapter's question, on the mission's own row in 내 차례 (UI_BEHAVIOR, Practice window)", () => {
  const raised = (model: MissionModel) => missionAsks(rest(model).missions!.items, rest(model).navigator!.agent_scope!.mission_asks ?? []).map((ask) => ask.lead.kind);

  it("stands on the mission's row while it waits, never on the Conductor's, and the merge stands there at the end", () => {
    const conductor = (model: MissionModel) => MISSION_WORLD.snapshot(model, Date.now()).agents.find((row) => row.pane_id === CONDUCTOR)!.group;
    expect(raised(running())).toEqual([]);
    expect([raised(asking()), conductor(asking())]).toEqual([["decision"], "working"]);
    expect(raised(answered())).toEqual([]);
    expect(raised(finish(answered()))).toEqual(["landing"]);
  });

  it("gives the Conductor's choices and the one it recommends", () => {
    const question = missionIn(asking())!.question!;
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

  it("opens the map beside the pane from the row, and its tab's ✕ takes it away", () => {
    expect(at("turn", asking())).toBe("open");
    const open = apply(asking(), openMap);
    expect(at("turn", open)).toBe("done");
    expect(frontCard(rest(open).workspace_view as WorkspaceView)).toEqual({ kind: "mission", mission: MISSION_ID });
    expect(rest(open).workspace_view!.open).toBe(true);
    // A card of anything else is not this world's.
    expect(MISSION_WORLD.apply(asking(), { kind: "detail_open", payload: { item: { kind: "cost", workspace_id: "w" } } })).toBeNull();
    const closed = apply(open, { kind: "view_layout", payload: { workspace: { device_id: "local", path: "/" }, action: "close", display_id: "card-0" } });
    expect(frontCard(rest(closed).workspace_view as WorkspaceView)).toBeNull();
    expect(rest(closed).workspace_view!.open).toBe(false);
  });

  it("changes the plan on a pressed choice, a written answer or words to the Conductor, which reads which", () => {
    const model = asking();
    const chosen = missionIn(model)!.question!.options![0]!;
    for (const [given, words] of [[{ option: 1 }, chosen], [{ text: "  keep them apart  " }, "keep them apart"]] as const) {
      const after = apply(model, answer(given));
      expect(at("answer", after)).toBe("waiting");
      expect(missionIn(after)!.decision).toBeNull();
      expect(MISSION_WORLD.screen(after, CONDUCTOR, 200)).toContain(`→ ${words}`);
    }
    expect(at("answer", apply(model, typedInto(CONDUCTOR, "yes\r")))).toBe("waiting");
  });

  it("refuses an answer to another question, a choice it never gave, or one with nothing asked", () => {
    const model = asking();
    expect(MISSION_WORLD.apply(model, answer({ key: 2, option: 1 }))).toBeNull();
    expect(MISSION_WORLD.apply(model, answer({ option: 9 }))).toBeNull();
    expect(MISSION_WORLD.apply(model, answer({ text: "   " }))).toBeNull();
    expect(MISSION_WORLD.apply(running(), answer({ option: 1 }))).toBeNull();
  });
});

describe("the first chapter's end (UI_BEHAVIOR, Practice window)", () => {
  it("runs to the Conductor's report by itself after the answer", () => {
    const done = finish(answered());
    expect(at("answer", done)).toBe("done");
    expect(missionIn(done)!.report).not.toBeNull();
    expect(MISSION_WORLD.later!(done)).toBeNull();
  });

  it("adds the part that takes password sign-in out only when the answer drops it", () => {
    const keys = (model: MissionModel) => missionIn(model)!.nodes.map((node) => node.key);
    expect(keys(answered())).not.toContain("drop");
    const dropped = apply(asking(), answer({ option: 2 }));
    expect(keys(dropped)).toContain("drop");
    expect(missionIn(finish(dropped))!.nodes.every((node) => node.status === "done")).toBe(true);
  });
});
