// The desktop's side of `contracts/fixtures/mission-card.json`: a step's worker row and steps bar as the desktop's card decides
// them, which the core's phone frame must send the same (its test reads the same cases), so the two screens never name a worker
// or draw a bar differently; a gate's pin is the core's, and the desktop draws it between the cells of the bar it draws.
import { describe, expect, it } from "vitest";
import table from "../../contracts/fixtures/mission-card.json";
import { nodeRun } from "./missionParts";
import { itemNames, nodeSteps } from "./missions";
import type { BackgroundAi, Device, MissionNode } from "./snapshot";
import { blankMissionNode } from "./blankRows";

const devices = [table.device] as unknown as Device[];
const ai = table.background_ai as unknown as BackgroundAi;

function node(extra: Record<string, unknown>): MissionNode {
  return { ...blankMissionNode(), key: "a", title: "a", kind: "change", depends_on: [], status: "planned", blocked: null, delivery: "pr", worker: null, agent_id: null, pane_id: null, machine: null, pr: null, base_pr: null, branch: null, pr_state: null, pr_url: null, stage: null, attempts: 0, line: null, change: null, review: null, criteria: [], criteria_met: 0, criteria_skipped: 0, steps: [], brief_bytes: null, external: null, unread: false, reopened: 0, started_at_unix_ms: null, finished_at_unix_ms: null, commit: null, landing: null, verdict: null, checks: null, attention: null, hide: null, prs: [], ...extra } as MissionNode;
}

describe("a step's card facts, as the core sends them to the phone", () => {
  for (const one of table.cases) {
    it(one.name, () => {
      const step = node(one.node);
      const ran = itemNames(devices, ai, "local", step.launched?.agent, step.launched?.profile ?? null, { gone: "gone", builtIn: "built in" });
      const plan = itemNames(devices, ai, "local", step.worker?.agent, step.worker?.profile ? { id: step.worker.profile } : null, { gone: "gone", builtIn: "built in" });
      const run = nodeRun(step, ran, plan, { auto: "auto" });
      expect(run ? { from: run.from, agent: run.agent, ...(run.model ? { model: run.model } : {}) } : null).toEqual(one.run);
      const steps = nodeSteps(step);
      const now = steps?.now && step.status === "working" ? steps.now : null;
      expect(steps ? { source: steps.source, tones: steps.steps.map((cell) => cell.tone), ...(now ? { now } : {}) } : null).toEqual(one.step_bar);
      if ("pin" in one) {
        // The core puts the pin between two cells of the bar the desktop draws, or at either end of it.
        expect(steps).not.toBeNull();
        expect(one.pin).toBeGreaterThanOrEqual(0);
        expect(one.pin).toBeLessThanOrEqual(steps!.steps.length);
      }
    });
  }
});
