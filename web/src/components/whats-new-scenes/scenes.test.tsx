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
    for (const at of [0, SCENES.devices.stillAt, 6_500, 9_500]) {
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
  it("types and sends the operator's post, shows it in progress, then the started reply, the automation's 09:00 post, 개요 and the ask with the tile's turn dot", async () => {
    const beats = [];
    for (const at of [0, 1_000, 2_500, 5_200, 6_500, 7_600, 8_800, 9_600, SCENES["hide-bots"].stillAt]) {
      const scene = await draw("hide-bots", at);
      const stateOf = (number: number) => scene.querySelector<HTMLElement>(`[data-desk-thread-row="${number}"] [data-desk-thread-state]`)?.dataset.deskThreadState ?? null;
      const dot = scene.querySelector<HTMLElement>('[data-sidebar-bot="bugs"]')?.dataset.sidebarBotDot ?? null;
      beats.push([scene.dataset.sceneBeat, scene.querySelector<HTMLElement>("[data-scene-box]")!.dataset.sceneBox, stateOf(9), stateOf(10), scene.querySelector<HTMLElement>("[data-scene-glance]")!.dataset.sceneGlance, scene.querySelector<HTMLElement>("[data-scene-week]")!.dataset.sceneWeek, dot]);
    }
    expect(beats).toEqual([
      ["room", "empty", null, null, "0", "before", null],
      ["typing", "typing", null, null, "0", "before", null],
      ["posted", "empty", "thinking", null, "0", "before", "working"],
      ["started", "empty", "working", null, "0", "before", "working"],
      ["automated", "empty", "working", "thinking", "0", "before", "working"],
      ["tidied", "empty", "working", "done", "0", "before", "working"],
      ["gathered", "empty", "working", "done", "1", "before", "working"],
      ["counted", "empty", "working", "done", "1", "grown", "working"],
      ["asks", "empty", "asking", "done", "1", "grown", "turn"],
    ]);
  });

  it("says the operator's post is in progress on its reply bar, then names where its work went", async () => {
    const progress = await draw("hide-bots", 2_500);
    expect(progress.querySelector('[data-desk-thread-row="9"] [data-desk-thread-working]')?.getAttribute("data-desk-thread-working")).toBe("thinking");
    const started = await draw("hide-bots", 5_200);
    expect(started.querySelector('[data-desk-thread-row="9"] [data-desk-thread-working]')).toBeNull();
    expect(started.querySelector('[data-desk-thread-row="9"] [data-desk-thread-preview]')?.textContent).toBe("Mission started.");
  });

  it("writes the automation's post under its own name and outlined face with the 자동화 chip, above the operator's", async () => {
    const scene = await draw("hide-bots", SCENES["hide-bots"].stillAt);
    expect(scene.querySelector('[data-desk-thread-row="10"] [data-desk-thread-automation]')?.getAttribute("data-desk-thread-automation")).toBe("tidy-prs");
    expect(scene.querySelector('[data-desk-thread-row="10"] [data-automation-face]')).not.toBeNull();
    expect(scene.querySelector('[data-desk-thread-row="9"] [data-desk-thread-automation]')).toBeNull();
    expect([...scene.querySelectorAll<HTMLElement>("[data-scene-post]")].map((post) => post.dataset.scenePost)).toEqual(["10", "9", "8"]);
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
