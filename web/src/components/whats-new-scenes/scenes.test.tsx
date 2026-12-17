// @vitest-environment jsdom
// The What's new scenes drawn at their beats, as the gallery and the
// window draw them: a scene is a pure drawing of one moment of its loop, so
// each beat is read from what it draws, with no timer running.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "../ui/tooltip";
import { SCENES, type SceneName } from ".";
import { layOutConversation } from "../desk/thread-test-layout";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
let root: Root | null = null;
afterEach(async () => {
  await act(async () => root?.unmount());
  root = null;
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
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
  it("has a bot connection hand one bot work, read its question and answer it, then resume work", async () => {
    const beats = [];
    for (const at of [0, 1_200, 2_000, 3_400, SCENES.connections.stillAt, SCENES.connections.loopMs - 1]) {
      const scene = await draw("connections", at);
      beats.push([
        scene.dataset.sceneAct,
        scene.querySelector("[data-scene-caption]")!.textContent,
        scene.querySelector("[data-scene-wire-words]")?.textContent ?? null,
        [...scene.querySelectorAll<SVGTextElement>("[data-scene-ai-line]")].map((line) => line.textContent),
        scene.querySelector('[data-scene-agent="bot"]') !== null,
        scene.querySelector<HTMLElement>("[data-scene-all]")?.dataset.sceneAll ?? null,
      ]);
    }
    expect(beats).toEqual([
      ["bot", "Bot connection · With this bot only", null, [], false, null],
      ["bot", "Bot connection · With this bot only", "Hands over work", [], false, null],
      ["bot", "Bot connection · With this bot only", "Hands over work", [], true, null],
      ["bot", "Bot connection · With this bot only", "Which stocks first?", ["Which stocks first?"], true, null],
      ["bot", "Bot connection · With this bot only", "Chips first", ["Which stocks first?", "Chips first"], true, null],
      ["bot", "Bot connection · With this bot only", "Chips first", [], true, null],
    ]);
  });

  it("puts the AI's answer on its own line under the question it read, never on top of it", async () => {
    const scene = await draw("connections", 4_500);
    const [question, answer] = [...scene.querySelectorAll<SVGTextElement>("[data-scene-ai-line]")];
    expect([question!.dataset.sceneAiLine, answer!.dataset.sceneAiLine]).toEqual(["question", "answer"]);
    expect(Number(answer!.getAttribute("y"))).toBeGreaterThan(Number(question!.getAttribute("y")));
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
  it("switches the box to Codex, types and sends the operator's words, opens a thread for them, then 개요's report, the clock reaching 08:30 with the automation's row ringing and its thread, and the ask with the tile's turn dot", async () => {
    const beats = [];
    for (const at of [0, 800, 1_800, 3_000, 4_600, 5_400, 6_300, 7_000, 8_800, SCENES["hide-bots"].stillAt]) {
      const scene = await draw("hide-bots", at);
      const stateOf = (number: number) => scene.querySelector<HTMLElement>(`[data-desk-line="${number}"]`)?.dataset.deskLineState ?? null;
      const dot = scene.querySelector<HTMLElement>('[data-sidebar-bot="invest"]')?.dataset.sidebarBotDot ?? null;
      const clock = scene.querySelector<HTMLElement>("[data-scene-clock]")!.dataset.sceneClock;
      beats.push([scene.dataset.sceneBeat, scene.querySelector<HTMLElement>("[data-scene-box]")!.dataset.sceneBox, stateOf(9), stateOf(10), scene.querySelector<HTMLElement>("[data-scene-glance]")!.dataset.sceneGlance, dot, clock, scene.dataset.sceneRing]);
    }
    expect(beats).toEqual([
      ["agent", "empty", null, null, "0", null, "08:20", "off"],
      ["agent", "empty", null, null, "0", null, "08:20", "off"],
      ["typing", "typing", null, null, "0", null, "08:20", "off"],
      ["posted", "empty", null, null, "0", "working", "08:21", "off"],
      ["started", "empty", "thinking", null, "0", "working", "08:25", "off"],
      ["gathered", "empty", "thinking", null, "1", "working", "08:27", "off"],
      ["due", "empty", "thinking", null, "1", "working", "08:30", "on"],
      ["automated", "empty", "thinking", "thinking", "1", "working", "08:30", "on"],
      ["briefed", "empty", "thinking", "done", "1", "working", "08:30", "off"],
      ["asks", "empty", "asking", "done", "1", "turn", "08:30", "off"],
    ]);
  });

  it("lists the automation in 개요 with yesterday's post as its last, and once its post is answered names that post", async () => {
    const lastOf = async (at: number) => (await draw("hide-bots", at)).querySelector('[data-desk-glance-automation="market-briefing"]')?.textContent?.match(/#\d+/)?.[0] ?? null;
    expect(await lastOf(0)).toBe("#7");
    expect(await lastOf(SCENES["hide-bots"].stillAt)).toBe("#10");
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
    const agents = [...answered.querySelectorAll<HTMLElement>("[data-desk-message='bot'] [data-bot-face-agent]")].map((face) => face.dataset.botFaceAgent);
    expect(agents).toEqual(["claude", "codex"]);
  });

  it("answers the operator in the conversation, gathers the work in a thread under the answer, and lists the report in 개요", async () => {
    const progress = await draw("hide-bots", 3_700);
    expect(progress.querySelector("[data-working-line]")?.getAttribute("data-working-line")).toBe("thinking");
    expect(progress.querySelector("[data-desk-line]")).toBeNull();
    const gathered = await draw("hide-bots", 7_700);
    expect(gathered.querySelector('[data-scroll-anchor="4"]')?.textContent).toContain("I'll gather it in a thread.");
    expect(gathered.querySelector('[data-scroll-anchor="4"] [data-desk-line="9"] [data-desk-line-words]')?.textContent).toContain("Reading this week's news");
    expect(gathered.querySelector("[data-desk-glance-file]")?.textContent).toContain("watchlist-notes.md");
  });

  it("brings the automation's words into the conversation under its own name, its thread's answer on the line under them", async () => {
    const scene = await draw("hide-bots", SCENES["hide-bots"].stillAt);
    const post = scene.querySelector('[data-scroll-anchor="5"]')!;
    expect(post.textContent).toContain("Morning market briefing");
    expect(post.querySelector("[data-automation-face]")).not.toBeNull();
    expect(post.querySelector('[data-desk-line="10"] [data-desk-line-words]')?.textContent).toBe("Summed it up.");
    expect(scene.querySelector('[data-desk-line="9"] [data-desk-line-words]')?.textContent).toBe("Done. Take a look?");
  });
});

describe("the local Hide scene", () => {
  it("has each app of this computer run its own command, then Pickle hand the bot work from outside, both gathered in 외부 대화, and opens Orca's thread", async () => {
    const beats = [];
    for (const at of [0, 1_000, 2_000, 3_000, 3_400, 4_600, SCENES["local-hide"].stillAt]) {
      const scene = await draw("local-hide", at);
      const done = [...scene.querySelectorAll<HTMLElement>('[data-scene-app-done="true"]')].map((app) => app.dataset.sceneApp);
      const places = [...scene.querySelectorAll<HTMLElement>("[data-scene-place]")].map((place) => place.dataset.scenePlace);
      beats.push([scene.dataset.sceneBeat, done.join(","), scene.querySelector<HTMLElement>('[data-scene-assistant="pickle"]')!.dataset.sceneAssistantLit, places.join(","), scene.querySelector<HTMLElement>("[data-scene-open]")!.dataset.sceneOpen]);
    }
    expect(beats).toEqual([
      ["still", "", "false", "", "conversation"],
      ["apps-run", "Claude", "false", "", "conversation"],
      ["apps-run", "Claude,Codex,Orca", "false", "program", "conversation"],
      ["outside-runs", "Claude,Codex,Orca,Herdr", "true", "program", "conversation"],
      ["outside-in", "Claude,Codex,Orca,Herdr", "true", "connection,program", "conversation"],
      ["opened", "Claude,Codex,Orca,Herdr", "true", "connection,program", "21"],
      ["done", "Claude,Codex,Orca,Herdr", "true", "connection,program", "21"],
    ]);
  });

  it("gives each app its own real command and result, and stands the outside assistants apart on a bot connection", async () => {
    const scene = await draw("local-hide", SCENES["local-hide"].stillAt);
    const apps = [...scene.querySelectorAll<HTMLElement>("[data-scene-app]")].map((app) => [app.dataset.sceneApp, app.querySelector("img") !== null, app.querySelector("[data-scene-command]")!.textContent, app.querySelector("[data-scene-result]")!.textContent]);
    expect(apps).toEqual([
      ["Claude", true, "hide agent spawn --repo ~/app …", "Agent started"],
      ["Codex", true, "hide agent list", "Agents at work"],
      ["Orca", true, "hide bot send Investing …", "Handed to a bot"],
      ["Herdr", true, "hide automation add …", "Automation added"],
    ]);
    expect([...scene.querySelectorAll<HTMLElement>("[data-scene-assistant]")].map((one) => one.dataset.sceneAssistant)).toEqual(["pickle", "Muse", "Claude Duet"]);
    expect([...scene.querySelectorAll("[data-scene-side-note]")].map((note) => note.textContent)).toEqual(["No connection · all of Hide", "Bot connection · With this bot only"]);
  });

  it("heads Orca's opened thread with the post under Me and Orca's muted name, and lists Pickle's thread under its connection's name", async () => {
    const scene = await draw("local-hide", SCENES["local-hide"].stillAt);
    const thread = scene.querySelector('[data-scene-thread="21"]')!;
    expect(thread.querySelector('[data-post-author="operator"]')?.textContent).toBe("Me · via Orca");
    expect(thread.textContent).toContain("Done. Sorted by stock.");
    const rows = [...scene.querySelectorAll<HTMLElement>("[data-scene-place] [data-desk-thread-row]")].map((row) => [row.dataset.deskThreadRow, row.closest("section")!.getAttribute("aria-label")]);
    expect(rows).toEqual([["22", "Pickle"], ["21", "Orca"]]);
  });
});

describe("the phone scene", () => {
  it("opens on every computer's 에이전트 list, opens an agent and puts its steps on the rail one at a time", async () => {
    // The phone's conversation is the desktop's, which draws the rows its viewport reaches: it is given one.
    layOutConversation();
    const beats = [];
    for (const at of [0, 3_500, 5_200, 6_400, SCENES.phone.stillAt]) {
      const scene = await draw("phone", at);
      const tab = scene.querySelector<HTMLElement>("[data-phone-tabs]")?.dataset.phoneTabs ?? null;
      const groups = [...scene.querySelectorAll<HTMLElement>("[data-phone-group]")].map((group) => group.dataset.phoneGroup);
      beats.push([scene.dataset.sceneBeat, tab, groups, scene.querySelectorAll("[data-desk-message]").length]);
    }
    expect(beats).toEqual([
      ["agents", "agents", ["needs_you", "done", "working"], 0], ["agents", "agents", ["needs_you", "done", "working"], 0],
      ["conversation", null, [], 1], ["conversation", null, [], 2], ["conversation", null, [], 3],
    ]);
  });
});

describe("the bot mission scene", () => {
  it("has Hide take the post as a mission, its chip filling in the thread's head, asks over the box, keeps the answer as a line and ends in the thread", async () => {
    layOutConversation();
    const beats = [];
    for (const at of [0, 1_500, 4_700, 5_500, 6_500, SCENES["bot-mission"].stillAt]) {
      const scene = await draw("bot-mission", at);
      beats.push([
        scene.dataset.sceneBeat,
        scene.querySelector<HTMLElement>("[data-scene-chip]")?.dataset.sceneChip ?? null,
        scene.querySelector('[data-thread-mission-option="1"][data-thread-mission-recommended]') !== null,
        scene.querySelector<HTMLElement>("[data-scene-items]")!.dataset.sceneItems,
        scene.querySelector<HTMLElement>("[data-thread-mission-end]")?.dataset.threadMissionEnd ?? null,
      ]);
    }
    expect(beats).toEqual([
      ["posted", null, false, "", null],
      ["started", "0/4", false, "reply", null],
      ["asks", "1/4", true, "reply", null],
      ["answered", "1/4", false, "reply,mission_answer", null],
      ["resumed", "2/4", false, "reply,mission_answer,reply", null],
      ["done", "4/4", false, "reply,mission_answer,reply", "done"],
    ]);
  });
});

describe("the mission repositories scene", () => {
  it("names each repository's destination, starts a step in each, opens #12 in both told apart by repository, merges both and runs the check that waits on them", async () => {
    // The map measures its cards to draw its edges, and jsdom has no `CSS.escape`.
    vi.stubGlobal("CSS", { escape: (value: string) => value });
    const beats = [];
    for (const at of [0, 1_500, 3_500, SCENES["mission-repos"].stillAt, 7_000, 9_000]) {
      const scene = await draw("mission-repos", at);
      beats.push([
        scene.dataset.sceneBeat,
        scene.querySelector<HTMLElement>("[data-scene-pulls]")!.dataset.scenePulls,
        [...scene.querySelectorAll<HTMLElement>("[data-line-repo]")].map((repo) => repo.dataset.lineRepo).sort().join(","),
        scene.querySelector<HTMLElement>("[data-mission-report]")!.dataset.missionReport,
      ]);
    }
    expect(beats).toEqual([
      ["planned", "", "be-a,fe-a", "running"],
      ["working", "", "be-a,fe-a", "running"],
      ["back-pull", "be-a#12", "be-a,fe-a", "running"],
      ["both-pulls", "be-a#12,fe-a#12", "be-a,fe-a", "running"],
      ["merged", "be-a#12,fe-a#12", "be-a,fe-a", "running"],
      ["checked", "be-a#12,fe-a#12", "be-a,fe-a", "done"],
    ]);
    const head = await draw("mission-repos", 0);
    expect([...head.querySelectorAll<HTMLElement>("[data-mission-destination]")].map((tag) => tag.textContent)).toEqual(["be-a→main", "fe-a→main"]);
  });
});
