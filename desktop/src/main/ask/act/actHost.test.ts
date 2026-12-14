import { describe, expect, it } from "vitest";
import { AgentDesktopError, type AdNode, type AdRect, type AdSnapshot, type AdWindow } from "../agentDesktop";
import { ActHost, actHostCall, type ActReader } from "./actHost";
import { isActResult, type ActResult } from "./contract";
import { nextScrollbarValue, resolveTargetWindow } from "./ladders";
import { msaaCommand, wheelCommand, type WinBackgroundFallback } from "./winMsaa";

const WINDOW_SLACK: AdWindow = {
  id: "w-100",
  title: "Self DM",
  app_name: "Slack",
  pid: 500,
  bounds: { x: 0, y: 0, width: 800, height: 600 },
  is_focused: false,
  visible: true,
};

const WINDOW_CALENDAR: AdWindow = {
  id: "w-200",
  title: "Calendar",
  app_name: "Calendar",
  pid: 600,
  bounds: { x: 100, y: 50, width: 900, height: 700 },
  is_focused: false,
  visible: true,
};

type FakeWorld = {
  windows: AdWindow[];
  fieldValue: string;
  buttonPressed: boolean;
  messages: string[];
  scrollTop: number;
  scrollbarValue: string;
  itemVisible: boolean;
  setValueMode: "ok" | "silent_noop" | "unsupported" | "policy_denied" | "perm_denied";
  clickMode: "ok" | "silent_noop" | "unsupported" | "unverified_but_applied";
  scrollToMode: "ok" | "unsupported";
  scrollContainerMode: "ok" | "unsupported";
  scrollbarMode: "ok" | "unsupported";
  typeMode: "ok" | "unsupported";
  pressMode: "ok" | "unsupported";
  msaaMode: "ok" | "no_match" | "silent_noop";
  wheelMode: "ok" | "silent_noop";
  snapshotSeq: number;
  releasedFolders: string[];
  pressCalls: { key: string; windowId?: string }[];
  clickCalls: string[];
  typeRefs: string[];
  /** A browser tab strip whose label and place change on every read, as Aside's memory figures do. */
  noisyStrip: boolean;
  /** How long each read takes on the act's clock, and what each child was given. */
  readCost: number;
  childBudgets: { at: number; ms: number }[];
};

function makeWorld(overrides: Partial<FakeWorld> = {}): FakeWorld {
  return {
    windows: [WINDOW_SLACK, WINDOW_CALENDAR],
    fieldValue: "",
    buttonPressed: false,
    messages: ["hello"],
    scrollTop: 0,
    scrollbarValue: "0.000",
    itemVisible: false,
    setValueMode: "ok",
    clickMode: "ok",
    scrollToMode: "ok",
    scrollContainerMode: "ok",
    scrollbarMode: "ok",
    typeMode: "ok",
    pressMode: "ok",
    msaaMode: "ok",
    wheelMode: "ok",
    snapshotSeq: 0,
    releasedFolders: [],
    pressCalls: [],
    clickCalls: [],
    typeRefs: [],
    noisyStrip: false,
    readCost: 0,
    childBudgets: [],
    ...overrides,
  };
}

function buildSnapshot(world: FakeWorld, windowId: string): AdSnapshot {
  world.snapshotSeq += 1;
  const s = `s${world.snapshotSeq}`;
  const app = windowId === WINDOW_CALENDAR.id ? "Calendar" : "Slack";
  const children: AdNode[] = [
    {
      ref_id: `@${s}:e1`,
      role: "list",
      name: "Messages",
      bounds: { x: 20, y: 40, width: 700, height: 420 },
      available_actions: ["Scroll"],
      children: [
        ...world.messages.map((text, index) => ({
          ref_id: `@${s}:m${index}`,
          role: "statictext",
          value: text,
          bounds: { x: 40, y: 60 + index * 40 - world.scrollTop, width: 500, height: 30 },
        })),
        {
          ref_id: `@${s}:e9`,
          role: "listitem",
          name: "Old Message",
          states: world.itemVisible ? [] : ["offscreen"],
          bounds: { x: 40, y: world.itemVisible ? 120 : 900, width: 500, height: 30 },
        },
      ],
    },
    {
      ref_id: `@${s}:sb1`,
      role: "scrollbar",
      name: "Vertical",
      value: world.scrollbarValue,
      bounds: { x: 740, y: 40, width: 16, height: 420 },
      available_actions: ["SetValue"],
    },
    {
      ref_id: `@${s}:e2`,
      role: "textfield",
      name: "Message",
      value: world.fieldValue,
      states: ["focused"],
      available_actions: ["SetValue", "TypeText"],
      bounds: { x: 20, y: 500, width: 600, height: 40 },
    },
    {
      ref_id: `@${s}:e3`,
      role: "button",
      name: "Emoji",
      states: world.buttonPressed ? ["expanded"] : [],
      available_actions: world.clickMode === "unsupported" ? [] : ["Click"],
      bounds: { x: 640, y: 500, width: 40, height: 40 },
    },
    {
      ref_id: `@${s}:e4`,
      role: "button",
      name: "Send",
      available_actions: ["Click"],
      bounds: { x: 700, y: 500, width: 60, height: 40 },
    },
  ];
  if (world.noisyStrip) {
    // As a browser draws it: the page in a web area, the browser's own tab strip beside it.
    const page: AdNode = { ref_id: `@${s}:page`, role: "webarea", name: "Page", bounds: { x: 0, y: 30, width: 770, height: 570 }, children: children.splice(0) };
    children.push(page);
    children.push({
      ref_id: `@${s}:tabs`,
      role: "group",
      name: "Tabs",
      bounds: { x: 780, y: 40, width: 20, height: 400 },
      children: [{ role: "statictext", value: `Tab - Memory usage - ${100 + world.snapshotSeq} MB`, bounds: { x: 780, y: 40 + world.snapshotSeq, width: 20, height: 20 } }],
    });
  }
  return {
    app,
    snapshot_id: s,
    complete: true,
    tree: { ref_id: `@${s}:root`, role: "window", name: app, bounds: { x: 0, y: 0, width: 800, height: 600 }, children },
  };
}

function makeHarness(
  overrides: Partial<FakeWorld> = {},
  platform: NodeJS.Platform = "darwin",
  clock: { now: number } = { now: 1_000 },
): { host: ActHost; world: FakeWorld; events: { name: string; fields: Record<string, unknown> }[] } {
  const world = makeWorld(overrides);
  const events: { name: string; fields: Record<string, unknown> }[] = [];
  const reader: ActReader = {
    actFolder: (seq) => `/tmp/act-${seq}`,
    releaseActFolder: (folder) => {
      world.releasedFolders.push(folder);
    },
    actListWindows: async () => world.windows,
    actSnapshot: async (windowId, _home, ms) => {
      world.childBudgets.push({ at: clock.now, ms: ms ?? Number.POSITIVE_INFINITY });
      clock.now += world.readCost;
      return buildSnapshot(world, windowId);
    },
    actSetValue: async (ref, value) => {
      if (ref.endsWith(":sb1")) {
        if (world.scrollbarMode === "unsupported") throw new AgentDesktopError("read", "ACTION_NOT_SUPPORTED");
        world.scrollbarValue = value;
        world.scrollTop += 120;
        return {};
      }
      if (world.setValueMode === "perm_denied") throw new AgentDesktopError("permission", "PERM_DENIED");
      if (world.setValueMode === "unsupported") throw new AgentDesktopError("read", "ACTION_NOT_SUPPORTED");
      if (world.setValueMode === "policy_denied") throw new AgentDesktopError("read", "POLICY_DENIED");
      if (world.setValueMode === "ok") world.fieldValue = value;
      // silent_noop reports ok without changing world.fieldValue
      return {};
    },
    actClear: async () => {
      if (world.setValueMode === "ok") world.fieldValue = "";
      return {};
    },
    actClick: async (ref) => {
      world.clickCalls.push(ref);
      if (world.clickMode === "unsupported") throw new AgentDesktopError("read", "ACTION_NOT_SUPPORTED");
      if (world.clickMode === "unverified_but_applied") {
        world.buttonPressed = true;
        throw new AgentDesktopError("read", "UNVERIFIED");
      }
      if (world.clickMode === "ok") {
        if (ref.endsWith(":e4")) {
          if (world.fieldValue) {
            world.messages.push(world.fieldValue);
            world.fieldValue = "";
          }
        } else {
          world.buttonPressed = true;
        }
      }
      return {};
    },
    actScrollTo: async () => {
      if (world.scrollToMode === "unsupported") throw new AgentDesktopError("read", "ACTION_NOT_SUPPORTED");
      world.itemVisible = true;
      return {};
    },
    actScroll: async () => {
      if (world.scrollContainerMode === "unsupported") throw new AgentDesktopError("read", "ACTION_NOT_SUPPORTED");
      world.scrollTop += 100;
      return {};
    },
    actType: async (ref, text) => {
      world.typeRefs.push(ref);
      if (world.typeMode === "unsupported") throw new AgentDesktopError("read", "ACTION_NOT_SUPPORTED");
      world.fieldValue += text;
      return {};
    },
    actPress: async (key, _home, options) => {
      world.pressCalls.push({ key, windowId: options?.windowId });
      if (world.pressMode === "unsupported") throw new AgentDesktopError("read", "ACTION_NOT_SUPPORTED");
      if (key.toLowerCase() === "return" && world.fieldValue) {
        world.messages.push(world.fieldValue);
        world.fieldValue = "";
      } else if (key.toLowerCase() === "escape") {
        world.buttonPressed = false;
      }
      return {};
    },
  };
  const winFallback: WinBackgroundFallback | null =
    platform === "win32"
      ? {
          setMsaaValue: async (_windowId, _bounds, value) => {
            if (world.msaaMode === "no_match") return "no_match";
            if (world.msaaMode === "ok") world.fieldValue = value;
            return "ok";
          },
          postWheel: async () => {
            if (world.wheelMode === "ok") world.scrollTop += 90;
            return true;
          },
          stop: async () => undefined,
        }
      : null;

  const host = new ActHost({
    platform,
    ownPid: 1,
    reader,
    stack: null,
    winFallback,
    displays: () => [{ x: 0, y: 0, width: 1440, height: 900 }],
    log: { event: (name, fields) => events.push({ name, fields }) },
    sleep: async () => undefined,
    now: () => clock.now,
  });
  // Every conversation here was asked over Slack's window unless a test says otherwise (`picked: null`: none).
  const asked = {
    handle: (raw: Record<string, unknown>) => host.handle({ picked: { app: "Slack", pid: 500, windowId: "w-100", title: "Self DM" }, ...raw }),
    stop: () => host.stop(),
  } as unknown as ActHost;
  return { host: asked, world, events };
}

describe("ActHost", () => {
  it("reads the picked window, writes via set-value, verifies via re-read, and invalidates stale refs", async () => {
    const { host, world } = makeHarness();
    const read1 = await host.handle({ conversationId: "thread:1", threadId: 1, action: { kind: "read" } });
    expect(isActResult(read1)).toBe(true);
    expect(read1.status).toBe("ok");
    if (read1.status !== "ok") throw new Error("expected ok");
    expect(read1.changed).toBe(false);
    expect(read1.read.app.name).toBe("Slack");
    const fieldRef = read1.read.elements.find((e) => e.role === "field")!.ref;

    const filled = await host.handle({
      conversationId: "thread:1",
      threadId: 1,
      action: { kind: "fill", ref: fieldRef, text: "안녕" },
    });
    expect(filled.status).toBe("ok");
    if (filled.status !== "ok") throw new Error("expected ok");
    expect(filled.changed).toBe(true);
    expect(filled.via).toBe("set_value");
    expect(world.fieldValue).toBe("안녕");
    // Write stops at the box: no message sent.
    expect(world.messages).toEqual(["hello"]);

    // Old ref from read1 is now stale after fill's re-read.
    const stale = await host.handle({
      conversationId: "thread:1",
      action: { kind: "fill", ref: fieldRef, text: "다시" },
    });
    expect(stale.status).toBe("refused");
    if (stale.status !== "refused") throw new Error("expected refused");
    expect(stale.code).toBe("stale_ref");
  });

  it("treats a silent-noop set-value as failed and falls through to MSAA on Windows, or needs_physical on macOS", async () => {
    // macOS: set-value reports success but value is unchanged -> needs_physical.
    const mac = makeHarness({ setValueMode: "silent_noop" }, "darwin");
    const macRead = await mac.host.handle({ conversationId: "thread:2", action: { kind: "read" } });
    if (macRead.status !== "ok") throw new Error("expected ok");
    const macRef = macRead.read.elements.find((e) => e.role === "field")!.ref;
    const macFill = await mac.host.handle({ conversationId: "thread:2", action: { kind: "fill", ref: macRef, text: "hello" } });
    expect(isActResult(macFill)).toBe(true);
    expect(macFill.status).toBe("needs_physical");
    if (macFill.status !== "needs_physical") throw new Error("expected needs_physical");
    expect(macFill.reason).toBe("unchanged_after_background");
    expect(macFill.physical).toMatchObject({ kind: "fill", app: "Slack", windowId: "w-100", text: "hello", point: { x: 320, y: 520, unit: "point" } });

    // Windows: UIA set-value silent noop -> MSAA accValue succeeds and is verified by re-read.
    const win = makeHarness({ setValueMode: "silent_noop", msaaMode: "ok" }, "win32");
    const winRead = await win.host.handle({ conversationId: "thread:3", action: { kind: "read" } });
    if (winRead.status !== "ok") throw new Error("expected ok");
    const winRef = winRead.read.elements.find((e) => e.role === "field")!.ref;
    const winFill = await win.host.handle({ conversationId: "thread:3", action: { kind: "fill", ref: winRef, text: "카톡 테스트" } });
    expect(winFill.status).toBe("ok");
    if (winFill.status !== "ok") throw new Error("expected ok");
    expect(winFill.changed).toBe(true);
    expect(winFill.via).toBe("msaa_value");
    expect(winFill.attempts.map((a) => [a.step, a.outcome])).toEqual([
      ["set_value", "unchanged"],
      ["msaa_value", "verified"],
    ]);
  });

  it("handles click: confirms UNVERIFIED when re-read changed, and returns needs_physical when AXPress is missing", async () => {
    const applied = makeHarness({ clickMode: "unverified_but_applied" });
    const r1 = await applied.host.handle({ conversationId: "thread:4", action: { kind: "read" } });
    if (r1.status !== "ok") throw new Error("expected ok");
    const btn1 = r1.read.elements.find((e) => e.name === "Emoji")!.ref;
    const c1 = await applied.host.handle({ conversationId: "thread:4", action: { kind: "click", ref: btn1 } });
    expect(c1.status).toBe("ok");
    if (c1.status !== "ok") throw new Error("expected ok");
    expect(c1.changed).toBe(true);
    expect(c1.via).toBe("ax_press");

    const unsupported = makeHarness({ clickMode: "unsupported" });
    const r2 = await unsupported.host.handle({ conversationId: "thread:4", action: { kind: "read" } });
    if (r2.status !== "ok") throw new Error("expected ok");
    const btn2 = r2.read.elements.find((e) => e.name === "Emoji")!.ref;
    const c2 = await unsupported.host.handle({ conversationId: "thread:4", action: { kind: "click", ref: btn2 } });
    expect(c2.status).toBe("needs_physical");
    if (c2.status !== "needs_physical") throw new Error("expected needs_physical");
    expect(c2.reason).toBe("no_background_action");
    expect(c2.physical).toMatchObject({ kind: "click", label: "Emoji", point: { x: 660, y: 520, unit: "point" } });
  });

  it("runs the scroll ladder: scroll-to -> scroll container -> scrollbar value -> Windows wheel -> needs_physical", async () => {
    // 1. scroll-to fails, container scroll fails -> scrollbar value succeeds (Mac KakaoTalk path).
    const bar = makeHarness({ scrollToMode: "unsupported", scrollContainerMode: "unsupported", scrollbarMode: "ok" }, "darwin");
    const r1 = await bar.host.handle({ conversationId: "thread:5", action: { kind: "read" } });
    if (r1.status !== "ok") throw new Error("expected ok");
    const s1 = await bar.host.handle({ conversationId: "thread:5", action: { kind: "scroll", ref: "@s1:e9" } });
    expect(s1.status).toBe("ok");
    if (s1.status !== "ok") throw new Error("expected ok");
    expect(s1.via).toBe("scrollbar_value");
    expect(s1.attempts.map((a) => a.step)).toEqual(["scroll_to", "scroll_container", "scrollbar_value"]);

    // 2. Windows: scrollbar also fails -> WM_MOUSEWHEEL background fallback succeeds.
    const winWheel = makeHarness({ scrollContainerMode: "unsupported", scrollbarMode: "unsupported", wheelMode: "ok" }, "win32");
    const s2 = await winWheel.host.handle({ conversationId: "thread:5", action: { kind: "scroll", direction: "down", amount: 3 } });
    expect(s2.status).toBe("ok");
    if (s2.status !== "ok") throw new Error("expected ok");
    expect(s2.via).toBe("win_wheel");

    // 3. Everything fails -> needs_physical with scroll point and direction.
    const failAll = makeHarness({ scrollContainerMode: "unsupported", scrollbarMode: "unsupported" }, "darwin");
    const s3 = await failAll.host.handle({ conversationId: "thread:5", action: { kind: "scroll", direction: "down", amount: 4 } });
    expect(s3.status).toBe("needs_physical");
    if (s3.status !== "needs_physical") throw new Error("expected needs_physical");
    expect(s3.physical).toMatchObject({ kind: "scroll", direction: "down", amount: 4 });
  });

  it("does not count a label changing outside the page as a press, and asks for a physical click", async () => {
    const { host, world } = makeHarness({ noisyStrip: true, clickMode: "silent_noop" });
    const read = await host.handle({ conversationId: "thread:13", action: { kind: "read" } });
    if (read.status !== "ok") throw new Error("expected a read");
    const emoji = read.read.elements.find((element) => element.name === "Emoji")!;
    const result = await host.handle({ conversationId: "thread:13", action: { kind: "click", ref: emoji.ref } });
    expect(result).toMatchObject({ status: "needs_physical", reason: "unchanged_after_background", physical: { kind: "click" } });
    expect(world.buttonPressed).toBe(false);
  });

  it("does not count a label changing elsewhere in the window as a scroll", async () => {
    const { host, world } = makeHarness({ noisyStrip: true, scrollContainerMode: "unsupported", scrollbarMode: "unsupported" });
    const result = await host.handle({ conversationId: "thread:12", action: { kind: "scroll", direction: "down" } });
    expect(result).toMatchObject({ status: "needs_physical", reason: "no_background_action" });
    expect(world.scrollTop).toBe(0);
  });

  it("refuses Return/Enter on press (use_submit), allows submit once and logs conversationId without message text", async () => {
    const { host, world, events } = makeHarness({ fieldValue: "비밀 메시지" });
    const blocked = await host.handle({ conversationId: "thread:9", threadId: 9, action: { kind: "press", key: "Return" } });
    expect(blocked.status).toBe("refused");
    if (blocked.status !== "refused") throw new Error("expected refused");
    expect(blocked.code).toBe("use_submit");
    expect(world.pressCalls).toEqual([]);

    const sent = await host.handle({ conversationId: "thread:9", threadId: 9, action: { kind: "submit" } });
    expect(sent.status).toBe("ok");
    if (sent.status !== "ok") throw new Error("expected ok");
    expect(sent.changed).toBe(true);
    expect(sent.via).toBe("submit_press");
    expect(world.messages).toEqual(["hello", "비밀 메시지"]);
    expect(world.fieldValue).toBe("");
    const submitLog = events.find((e) => e.name === "ask.act_submit");
    expect(submitLog?.fields).toMatchObject({ conversation_id: "thread:9", thread_id: 9, action: "submit", status: "ok", changed: true });
    expect(JSON.stringify(events)).not.toContain("비밀 메시지");
  });

  it("reads the window again before a ref-less action, so it never acts on the agent's older read", async () => {
    const { host, world } = makeHarness();
    const first = await host.handle({ conversationId: "thread:11", action: { kind: "read" } });
    expect(first.status).toBe("ok");
    world.fieldValue = "typed by the operator meanwhile";
    const typed = await host.handle({ conversationId: "thread:11", action: { kind: "type", text: "!" } });
    expect(typed).toMatchObject({ status: "ok", changed: true, via: "type_text" });
    // The composer the action used comes from a read taken after the first one.
    expect(world.typeRefs).toEqual(["@s2:e2"]);
    expect(world.fieldValue).toBe("typed by the operator meanwhile!");
  });

  it("answers the host call on a system without an act host with unsupported_os", async () => {
    const call = actHostCall(() => null);
    expect(await call.run({ conversationId: "local", action: { kind: "read" } })).toMatchObject({ status: "refused", code: "unsupported_os" });
    expect(call.timeoutMs).toBeGreaterThan(14_000);
  });

  it("acts by default on the window its own conversation was last asked over, whatever another conversation picked", async () => {
    const { host } = makeHarness();
    const calendar = { app: "Calendar", pid: 600, windowId: "w-200", title: "Calendar" };
    expect(await host.handle({ conversationId: "thread:2", threadId: 2, picked: calendar, action: { kind: "read" } })).toMatchObject({ status: "ok", read: { window: { id: "w-200" } } });
    expect(await host.handle({ conversationId: "thread:1", threadId: 1, action: { kind: "read" } })).toMatchObject({ status: "ok", read: { window: { id: "w-100" } } });
    // A pane, or a conversation never asked over a window, has no default and names one with `--app` or `--window`.
    expect(await host.handle({ conversationId: "pane:p1", picked: null, action: { kind: "read" } })).toMatchObject({ status: "refused", code: "no_target" });
    expect(await host.handle({ conversationId: "pane:p1", picked: null, target: { app: "캘린더" }, action: { kind: "read" } })).toMatchObject({ status: "ok", read: { window: { id: "w-200" } } });
  });

  it("gives no child more than the act has left, and ends a slow act timed_out inside its deadline", async () => {
    const clock = { now: 0 };
    const { host, world } = makeHarness({ readCost: 6_000, scrollToMode: "unsupported", scrollContainerMode: "unsupported", scrollbarMode: "unsupported" }, "darwin", clock);
    const read = await host.handle({ conversationId: "thread:6", action: { kind: "read" } });
    if (read.status !== "ok") throw new Error("expected a read");
    // The off-screen row of the latest read, by its ref there.
    const item = `@s${world.snapshotSeq}:e9`;
    const started = clock.now;
    world.childBudgets.length = 0;
    const result = await host.handle({ conversationId: "thread:6", action: { kind: "scroll", ref: item } });
    expect(result, JSON.stringify(result).slice(0, 300)).toMatchObject({ status: "refused", code: "timed_out" });
    for (const child of world.childBudgets) expect(child.at + child.ms + 2_000).toBeLessThanOrEqual(started + 14_000);
    expect(clock.now - started).toBeLessThanOrEqual(14_000);
  });

  it("refuses a line break in typed text, which the app would read as Return, before it reaches the app", async () => {
    const { host, world } = makeHarness();
    for (const text of ["one\ntwo", "one\rtwo", "one\u2028two"]) {
      const result = await host.handle({ conversationId: "thread:4", action: { kind: "type", text } });
      expect(result).toMatchObject({ status: "refused", code: "use_fill" });
    }
    expect(world.typeRefs).toEqual([]);
  });

  it("refuses Return or Enter on press whatever the modifiers before it", async () => {
    const { host, world } = makeHarness();
    for (const key of ["cmd+shift+return", "alt+Return", "option+enter", "ctrl+shift+enter", "KP_Enter", "Shift + NumpadEnter"]) {
      expect(await host.handle({ conversationId: "thread:5", action: { kind: "press", key } })).toMatchObject({ status: "refused", code: "use_submit" });
    }
    expect(world.pressCalls).toEqual([]);
    expect(await host.handle({ conversationId: "thread:5", action: { kind: "press", key: "escape" } })).not.toMatchObject({ status: "refused" });
  });

  it("resolves a named app including Korean/English aliases and refuses unsupported OS", async () => {
    const { host } = makeHarness();
    const cal = await host.handle({ conversationId: "thread:10", target: { app: "캘린더" }, action: { kind: "read" } });
    expect(cal.status).toBe("ok");
    if (cal.status !== "ok") throw new Error("expected ok");
    expect(cal.read.app.name).toBe("Calendar");

    const linux = new ActHost({
      platform: "linux",
      ownPid: 1,
      reader: null,
      stack: null,
      winFallback: null,
      displays: () => [],
      log: { event: () => undefined },
    });
    const res: ActResult = await linux.handle({ conversationId: "local", action: { kind: "read" } });
    expect(res).toMatchObject({ status: "refused", code: "unsupported_os" });
  });

  it("validates pure helpers (target resolution, scrollbar math, PowerShell handle escaping)", () => {
    expect(resolveTargetWindow([WINDOW_SLACK as AdWindow & { bounds: AdRect }, WINDOW_CALENDAR as AdWindow & { bounds: AdRect }], { app: "캘린더" }, null)).toMatchObject({
      window: { id: "w-200" },
    });
    expect(resolveTargetWindow([], undefined, null)).toEqual({ code: "no_target" });
    expect(nextScrollbarValue("0.2", "down", 3)).toBe("0.350");
    expect(nextScrollbarValue("0.0", "up", 3)).toBeNull();
    expect(nextScrollbarValue("50", "down", 3)).toBe("65");
    expect(() => msaaCommand("not-digits", { x: 0, y: 0, width: 10, height: 10 })).toThrow();
    expect(wheelCommand("12345", { x: 100, y: 200 }, "down", 3)).toContain("12345");
  });
});
