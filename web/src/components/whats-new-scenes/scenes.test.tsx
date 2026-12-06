// @vitest-environment jsdom
// The 1.3.0 What's new scenes drawn at their beats, as the gallery and the
// window draw them: a scene is a pure drawing of one moment of its loop, so
// each beat is read from what it draws, with no timer running.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "../ui/tooltip";
import { SCENES, type SceneName } from ".";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
let root: Root | null = null;
afterEach(async () => {
  await act(async () => root?.unmount());
  root = null;
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

async function draw(name: SceneName, at: number): Promise<HTMLElement> {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  // The conversation measures its rows as the pane's does; jsdom has no layout.
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const { Draw } = SCENES[name];
  root ??= createRoot(document.body.appendChild(document.createElement("div")));
  await act(async () => root!.render(<TooltipProvider><Draw at={at} /></TooltipProvider>));
  return document.querySelector<HTMLElement>(`[data-whats-new-scene="${name}"]`)!;
}

describe("the conversation scene", () => {
  it("turns the terminal into the conversation, ends the background tests, sends a picture and a log, and opens the picture large", async () => {
    vi.stubGlobal("URL", Object.assign(class extends URL {}, { createObjectURL: () => "blob:scene", revokeObjectURL: () => undefined }));
    const beats = [];
    for (const at of [0, 1_800, 2_800, 3_600, 6_000, 10_000, SCENES.conversation.stillAt]) {
      const scene = await draw("conversation", at);
      beats.push([scene.dataset.sceneBeat, scene.querySelector("[data-scene-toggle]")!.getAttribute("data-scene-toggle"), scene.querySelector("[data-scene-picture]") !== null]);
    }
    expect(beats).toEqual([
      ["terminal", "off", false], ["turning", "on", false], ["conversation", "on", false], ["background", "on", false],
      ["answer", "on", false], ["picture", "on", true], ["sent", "on", false],
    ]);
  });
});

describe("the connect scene", () => {
  it("compares the two ways, presses 서버로 연결 on the SSH device, runs the switch's steps and ends connected as a server", async () => {
    const seen = [];
    for (const at of [0, SCENES.connect.stillAt, 6_000, 8_100, SCENES.connect.loopMs - 1]) {
      const scene = await draw("connect", at);
      seen.push([scene.dataset.sceneBeat, scene.querySelector("[data-device-way]")!.getAttribute("data-device-way"), scene.querySelector("[data-device-switch-step]")?.getAttribute("data-device-switch-step") ?? null]);
    }
    expect(seen).toEqual([
      ["awake", "scene-mini:ssh", null],
      ["asleep", "scene-mini:ssh", null],
      ["switching", "scene-mini:ssh", "checking"],
      ["switching", "scene-mini:ssh", "connecting"],
      ["server", "scene-mini:server", null],
    ]);
  });

  it("offers the switch at its still moment, beside the rows of what keeps going while this computer sleeps", async () => {
    const scene = await draw("connect", SCENES.connect.stillAt);
    expect(scene.querySelector('[data-device-switch="scene-mini"]')?.textContent).toBe("Connect as a server");
    expect(scene.querySelectorAll("[data-device-way-keeps]")).toHaveLength(2);
  });
});

describe("the Hide Bot scene", () => {
  it("takes a post, thinks, starts a session and a mission, gathers them in 개요, then asks to merge with the tile's turn dot", async () => {
    const beats = [];
    for (const at of [0, 1_200, 3_000, 4_500, 6_000, SCENES["hide-bots"].stillAt]) {
      const scene = await draw("hide-bots", at);
      const post = scene.querySelector('[data-desk-thread-row="9"]');
      const state = post?.querySelector<HTMLElement>("[data-desk-thread-state]")?.dataset.deskThreadState ?? null;
      const dot = scene.querySelector<HTMLElement>('[data-sidebar-bot="bugs"]')?.dataset.sidebarBotDot ?? null;
      beats.push([scene.dataset.sceneBeat, state, scene.querySelector<HTMLElement>("[data-scene-glance]")!.dataset.sceneGlance, scene.querySelector<HTMLElement>("[data-scene-week]")!.dataset.sceneWeek, dot]);
    }
    expect(beats).toEqual([
      ["room", null, "0", "before", null], ["posted", "thinking", "0", "before", "working"], ["started", "working", "0", "before", "working"],
      ["gathered", "working", "1", "before", "working"], ["counted", "working", "1", "grown", "working"], ["asks", "asking", "1", "grown", "turn"],
    ]);
  });
});

describe("the phone scene", () => {
  it("opens on every computer's 알림, presses 에이전트, opens an agent and puts its steps on the rail one at a time", async () => {
    const beats = [];
    for (const at of [0, 3_500, 5_200, 6_400, SCENES.phone.stillAt]) {
      const scene = await draw("phone", at);
      const tab = scene.querySelector<HTMLElement>("[data-phone-tabs]")?.dataset.phoneTabs ?? null;
      const groups = [...scene.querySelectorAll<HTMLElement>("[data-phone-group]")].map((group) => group.dataset.phoneGroup);
      beats.push([scene.dataset.sceneBeat, tab, groups, scene.querySelectorAll("[data-phone-writer]").length]);
    }
    expect(beats).toEqual([
      ["attention", "attention", ["needs_you", "done"], 0], ["agents", "agents", ["working"], 0],
      ["conversation", null, [], 1], ["conversation", null, [], 2], ["conversation", null, [], 3],
    ]);
  });
});
