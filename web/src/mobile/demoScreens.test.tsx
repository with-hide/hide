// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { closeDetail, openDetail, stop, start } from "./connection";
import { PhoneLanguageBoundary } from "./language";
import { SettingsScreen } from "./SettingsScreen";
import { PRIVACY_POLICY_URL } from "./SettingsParts";
import { setTab, openMission, usePhone } from "./store";
import { blockNetwork, type NetworkGuard } from "./demoNetworkGuard";

// What a person sees of the sample host: the marks that say it is a sample, on the screens a real host draws, with the sample data in them.

let network: NetworkGuard;
let root: Root;
let host: HTMLElement;
const text = () => document.body.textContent ?? "";
const settle = (ms = 400) => act(async () => { await vi.advanceTimersByTimeAsync(ms); });

beforeAll(async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  vi.useFakeTimers();
  network = blockNetwork((name, value) => vi.stubGlobal(name, value), () => vi.unstubAllGlobals());
  window.history.replaceState(null, "", "/p/5/?demo=1");
  start();
  host = document.body.appendChild(document.createElement("div"));
  root = createRoot(host);
  await act(async () => root.render(<><PhoneLanguageBoundary /><App /></>));
  await settle();
});

afterAll(async () => {
  await act(async () => root.unmount());
  stop();
  host.remove();
  vi.useRealTimers();
  network.release();
  localStorage.clear();
});

describe("the sample host's screens", () => {
  it("say on every screen that the data is a sample, with a way out", () => {
    expect(usePhone.getState().demo).toBe(true);
    const bar = document.querySelector("[data-phone-demo-bar]");
    expect(bar?.textContent).toContain("Demo · sample data");
    expect(bar?.querySelector("[data-phone-demo-exit]")?.textContent).toBe("Leave demo");
    // The host's name carries the pill that marks it as a sample.
    const name = [...document.querySelectorAll("button")].find((button) => button.textContent?.includes("Demo Mac"));
    expect(name?.querySelector("[data-phone-demo-sample]")?.textContent).toBe("Sample");
  });

  it("open no connection of any kind while they are drawn", () => {
    expect(network.calls).toEqual([]);
  });

  it("mark a row as the desktop's row does: its pull request, the mission it conducts, and the operator's star", async () => {
    // The row's press is a layer behind its content (the children chip is a press of its own): its name is on the press, its marks in the row.
    const rowOf = (pane: string) => document.querySelector(`[data-phone-row="local|${pane}"]`)!;
    const pressOf = (pane: string) => document.querySelector(`[data-phone-agent="local|${pane}"]`)!;
    // A Conductor's row wears its mission's chip with `!` while the mission waits on the operator; it asks, in 내 차례.
    await act(async () => setTab("agents"));
    const chip = rowOf("a1").querySelector('[data-phone-row-mission="mission-release"]');
    expect(chip?.textContent).toBe("!2/6");
    expect(rowOf("a6").querySelector("[data-revisit-star]")).toBeNull();
    // A step's worker gets none, as the starred row.
    expect(rowOf("a3").querySelector("[data-phone-row-mission]")).toBeNull();
    expect(rowOf("a3").querySelector('[data-phone-row-pr="pending"]')?.textContent).toContain("2091");
    // In 다시 볼 것 the star takes the mark's place, and the row's name says it.
    const starred = rowOf("a7");
    expect(starred.closest('[data-phone-group="revisit"]')).not.toBeNull();
    expect(starred.querySelector('[data-phone-mark="star"]')).not.toBeNull();
    expect(pressOf("a7").getAttribute("aria-label")).toContain("Starred to revisit");
  });

  it("list the agents by group, with a parent's children under it", async () => {
    // One list on 에이전트, the desktop sidebar's (mission-135): 내 차례 and 읽을 것 lead it.
    await act(async () => setTab("agents"));
    expect(document.querySelector('[data-phone-group="needs_you"]')).not.toBeNull();
    expect(document.querySelector('[data-phone-group="done"]')).not.toBeNull();
    expect(document.querySelector('[data-phone-group="working"]')).not.toBeNull();
    expect(text()).toContain("Address review comments");
    expect(text()).toContain("Fix the Windows path test");
    // In the desktop sidebar's order: 내 차례, 읽을 것, then 작업 중.
    const order = [...document.querySelectorAll<HTMLElement>("[data-phone-group]")].map((group) => group.dataset.phoneGroup);
    expect(order.indexOf("needs_you")).toBeLessThan(order.indexOf("done"));
    expect(order.indexOf("done")).toBeLessThan(order.indexOf("working"));
  });

  it("link a step's worker to its mission and its pull request, and a chip opens that page", async () => {
    await act(async () => openDetail({ device_id: "local", pane_id: "a3" }));
    await settle(50);
    const mission = document.querySelector<HTMLElement>('[data-phone-detail-mission="mission-release"]')!;
    // The chip draws the desktop's mission face: `!` for the operator's turn, the mission mark and its steps; its name says the mission and the step.
    expect(mission.textContent).toBe("!2/6");
    expect(mission.querySelector("svg.lucide-waypoints")).not.toBeNull();
    expect(mission.getAttribute("aria-label")).toContain("Prepare release 1.2.0");
    expect(mission.getAttribute("aria-label")).toContain("Rehearse the migration");
    expect(document.querySelector("[data-phone-detail-pr]")?.textContent).toContain("2091");
    await act(async () => mission.click());
    expect(usePhone.getState().detail).toBeNull();
    expect(usePhone.getState().tab).toBe("missions");
    expect(usePhone.getState().missionOpen).toBe("mission-release");
    await act(async () => setTab("agents"));
  });

  it("open an agent on its conversation from the first frame, before the sample host answers, and never on the terminal", async () => {
    await act(async () => openDetail({ device_id: "local", pane_id: "a4" }));
    const looks = () => ({ answered: usePhone.getState().detail!.conversation !== null, tab: document.querySelector('[data-phone-view="conversation"]')?.getAttribute("data-state"), terminal: document.querySelector("[data-phone-scrollback]") !== null });
    expect(looks()).toEqual({ answered: false, tab: "active", terminal: false });
    await settle();
    expect(looks()).toEqual({ answered: true, tab: "active", terminal: false });
    await act(async () => closeDetail());
  });

  it("open the host sheet on the sample host, which leads to the real connect flow and back", async () => {
    const trigger = [...document.querySelectorAll<HTMLButtonElement>("button")].find((button) => button.textContent?.includes("Demo Mac"))!;
    await act(async () => trigger.click());
    await settle(50);
    const panel = document.querySelector("[data-phone-demo-panel]");
    expect(panel?.textContent).toContain("Everything here is sample data");
    expect(panel?.querySelector("[data-phone-demo-connect]")?.textContent).toBe("Connect a real computer");
    // No saved host is listed beside it: the sample is the only host the sheet knows.
    expect(document.querySelector("[data-phone-host-revoked]")).toBeNull();
  });

  it("fill the missions and pull request tabs", async () => {
    await act(async () => setTab("missions"));
    expect(text()).toContain("Prepare release 1.2.0");
    await act(async () => openMission("mission-release"));
    expect(text()).toContain("The signing certificate expired");
    // It asks, so it opens on its list; the map is behind the head's button.
    expect(document.querySelectorAll("[data-phone-mission-steps] [data-phone-step]")).toHaveLength(6);
    await act(async () => document.querySelector<HTMLButtonElement>("[data-phone-mission-map-toggle]")!.click());
    const graph = document.querySelector("[data-phone-mission-map]")!;
    expect(graph.querySelectorAll("[data-mission-node]")).toHaveLength(6);
    expect(graph.querySelector("[data-dependency-graph]")).not.toBeNull();
    await act(async () => setTab("prs"));
    expect(text()).toContain("fix: keep Windows paths on the wire");
    expect(text()).toContain("feat: show children on the phone list");
  });
});

describe("the Settings tab", () => {
  it("links to the privacy policy, opened outside the app", async () => {
    await act(async () => root.render(<><PhoneLanguageBoundary /><SettingsScreen onBack={() => undefined} /></>));
    const link = document.querySelector<HTMLAnchorElement>("[data-phone-setting=privacy]")!;
    expect(link.textContent).toBe("Privacy policy");
    expect(link.getAttribute("href")).toBe("https://withhide.dev/privacy");
    expect(PRIVACY_POLICY_URL).toBe(link.href);
    expect(link.target).toBe("_blank");
    expect(link.rel).toContain("noopener");
  });

  it("shows the sample computer with a way out that only leaves the demo, and no notification control", async () => {
    await act(async () => { usePhone.setState({ demo: true }); root.render(<><PhoneLanguageBoundary /><SettingsScreen onBack={() => undefined} /></>); });
    const computers = document.querySelector('[data-phone-settings-section="computers"]')!;
    expect(computers.querySelector("[data-phone-demo-sample]")).not.toBeNull();
    expect(computers.querySelector("[data-phone-demo-connect]")?.textContent).toBe("Connect a real computer");
    expect(computers.querySelector("[data-phone-demo-leave]")?.textContent).toBe("Leave demo");
    expect(computers.textContent).toContain("Everything here is sample data");
    expect(document.querySelector("[data-phone-notifications] [role=switch]")).toBeNull();
    await act(async () => usePhone.setState({ demo: false }));
  });
});
