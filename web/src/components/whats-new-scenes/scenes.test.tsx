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

  it("stands Pickle, Muse and Claude Duet outside Hide, each with its app icon, and puts Pickle's answer on its own line under the question it read", async () => {
    const scene = await draw("connections", 4_500);
    const assistants = [...scene.querySelectorAll<SVGGElement>("[data-scene-assistant]")];
    expect(assistants.map((one) => [one.dataset.sceneAssistant, one.textContent, one.querySelector("img") !== null])).toEqual([
      ["muse", "Muse", true],
      ["claude-duet", "Claude Duet", true],
      ["pickle", "PickleWhich stocks first?Chips first", true],
    ]);
    const [question, answer] = [...scene.querySelectorAll<SVGTextElement>('[data-scene-assistant="pickle"] [data-scene-ai-line]')];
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

describe("the bot automation scene", () => {
  it("makes the fare's watch and the call from two asks, each card under Hide's answer, runs the night to nine, then rings the call at the foot and tells the fare found under its thread's line", async () => {
    const beats = [];
    for (const at of [0, 1_000, 2_400, 4_000, 5_600, 7_300, 8_500, SCENES["bot-automation"].stillAt]) {
      const scene = await draw("bot-automation", at);
      const cards = [...scene.querySelectorAll<HTMLElement>("[data-auto-reply-cards] [data-auto-card]")].map((card) => card.dataset.autoCard).join(",");
      const ask = scene.querySelector<HTMLElement>("[data-auto-bottom-ask]");
      const choices = scene.querySelectorAll("[data-auto-bottom-ask-choice]").length;
      const lines = [...scene.querySelectorAll<HTMLElement>("[data-desk-line]")].map((line) => line.dataset.deskLine).join(",");
      beats.push([scene.dataset.sceneBeat, cards, ask?.dataset.autoBottomAskOf ?? null, choices, lines, scene.querySelector<HTMLElement>("[data-scene-clock]")!.dataset.sceneClock]);
    }
    expect(beats).toEqual([
      ["evening", "", null, 0, "", "23:10"],
      ["wait-asked", "", null, 0, "", "23:10"],
      ["wait-made", "jeju-under-100k", null, 0, "", "23:10"],
      ["call-asked", "jeju-under-100k", null, 0, "", "23:10"],
      ["call-made", "jeju-under-100k,tax-papers", null, 0, "", "23:10"],
      ["night", "jeju-under-100k,tax-papers", null, 0, "", "04:05"],
      ["ringing", "jeju-under-100k,tax-papers", "tax-papers", 2, "15", "09:00"],
      ["found", "jeju-under-100k,tax-papers", "tax-papers", 2, "14,15,14", "09:00"],
    ]);
  });
});

describe("the Hide Bot scene", () => {
  it("switches the box to Codex, types and sends the operator's words, opens a thread for them, the clock reaching 08:30 with the automation's card ringing and its thread, and the ask with the tile's turn dot", async () => {
    const beats = [];
    for (const at of [0, 800, 1_800, 3_000, 4_600, 5_400, 6_300, 7_000, 8_800, SCENES["hide-bots"].stillAt]) {
      const scene = await draw("hide-bots", at);
      const stateOf = (number: number) => scene.querySelector<HTMLElement>(`[data-desk-line="${number}"]`)?.dataset.deskLineState ?? null;
      const dot = scene.querySelector<HTMLElement>('[data-sidebar-bot="invest"]')?.dataset.sidebarBotDot ?? null;
      const clock = scene.querySelector<HTMLElement>("[data-scene-clock]")!.dataset.sceneClock;
      beats.push([scene.dataset.sceneBeat, scene.querySelector<HTMLElement>("[data-scene-box]")!.dataset.sceneBox, stateOf(9), stateOf(10), dot, clock, scene.dataset.sceneRing]);
    }
    expect(beats).toEqual([
      ["agent", "empty", null, null, null, "08:20", "off"],
      ["agent", "empty", null, null, null, "08:20", "off"],
      ["typing", "typing", null, null, null, "08:20", "off"],
      ["posted", "empty", null, null, "working", "08:21", "off"],
      ["started", "empty", "thinking", null, "working", "08:25", "off"],
      ["gathered", "empty", "thinking", null, "working", "08:27", "off"],
      ["due", "empty", "thinking", null, "working", "08:30", "on"],
      ["automated", "empty", "thinking", "thinking", "working", "08:30", "on"],
      ["briefed", "empty", "thinking", "done", "working", "08:30", "off"],
      ["asks", "empty", "asking", "done", "turn", "08:30", "off"],
    ]);
  });

  // Since round-3 개요's 다음 자동화 is the automation's card folded, which names no run's thread: the card stands from the
  // first frame to the last.
  it("lists the automation in 개요 as its folded card from the first frame to the last", async () => {
    const cardOf = async (at: number) => (await draw("hide-bots", at)).querySelector('[data-desk-glance-automation="market-briefing"] [data-auto-card-look="fold"]');
    expect(await cardOf(0)).not.toBeNull();
    expect(await cardOf(SCENES["hide-bots"].stillAt)).not.toBeNull();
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

  it("answers the operator in the conversation and gathers the work in a thread under the answer", async () => {
    const progress = await draw("hide-bots", 3_700);
    expect(progress.querySelector("[data-working-line]")?.getAttribute("data-working-line")).toBe("thinking");
    expect(progress.querySelector("[data-desk-line]")).toBeNull();
    const gathered = await draw("hide-bots", 7_700);
    expect(gathered.querySelector('[data-scroll-anchor="4"]')?.textContent).toContain("I'll gather it in a thread.");
    expect(gathered.querySelector('[data-scroll-anchor="4"] [data-desk-line="9"] [data-desk-line-words]')?.textContent).toContain("Reading this week's news");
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
  it("lights the whole square and the part each tool on this computer reaches, then has Pickle reach the 봇 part alone from outside", async () => {
    const beats = [];
    for (const at of [0, 700, 1_300, 1_900, 2_500, 3_300, SCENES["local-hide"].stillAt]) {
      const scene = await draw("local-hide", at);
      const landed = [...scene.querySelectorAll<HTMLElement>('[data-scene-tool-landed="true"]')].map((tool) => tool.dataset.sceneTool);
      const lit = [...scene.querySelectorAll<HTMLElement>('[data-scene-part-lit="true"]')].map((part) => part.dataset.scenePart);
      beats.push([scene.dataset.sceneBeat, landed.join(","), scene.querySelector<HTMLElement>("[data-scene-square]")!.dataset.sceneSquare, lit.join(","), scene.querySelector<HTMLElement>('[data-scene-assistant="pickle"]')!.dataset.sceneAssistantLit]);
    }
    expect(beats).toEqual([
      ["still", "", "still", "", "false"],
      ["inside", "Claude", "lit", "agents", "false"],
      ["inside", "Claude,Codex", "lit", "agents", "false"],
      ["inside", "Claude,Codex,Orca", "lit", "bots", "false"],
      ["inside", "Claude,Codex,Orca,Herdr", "lit", "automations", "false"],
      ["outside-sends", "Claude,Codex,Orca,Herdr", "still", "", "true"],
      ["outside-in", "Claude,Codex,Orca,Herdr", "still", "", "true"],
    ]);
    expect((await draw("local-hide", 3_700)).querySelector<HTMLElement>('[data-scene-part-lit="true"]')?.dataset.scenePart).toBe("bots");
  });

  it("holds the four tools and Hide's four parts inside this computer, and the assistants outside it on a bot connection", async () => {
    const scene = await draw("local-hide", SCENES["local-hide"].stillAt);
    const inside = scene.querySelector('[data-scene-side="local"]')!;
    expect([...inside.querySelectorAll<HTMLElement>("[data-scene-tool]")].map((tool) => [tool.dataset.sceneTool, tool.querySelector("img") !== null, tool.querySelector("[data-scene-result]")!.textContent])).toEqual([
      ["Claude", true, "Agent started"], ["Codex", true, "Agents at work"], ["Orca", true, "Handed to a bot"], ["Herdr", true, "Automation added"],
    ]);
    expect([...inside.querySelectorAll<HTMLElement>("[data-scene-part]")].map((part) => part.dataset.scenePart)).toEqual(["agents", "missions", "automations", "bots"]);
    expect([...inside.querySelectorAll<HTMLElement>("[data-scene-row]")].map((row) => row.dataset.sceneRow)).toEqual(["Fix the sign-in error", "Fix the API tests", "Show payment failures", "Morning market briefing", "Weekly report"]);
    expect([...inside.querySelectorAll<HTMLElement>("[data-scene-bot]")].map((bot) => [bot.dataset.sceneBot, bot.dataset.sceneBotLit])).toEqual([["Hide", "false"], ["Investing", "true"], ["Marketing", "false"]]);
    expect(inside.querySelector("[data-scene-assistant]")).toBeNull();
    const outside = scene.querySelector('[data-scene-side="outside"]')!;
    expect([...outside.querySelectorAll<HTMLElement>("[data-scene-assistant]")].map((one) => one.dataset.sceneAssistant)).toEqual(["pickle", "Muse", "Claude Duet"]);
    expect([...scene.querySelectorAll("[data-scene-side-note]")].map((note) => note.textContent)).toEqual(["No connection · all of Hide", "Bot connection · With this bot only"]);
  });
});

describe("the Hide & Peek scene", () => {
  it("presses the chord over another app, rings the window under the pointer, drags a region into the small window's box, sends the question and reads the answer there", async () => {
    const beats = [];
    for (const at of [0, 1_000, 2_500, 3_200, 4_800, 5_500, SCENES["hide-peek"].stillAt]) {
      const scene = await draw("hide-peek", at);
      beats.push([
        scene.dataset.sceneBeat,
        scene.querySelector("[data-scene-chord]") !== null,
        scene.querySelector<HTMLElement>("[data-scene-app]")!.dataset.sceneRinged,
        scene.querySelector<HTMLElement>("[data-scene-label]")?.dataset.sceneLabel ?? null,
        scene.querySelector("[data-scene-drag]") !== null,
        scene.querySelector("[data-ask-target-name]")?.textContent ?? null,
        scene.querySelector("textarea")?.value ?? null,
        scene.querySelector<HTMLElement>("[data-scene-talk]")?.dataset.sceneTalk ?? null,
      ]);
    }
    expect(beats).toEqual([
      ["still", false, "false", null, false, null, null, null],
      ["pressed", true, "true", "Messenger", false, null, "", null],
      ["dragging", false, "false", "face", true, null, "", null],
      ["picked", false, "false", "Messenger", false, "Messenger · picked area", "", null],
      ["typing", false, "false", "Messenger", false, "Messenger · picked area", "When and where are we meeting?", null],
      ["sent", false, "false", null, false, null, "", "thinking"],
      ["answered", false, "false", null, false, null, "", "answered"],
    ]);
  });

  it("stills on the answer in the small window over the desk Hide, the overlay gone", async () => {
    const scene = await draw("hide-peek", SCENES["hide-peek"].stillAt);
    const ask = scene.querySelector('[data-scene-ask="talk"]')!;
    expect(ask.textContent).toContain("When and where are we meeting?");
    expect(ask.textContent).toContain("Next Tuesday at 7 PM, at the pasta place by the station.");
    expect(ask.querySelector("[data-ask-talk-title]")?.textContent).toBe("Dinner plans");
    expect(scene.querySelector<HTMLElement>("[data-scene-desk-hide]")?.dataset.sceneDeskHide).toBe("rest");
    expect(scene.querySelector("[data-scene-region], [data-scene-label]")).toBeNull();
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

describe("the voice scene", () => {
  it("fills the message box with the words as they are spoken, sends them on the operator's press, and shows the answer", async () => {
    const beats = [];
    for (const at of [0, 900, 1_600, 2_400, 3_000, 4_500, 5_200, 6_500, 8_000, SCENES.voice.stillAt]) {
      const scene = await draw("voice", at);
      const box = scene.querySelector<HTMLElement>("[data-scene-box]")!;
      beats.push([
        scene.dataset.sceneBeat,
        box.dataset.sceneBox,
        box.querySelector<HTMLElement>("[data-voice-bar]")?.dataset.voiceBar ?? null,
        box.querySelector<HTMLElement>("[data-voice-words]")?.dataset.voiceWords ?? null,
        box.querySelector("[data-voice-live]") !== null,
        box.querySelector("[data-scene-filled]") !== null,
        scene.querySelector('[data-scroll-anchor="3"]') !== null,
        scene.querySelector('[data-scroll-anchor="4"]') !== null,
      ]);
    }
    expect(beats).toEqual([
      ["idle", "rest", null, null, false, false, false, false],
      ["listening", "dictating", "listening", "0", false, false, false, false],
      ["listening", "dictating", "listening", "0", true, false, false, false],
      ["listening", "dictating", "listening", "1", false, false, false, false],
      ["listening", "dictating", "listening", "1", true, false, false, false],
      ["finishing", "dictating", "finishing", "1", true, false, false, false],
      ["filled", "filled", null, null, false, true, false, false],
      ["answering", "rest", null, null, false, false, true, false],
      ["answered", "rest", null, null, false, false, true, true],
      ["listening", "dictating", "listening", "1", true, false, false, false],
    ]);
    // Before the press the box offers 🎤 where the pointer presses it, and no talk mode stands in the scene.
    const rest = await draw("voice", 0);
    expect(rest.querySelector("[data-voice-button]")).not.toBeNull();
    expect(rest.querySelector("[data-talk-button]")).toBeNull();
    // The words spoken stand in the box, never in the conversation, until the operator sends them.
    const listening = await draw("voice", SCENES.voice.stillAt);
    expect(listening.querySelector("[data-talk-speaking]")).toBeNull();
  });
});
