// @vitest-environment jsdom
// The What's new scenes drawn at their beats, as the gallery and the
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

  it("asks one sentence under the agent's answer once its tests end, until the answer is sent", async () => {
    vi.stubGlobal("URL", Object.assign(class extends URL {}, { createObjectURL: () => "blob:scene", revokeObjectURL: () => undefined }));
    const asked = [];
    for (const at of [2_800, 3_600, SCENES.conversation.stillAt]) {
      const scene = await draw("conversation", at);
      const ask = scene.querySelector<HTMLElement>("[data-desk-thread-ask-words]");
      asked.push([ask?.textContent ?? null, scene.querySelector("[data-desk-thread-ask-gone]") !== null]);
    }
    expect(asked).toEqual([[null, false], ["I raised the session expiry to 30 minutes. Does the sign-in screen still come back?", false], [null, false]]);
  });
});

describe("the devices scene", () => {
  it("lists every device as one row, presses 기기 추가 for its three choices, then 폰 for the one QR, and the phone joins the list", async () => {
    const beats = [];
    for (const at of [0, SCENES.devices.stillAt, 5_500, 8_500]) {
      const scene = await draw("devices", at);
      beats.push([
        scene.dataset.sceneBeat,
        scene.querySelectorAll('[data-device-section="computers"] [data-device-status], [data-device-section="computers"] [data-device-line]').length > 0,
        [...scene.querySelectorAll<HTMLElement>("[data-add-choice]")].map((choice) => choice.dataset.addChoice).join(","),
        scene.querySelector("[data-mobile-qr]") !== null,
        scene.querySelector('[data-device-section="phones"]') !== null,
      ]);
    }
    expect(beats).toEqual([
      ["list", true, "", false, false], ["choose", true, "phone,ssh,hide", false, false], ["qr", true, "", true, false], ["paired", true, "", false, true],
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
  it("takes an automation's 09:00 post and the operator's, starts a session and a mission, gathers them in 개요, then asks to merge with the tile's turn dot", async () => {
    const beats = [];
    for (const at of [0, 1_200, 2_400, 3_600, 5_000, 6_200, 7_200, SCENES["hide-bots"].stillAt]) {
      const scene = await draw("hide-bots", at);
      const stateOf = (number: number) => scene.querySelector<HTMLElement>(`[data-desk-thread-row="${number}"] [data-desk-thread-state]`)?.dataset.deskThreadState ?? null;
      const dot = scene.querySelector<HTMLElement>('[data-sidebar-bot="bugs"]')?.dataset.sidebarBotDot ?? null;
      beats.push([scene.dataset.sceneBeat, stateOf(9), stateOf(10), scene.querySelector<HTMLElement>("[data-scene-glance]")!.dataset.sceneGlance, scene.querySelector<HTMLElement>("[data-scene-week]")!.dataset.sceneWeek, dot]);
    }
    expect(beats).toEqual([
      ["room", null, null, "0", "before", null], ["automated", "working", null, "0", "before", "working"], ["tidied", "done", null, "0", "before", null],
      ["posted", "done", "thinking", "0", "before", "working"], ["started", "done", "working", "0", "before", "working"],
      ["gathered", "done", "working", "1", "before", "working"], ["counted", "done", "working", "1", "grown", "working"], ["asks", "done", "asking", "1", "grown", "turn"],
    ]);
  });

  it("writes the automation's post under its own name with the 자동화 chip, beside the operator's", async () => {
    const scene = await draw("hide-bots", SCENES["hide-bots"].stillAt);
    expect(scene.querySelector('[data-desk-thread-row="9"] [data-desk-thread-automation]')?.getAttribute("data-desk-thread-automation")).toBe("tidy-prs");
    expect(scene.querySelector('[data-desk-thread-row="9"] [data-automation-face]')).not.toBeNull();
    expect(scene.querySelector('[data-desk-thread-row="10"] [data-desk-thread-automation]')).toBeNull();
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
