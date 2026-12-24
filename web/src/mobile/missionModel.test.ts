import { expect, it } from "vitest";
import { initializeInterfaceI18n } from "../i18n/instance";
import { rowLine, rowMark } from "../missionList";
import type { PhoneMission, PhoneMissionNode } from "./protocol";
import { stepState } from "./missionModel";

const t = initializeInterfaceI18n("en").getFixedT(null, "translation");

// The phone has no word of the operator's stop itself: its frame tells each
// resting step as stopped and asleep (`hide-core/src/agent_state/tally/phone/missions.rs`,
// `a_stopped_missions_resting_step_reads_as_one_no_one_works`), and these are the rules a phone draws it by.
it("draws a stopped mission's resting step stopped, never asleep or at work, and its row still with no step as the one worked now", () => {
  const node = { key: "a", title: "Token table", kind: "change", depends_on: [], status: "working", blocked: null, attention: null, landing: null, criteria: [], agent_runtime: "asleep", work: { state: "stopped" } } as unknown as PhoneMissionNode;
  const mission = { id: "mission-1", status: "running", decision: null, answer: null, conductor: { present: true }, nodes: [node], asks: [], landing_order: [] } as unknown as PhoneMission;
  const state = stepState(mission, node, t);
  expect([state.word, state.asleep, state.working, state.turn]).toEqual(["Stopped", null, false, false]);
  expect(rowMark({ mission, group: "running" })).toBe("waiting");
  expect(rowLine(mission, null)).toBeNull();
});
