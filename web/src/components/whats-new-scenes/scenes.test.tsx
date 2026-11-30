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
  it("shows the terminal, turns it into the conversation on the bubble's press, and turns it back", async () => {
    const beats = [];
    for (const at of [0, 1_800, SCENES.conversation.stillAt, 7_500, SCENES.conversation.loopMs - 1]) {
      const scene = await draw("conversation", at);
      beats.push([scene.dataset.sceneBeat, scene.querySelector("[data-scene-toggle]")!.getAttribute("data-scene-toggle")]);
    }
    expect(beats).toEqual([["terminal", "off"], ["turning", "on"], ["conversation", "on"], ["turning", "off"], ["terminal", "off"]]);
  });

  it("draws one of the two at rest: the terminal before the press, the conversation at its still moment", async () => {
    const shown = async (at: number) => {
      const scene = await draw("conversation", at);
      return [scene.querySelector<HTMLElement>("[data-scene-terminal]")!.style.visibility, scene.querySelector<HTMLElement>("[data-scene-conversation]")!.style.visibility];
    };
    expect(await shown(0)).toEqual(["visible", "hidden"]);
    expect(await shown(SCENES.conversation.stillAt)).toEqual(["hidden", "visible"]);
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
