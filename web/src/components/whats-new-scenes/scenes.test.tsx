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

});

describe("the devices scene", () => {
  it("lists every device as one row, presses 기기 추가 for its three choices, then SSH 서버, picks a Host that runs Hide, and it joins the list", async () => {
    const beats = [];
    for (const at of [0, SCENES.devices.stillAt, 5_300, 6_600, 7_600, 9_000, 10_500]) {
      const scene = await draw("devices", at);
      beats.push([
        scene.dataset.sceneBeat,
        [...scene.querySelectorAll<HTMLElement>("[data-add-choice]")].map((choice) => choice.dataset.addChoice).join(","),
        scene.querySelector<HTMLElement>("[data-scene-card]")?.dataset.sceneCard ?? null,
        scene.querySelector("[data-add-way-read]")?.textContent ?? null,
        scene.querySelector<HTMLElement>("[data-scene-joined] [data-device-status]")?.dataset.deviceStatus ?? null,
      ]);
    }
    expect(beats).toEqual([
      ["list", "", null, null, null],
      ["choose", "phone,ssh,hide", null, null, null],
      ["hosts", "", "none", null, null],
      ["hosts", "", "looking", null, null],
      ["hosts", "", "read", "Linux · Hide is there → connects without installing anything", null],
      ["hosts", "", "connecting", "Linux · Hide is there → connects without installing anything", null],
      ["paired", "", null, null, "live"],
    ]);
  });
});

describe("the connections scene", () => {
  it("lands a bot connection's post in its bot's room, answered there, while a full connection starts agents and a mission across Hide", async () => {
    const beats = [];
    for (const at of [0, 2_000, 3_500, 5_000, SCENES.connections.stillAt]) {
      const scene = await draw("connections", at);
      const posts = scene.querySelector<HTMLElement>("[data-scene-posts]")!;
      beats.push([
        scene.dataset.sceneBeat,
        posts.dataset.scenePosts,
        posts.querySelector('[data-post-author="connection"]')?.textContent ?? null,
        scene.querySelector<HTMLElement>("[data-scene-work]")!.dataset.sceneWork,
        scene.querySelector('[data-access-mode="full"] [data-access-line]')!.textContent,
      ]);
    }
    expect(beats).toEqual([
      ["rooms", "1", null, "0", "Used 18 hr. ago"],
      ["posted", "1,2", "assistantExternal connection", "0", "Used 18 hr. ago"],
      ["answered", "1,2", "assistantExternal connection", "0", "Used 18 hr. ago"],
      ["work", "1,2", "assistantExternal connection", "1", "Agents 1 · Used Just now"],
      ["work", "1,2", "assistantExternal connection", "3", "Agents 2 · Missions 1 · Used Just now"],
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
  it("switches the box to Codex, types and sends the operator's post, shows it in progress, then the session, 개요's report, the automation's 08:30 post and the ask with the tile's turn dot", async () => {
    const beats = [];
    for (const at of [0, 1_000, 2_200, 3_700, 6_500, 7_700, 8_900, 10_100, SCENES["hide-bots"].stillAt]) {
      const scene = await draw("hide-bots", at);
      const stateOf = (number: number) => scene.querySelector<HTMLElement>(`[data-desk-thread-row="${number}"] [data-desk-thread-state]`)?.dataset.deskThreadState ?? null;
      const dot = scene.querySelector<HTMLElement>('[data-sidebar-bot="invest"]')?.dataset.sidebarBotDot ?? null;
      beats.push([scene.dataset.sceneBeat, scene.querySelector<HTMLElement>("[data-scene-box]")!.dataset.sceneBox, stateOf(9), stateOf(10), scene.querySelector<HTMLElement>("[data-scene-glance]")!.dataset.sceneGlance, dot]);
    }
    expect(beats).toEqual([
      ["agent", "empty", null, null, "0", null],
      ["agent", "empty", null, null, "0", null],
      ["typing", "typing", null, null, "0", null],
      ["posted", "empty", "thinking", null, "0", "working"],
      ["started", "empty", "working", null, "0", "working"],
      ["gathered", "empty", "working", null, "1", "working"],
      ["automated", "empty", "working", "thinking", "1", "working"],
      ["briefed", "empty", "working", "done", "1", "working"],
      ["asks", "empty", "asking", "done", "1", "turn"],
    ]);
  });

  it("opens the box's agent menu on Claude Code, then the bar reads Codex and the post runs on it", async () => {
    const before = await draw("hide-bots", 0);
    expect(before.querySelector('[data-desk-bar="agent"]')?.textContent).toContain("Claude Code");
    expect(before.querySelector("[data-scene-agent-menu]")).toBeNull();
    const open = await draw("hide-bots", 1_000);
    expect([...open.querySelectorAll<HTMLElement>("[data-scene-agent-line]")].map((line) => [line.dataset.sceneAgentLine, line.dataset.state])).toEqual([["claude", "checked"], ["codex", "unchecked"]]);
    const after = await draw("hide-bots", 1_550);
    expect(after.querySelector("[data-scene-agent-menu]")).toBeNull();
    expect(after.querySelector('[data-desk-bar="agent"]')?.textContent).toContain("Codex");
    const answered = await draw("hide-bots", 6_500);
    expect(answered.querySelector('[data-desk-thread-row="9"] [data-bot-reply-agent]')?.getAttribute("data-bot-reply-agent")).toBe("codex");
    expect(answered.querySelector('[data-desk-thread-row="8"] [data-bot-reply-agent]')?.getAttribute("data-bot-reply-agent")).toBe("claude");
  });

  it("says the operator's post is in progress on its reply bar, then that a session gathers it, and 개요 lists the report", async () => {
    const progress = await draw("hide-bots", 3_700);
    expect(progress.querySelector('[data-desk-thread-row="9"] [data-desk-thread-working]')?.getAttribute("data-desk-thread-working")).toBe("thinking");
    const gathered = await draw("hide-bots", 7_700);
    expect(gathered.querySelector('[data-desk-thread-row="9"] [data-desk-thread-working]')).toBeNull();
    expect(gathered.querySelector('[data-desk-thread-row="9"] [data-desk-thread-preview]')?.textContent).toBe("Gathering it in a session.");
    expect(gathered.querySelector("[data-desk-glance-file]")?.textContent).toContain("watchlist-notes.md");
  });

  it("lists the room oldest first like a chat, the automation's post under its own name and outlined face below the operator's", async () => {
    const scene = await draw("hide-bots", SCENES["hide-bots"].stillAt);
    expect(scene.querySelector('[data-desk-thread-row="10"] [data-desk-thread-automation]')?.getAttribute("data-desk-thread-automation")).toBe("market-briefing");
    expect(scene.querySelector('[data-desk-thread-row="10"] [data-automation-face]')).not.toBeNull();
    expect(scene.querySelector('[data-desk-thread-row="9"] [data-desk-thread-automation]')).toBeNull();
    expect([...scene.querySelectorAll<HTMLElement>("[data-desk-thread-row]")].map((post) => post.dataset.deskThreadRow)).toEqual(["8", "9", "10"]);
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
