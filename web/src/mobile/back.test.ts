import { afterEach, describe, expect, it } from "vitest";
import { BACK_TRAIL_CAP, openAutomation, openBot, openMission, openPr, openThread, patch, placeOf, popBack, setTab, usePhone, type Detail, type PhonePlace } from "./store";

// mission-131: back goes where a screen was opened from, through one back record in the phone's store, so a page opened from
// another tab (a mission from an agent's chip, a thread from 알림) returns to its opener rather than its own tab's list.

const initial = usePhone.getState();
afterEach(() => usePhone.setState(initial, true));

const KEY = { device_id: "local", pane_id: "w1:p1" };
/** An agent's detail open over the 에이전트 list, on its conversation. */
const onAgent = () => patch({ tab: "agents", detail: { key: KEY, tab: "conversation" } as Detail });
const agentPlace: PhonePlace = { kind: "agent", key: KEY, view: "conversation", under: { kind: "list", tab: "agents" } };

describe("the phone's back record", () => {
  it.each([
    ["a mission from an agent's chip", () => openMission("m1"), { kind: "mission", id: "m1" }],
    ["a pull request from an agent's chip", () => openPr("github.com/o/r#7"), { kind: "pr", key: "github.com/o/r#7" }],
    ["an automation from an agent's row", () => openAutomation("nightly"), { kind: "automation", id: "nightly" }],
    ["a bot's room", () => openBot("hide"), { kind: "bot", id: "hide" }],
    ["a bot's thread", () => openThread("hide", 12), { kind: "thread", bot: "hide", thread: 12 }],
  ] as const)("returns from %s to the agent it was opened from", (_name, open, place) => {
    onAgent();
    open();
    // The chip closes the detail after it opened the page, as `Detail.tsx` does; the record already holds the agent.
    patch({ detail: null });
    expect(placeOf(usePhone.getState())).toEqual(place);
    expect(popBack()).toEqual(agentPlace);
    expect(usePhone.getState()).toMatchObject({ tab: "agents", missionOpen: null, prOpen: null, automationOpen: null, botOpen: null, threadOpen: null, backTrail: [] });
  });

  it("steps back through pages opened from the 에이전트 tab's bot section: a bot's room, its thread, an automation the thread names", () => {
    setTab("agents");
    openBot("hide");
    openThread("hide", 12);
    openAutomation("nightly");
    expect(placeOf(usePhone.getState())).toEqual({ kind: "automation", id: "nightly" });
    expect(popBack()).toEqual({ kind: "thread", bot: "hide", thread: 12 });
    expect(popBack()).toEqual({ kind: "bot", id: "hide" });
    expect(popBack()).toEqual({ kind: "list", tab: "agents" });
    expect(usePhone.getState()).toMatchObject({ tab: "agents", automationOpen: null, botOpen: null, threadOpen: null });
    // Nothing left: the page's own back decides (`goBack`'s fallback).
    expect(popBack()).toBeNull();
  });

  it("returns from a mission opened on 알림 to 알림, and a press on a tab starts the record over", () => {
    setTab("attention");
    openMission("m1");
    expect(usePhone.getState().tab).toBe("missions");
    expect(popBack()).toEqual({ kind: "list", tab: "attention" });
    expect(usePhone.getState()).toMatchObject({ tab: "attention", missionOpen: null });
    openMission("m1");
    setTab("prs");
    expect(usePhone.getState().backTrail).toEqual([]);
  });

  it("adds nothing when the screen on view is opened again, and keeps the newest screens past its cap", () => {
    setTab("missions");
    openMission("m1");
    openMission("m1");
    expect(usePhone.getState().backTrail).toEqual([{ kind: "list", tab: "missions" }]);
    for (let n = 0; n < BACK_TRAIL_CAP + 4; n++) openMission(`m${n + 2}`);
    const trail = usePhone.getState().backTrail;
    expect(trail).toHaveLength(BACK_TRAIL_CAP);
    expect(trail.at(-1)).toEqual({ kind: "mission", id: `m${BACK_TRAIL_CAP + 4}` });
  });
});
