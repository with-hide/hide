// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { followStack, type Stack } from "./stack";
import { backState, KEPT_UNDER, openAutomation, openBot, openBotAsk, openMission, openSettings, openThread, overAgent, patch, placeOf, placesBack, popBack, pressTab, resetForHost, setTab, startSent, openStart, usePhone, type Detail } from "./store";

// Which screens the phone draws follows the store alone: these say, for what a person does, which screen comes in or goes and which
// stay under it.

const initial = usePhone.getState();
const detail = (pane: string, more: Partial<Detail> = {}): Detail => ({ key: { device_id: "local", pane_id: pane }, view: "conversation", tab: "conversation", rows: null, moreAskedAt: null, conversation: null, olderAskedAt: null, looks: null, look: null, ask: null, running: null, queue: null, leftover: null, ...more });
let model: ReturnType<typeof followStack>;
let stop: () => void;
beforeEach(() => {
  usePhone.setState({ ...initial, screen: "app", groups: [], room: "r1" }, true);
  model = followStack();
  stop = model.subscribe(() => undefined);
  drawn();
});
afterEach(() => { stop(); usePhone.setState(initial, true); vi.unstubAllGlobals(); });

/** The page drew what the store says and its motion came to rest; what it drew. */
function drawn(): Stack {
  const stack = model.read();
  model.commit();
  if (stack.motion) model.settle(stack.motion.id);
  return stack;
}
const said = ({ top, under, leaving, motion }: Stack) => ({ top: top.key, under: under.map((page) => page.key), leaving: leaving?.key ?? null, motion: motion?.kind ?? null });

describe("the phone's stack of screens", () => {
  it("slides a mission in over its list and takes it off again, the list the same page all along", () => {
    setTab("missions");
    const list = drawn().top;
    openMission("m1");
    const over = drawn();
    expect(said(over)).toEqual({ top: "mission:m1", under: ["list:missions"], leaving: null, motion: "push" });
    expect(over.under[0]!.id).toBe(list.id);
    popBack();
    const back = drawn();
    expect(said(back)).toEqual({ top: "list:missions", under: [], leaving: "mission:m1", motion: "pop" });
    expect(back.top).toMatchObject({ id: list.id, from: null });
    expect(model.read().leaving).toBeNull();
  });

  it("keeps the screen under as it stood when it was covered, whatever the store hears since", () => {
    patch({ macName: "before" });
    openBot("hide");
    patch({ macName: "after" });
    const { top, under } = drawn();
    expect(top.from).toBeNull();
    expect(under[0]!.from!.getState()).toMatchObject({ macName: "before", botOpen: null });
  });

  it("covers an agent with the mission its chip opens, though the chip opens the page before it closes the detail", () => {
    patch({ detail: detail("a") });
    drawn();
    openMission("m1");
    patch({ detail: null });
    const over = drawn();
    expect(said(over)).toEqual({ top: "mission:m1", under: ["agent:local|a", "list:agents"], leaving: null, motion: "push" });
    expect(over.under[0]!.from!.getState().detail?.key.pane_id).toBe("a");
  });

  it("goes back to the agent it covered in one step, the same page with what it had read", () => {
    patch({ detail: detail("a", { conversation: "none", find: {} as never }) });
    const agent = drawn().top.id;
    openMission("m1");
    patch({ detail: null });
    drawn();
    popBack();
    const back = drawn();
    expect(said(back)).toEqual({ top: "agent:local|a", under: ["list:agents"], leaving: "mission:m1", motion: "pop" });
    expect(back.top.id).toBe(agent);
    expect(usePhone.getState().detail).toMatchObject({ conversation: "none", find: null });
  });

  it("slides another agent in over the conversation it was opened from, which going back shows again", () => {
    patch({ detail: detail("a", { conversation: "none" }) });
    const agent = drawn().top.id;
    usePhone.setState((state) => ({ backTrail: overAgent(state, { device_id: "local", pane_id: "b" }).backTrail, detail: detail("b", { over: true }) }));
    expect(said(drawn())).toEqual({ top: "agent:local|b", under: ["agent:local|a", "list:agents"], leaving: null, motion: "push" });
    // A page opened from there goes back to that agent, and the agent to the first.
    openMission("m1");
    patch({ detail: null });
    expect(said(drawn())).toMatchObject({ top: "mission:m1", under: ["agent:local|b", "agent:local|a", "list:agents"] });
    popBack();
    expect(said(drawn())).toMatchObject({ top: "agent:local|b", under: ["agent:local|a", "list:agents"], motion: "pop" });
    expect(placeOf(backState(usePhone.getState()))).toMatchObject({ kind: "agent", key: { pane_id: "a" } });
    popBack();
    const back = drawn();
    expect(said(back)).toMatchObject({ top: "agent:local|a", under: ["list:agents"], motion: "pop" });
    expect(back.top.id).toBe(agent);
    expect(usePhone.getState()).toMatchObject({ detail: { conversation: "none" }, backTrail: [] });
  });

  it("changes nothing for a frame, so no screen is drawn for one", () => {
    openMission("m1");
    const over = drawn();
    const rest = model.read();
    patch({ macName: "x", missions: [], usage: null });
    expect(model.read()).toBe(rest);
    expect(over.top.key).toBe("mission:m1");
  });

  it("stands a tapped notification's screen at once, over the list it goes back to", () => {
    patch({ bots: { bots: [{ id: "hide" }], rows: [], asks: [] } as never });
    drawn();
    openBotAsk("desk:12:4");
    expect(said(drawn())).toEqual({ top: "list:agents", under: [], leaving: null, motion: null });
    patch({ bots: { bots: [{ id: "hide" }], rows: [{ number: 12, bot: "hide" }], asks: [] } as never });
    openBotAsk("desk:12:4");
    expect(said(drawn())).toEqual({ top: "thread:hide:12", under: ["list:agents"], leaving: null, motion: null });
    // The next one is a press again.
    popBack();
    expect(drawn().motion?.kind).toBe("pop");
  });

  it("fades between the bar's lists, and keeps none of them", () => {
    pressTab("missions");
    expect(said(drawn())).toEqual({ top: "list:missions", under: [], leaving: null, motion: "tabs" });
  });

  it("holds nothing of a computer that was switched away from, but its list's own page", () => {
    const list = drawn().top.id;
    openBot("hide");
    drawn();
    resetForHost("all");
    patch({ room: "r2", groups: [] });
    expect(said(drawn())).toEqual({ top: "list:agents", under: [], leaving: null, motion: null });
    expect(model.read().top.id).not.toBe(list);
    const second = model.read().top.id;
    resetForHost("one");
    patch({ room: "r3" });
    expect(drawn().top.id).toBe(second);
  });

  it("lets a mission that left the record close, as going back from it does", () => {
    setTab("missions");
    drawn();
    openMission("m1");
    drawn();
    // The missions frame no longer lists it (`applyFrame`).
    patch({ missionOpen: null, backTrail: [] });
    expect(said(drawn())).toMatchObject({ top: "list:missions", under: [], motion: "pop" });
  });

  it("puts a sent thread in its draft's place without a slide, the room still under it", () => {
    openBot("hide");
    drawn();
    openStart("hide", 7);
    drawn();
    startSent("hide", 7, 12);
    expect(said(drawn())).toEqual({ top: "thread:hide:12", under: ["bot:hide", "list:agents"], leaving: null, motion: null });
  });

  it("opens Settings over its list and closes it", () => {
    openSettings();
    expect(said(drawn())).toMatchObject({ top: "settings", under: ["list:agents"], motion: "push" });
    popBack();
    expect(said(drawn())).toMatchObject({ top: "list:agents", under: [], leaving: "settings", motion: "pop" });
  });

  it("keeps at most the nearest few screens, and always the one back goes to", () => {
    for (let n = 1; n <= KEPT_UNDER + 3; n += 1) { openMission(`m${n}`); drawn(); }
    const deep = model.read();
    expect(deep.under.map((page) => page.key)).toEqual(Array.from({ length: KEPT_UNDER }, (_, index) => `mission:m${KEPT_UNDER + 2 - index}`));
    for (let n = 0; n < KEPT_UNDER + 1; n += 1) { popBack(); drawn(); }
    expect(said(model.read())).toMatchObject({ top: "mission:m2", under: ["mission:m1"] });
  });

  it("shows every kept screen's agent as it was left, the last of them too", () => {
    const read = (pane: string, over?: true) => detail(pane, { ...(over ? { over } : {}), conversation: { messages: [], updates: [{ id: 1, update: { pane } }], parts: {}, sessions: {}, before: null } as never });
    patch({ detail: read("a") });
    drawn();
    for (const pane of ["b", "c", "d"]) {
      usePhone.setState((state) => ({ backTrail: overAgent(state, { device_id: "local", pane_id: pane }).backTrail, detail: read(pane, true) }));
      drawn();
    }
    const { under } = model.read();
    expect(under.map((page) => page.key)).toEqual(["agent:local|c", "agent:local|b", "agent:local|a"]);
    expect(under).toHaveLength(KEPT_UNDER);
    for (const pane of ["c", "b", "a"]) {
      popBack();
      expect(usePhone.getState().detail).toMatchObject({ key: { pane_id: pane }, conversation: { updates: [{ update: { pane } }] } });
    }
  });

  it("draws the first screen alone while a notification's agent is on its way, in the app", () => {
    vi.stubGlobal("location", { ...window.location, protocol: "capacitor:" });
    usePhone.setState({ ...initial, screen: "app", pendingOpen: { device_id: "local", pane_id: "a" } }, true);
    const cold = followStack();
    expect(said(cold.read())).toEqual({ top: "waiting", under: [], leaving: null, motion: null });
    patch({ pendingOpen: null, groups: [], detail: detail("a") });
    expect(said(cold.read())).toEqual({ top: "agent:local|a", under: ["list:agents"], leaving: null, motion: null });
  });
});

it("draws the screen under before anyone goes there as going back leaves the store", () => {
  openBot("hide");
  openThread("hide", 12);
  patch({ detail: detail("a") });
  openAutomation("nightly");
  patch({ detail: null });
  // Each step back by itself says what the next screen is, and it is the one the record names next.
  for (const place of placesBack(usePhone.getState()).slice(1)) {
    const expected = backState(usePhone.getState());
    expect(placeOf(expected)).toMatchObject({ kind: place.kind });
    usePhone.setState(expected, true);
  }
  expect(placeOf(usePhone.getState())).toEqual({ kind: "list", tab: "agents" });
});
