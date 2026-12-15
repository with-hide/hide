import { describe, expect, it } from "vitest";
import { AgentDesktopError, type AdNode, type AdRect, type AdSnapshot, type AdWindow } from "../agentDesktop";
import { ActHost, actHostCall, type ActReader } from "./actHost";
import { isActResult, type ActPicked, type ActReadView, type ActResult } from "./contract";
import { findScrollContainer, findScrollbar, fitReadView, nextScrollbarValue, resolveTargetWindow } from "./ladders";
import { msaaCommand, powershellArgs, wheelCommand, type WinBackgroundFallback } from "./winMsaa";

const WINDOW_SLACK: AdWindow = { id: "w-100", title: "Self DM", app_name: "Slack", pid: 500, bounds: { x: 0, y: 0, width: 800, height: 600 }, is_focused: false, visible: true };
const WINDOW_CALENDAR: AdWindow = { id: "w-200", title: "Calendar", app_name: "Calendar", pid: 600, bounds: { x: 100, y: 50, width: 900, height: 700 }, is_focused: false, visible: true };
const SLACK_PICKED: ActPicked = { app: "Slack", pid: 500, windowId: "w-100", title: "Self DM" };

type Mode = "ok" | "silent_noop" | "unsupported";

type FakeWorld = {
  windows: AdWindow[];
  /** macOS window order front to back, or null when it could not be read. */
  stack: number[] | null;
  fieldValue: string;
  buttonPressed: boolean;
  messages: string[];
  scrollTop: number;
  scrollbarValue: string;
  /** Where the far list row stands before any scroll (`900`: below the list's bottom at 460). */
  itemY: number;
  /** Scroll-to-visible put the row in view. */
  itemShown: boolean;
  /** Moves the composer row down by this much after the first act child: the window was laid out again. */
  shiftAfterAct: number;
  shifted: number;
  /** Clearing closes the composer instead of emptying it: the field leaves the window. */
  clearRemovesField: boolean;
  composerGone: boolean;
  /** The composer keeps one line, as a browser's `<input>` does: a line break written into it is dropped. */
  oneLineField: boolean;
  /** Which control has the keyboard focus. */
  focus: "field" | "send" | "none";
  /** The send button takes the focus when pressed and sends nothing, as a page whose form ignores the press does. */
  sendMovesFocusOnly: boolean;
  /** Buttons drawn above the composer, enough to push it past a read's element cap. */
  manyButtons: number;
  /** The send button's name and description, as apps label it. */
  sendName: string;
  sendDescription?: string;
  /** A second box of the composer's name appears beside it after the first act child. */
  twinAfterAct: boolean;
  twin: boolean;
  /** The operator rewrites the box while a background write runs. */
  editDuringSetValue?: string;
  /** The first act child waits past its time behind a pick's reads and never starts. */
  firstNotStarted: boolean;
  /** The far row sits outside any list. */
  rowOutsideList: boolean;
  /** The composer's value cannot be read (no value, nothing inside). */
  fieldUnread: boolean;
  /** The composer, with no value of its own, sits in a group the read cut at its depth limit. */
  fieldCut: boolean;
  /** The composer's value is empty and its words are a text run's name (an empty run value), as some editors give them. */
  fieldWordsInName: boolean;
  /** The composer has no value and one empty group inside it. */
  fieldEmptyGroup: boolean;
  /** The composer's value is a lone line break (an editor's empty mark) and its words sit in a text run's name. */
  fieldNewlineWordsInName: boolean;
  /** The composer's value is empty and its text is runs split at each space, as some editors draw words. */
  fieldRuns: boolean;
  /** As a browser draws it: the page in a web area, beside the browser's own address bar holding the page's address. */
  browser: boolean;
  /** The page shows a box's value written from outside only once the box has its focus, as Chromium does; the read shows this meanwhile. */
  pageLags: boolean;
  lagShown?: string;
  focusCalls: string[];
  /** The list is part of a page that scrolls as a whole, as a browser page's list is: it moves with each scroll, a screen at a time. */
  pageScrolls: boolean;
  /** After the first act child, the message list is replaced by another list in another place. */
  listSwapAfterAct: boolean;
  listSwapped: boolean;
  /** The composer left, and a box of another name, focused, took its exact place. */
  impostor: boolean;
  /** Sending puts the message in the conversation but leaves the draft in the box. */
  sendKeepsDraft: boolean;
  /** Pressing the send button draws this many new tool buttons and sends nothing. */
  manyButtonsOnSend: number;
  setValueMode: Mode | "policy_denied" | "perm_denied";
  clickMode: Mode | "unverified_but_applied";
  scrollToMode: "ok" | "unsupported";
  scrollContainerMode: "ok" | "unsupported";
  scrollbarMode: "ok" | "unsupported";
  typeMode: "ok" | "unsupported" | "partial";
  pressMode: Mode;
  msaaMode: "ok" | "no_match" | "silent_noop";
  wheelMode: "ok" | "silent_noop";
  snapshotSeq: number;
  releasedFolders: string[];
  pressCalls: { key: string; windowId?: string }[];
  clickCalls: string[];
  typeRefs: string[];
  msaaBounds: AdRect[];
  /** A browser tab strip whose label and place change on every read, as Aside's memory figures do. */
  noisyStrip: boolean;
  /** A chat that gets a new message on every read, as a live conversation does. */
  incoming: boolean;
  /** How long each read and each act child take on the act's clock, and what each child was given. */
  readCost: number;
  actCost: number;
  childBudgets: { at: number; ms: number }[];
};

function makeWorld(overrides: Partial<FakeWorld> = {}): FakeWorld {
  return {
    windows: [WINDOW_SLACK, WINDOW_CALENDAR],
    stack: [100, 200],
    fieldValue: "",
    buttonPressed: false,
    messages: ["hello"],
    scrollTop: 0,
    scrollbarValue: "0.000",
    itemY: 900,
    itemShown: false,
    shiftAfterAct: 0,
    shifted: 0,
    clearRemovesField: false,
    composerGone: false,
    oneLineField: false,
    focus: "field",
    sendMovesFocusOnly: false,
    manyButtons: 0,
    sendName: "Send",
    twinAfterAct: false,
    twin: false,
    firstNotStarted: false,
    sendKeepsDraft: false,
    impostor: false,
    listSwapAfterAct: false,
    browser: false,
    pageLags: false,
    focusCalls: [],
    pageScrolls: false,
    rowOutsideList: false,
    fieldUnread: false,
    fieldCut: false,
    fieldWordsInName: false,
    fieldEmptyGroup: false,
    fieldNewlineWordsInName: false,
    fieldRuns: false,
    listSwapped: false,
    manyButtonsOnSend: 0,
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
    msaaBounds: [],
    noisyStrip: false,
    incoming: false,
    readCost: 0,
    actCost: 0,
    childBudgets: [],
    ...overrides,
  };
}

/** A chat window: a message list with a far row and its scroll bar, a second short list with a longer bar, and the composer row. */
function buildSnapshot(world: FakeWorld, windowId: string): AdSnapshot {
  world.snapshotSeq += 1;
  if (world.incoming) world.messages.push(`incoming ${world.snapshotSeq}`);
  const s = `s${world.snapshotSeq}`;
  const app = windowId === WINDOW_CALENDAR.id ? "Calendar" : "Slack";
  const itemY = world.itemShown ? 120 : world.itemY - world.scrollTop;
  const row = 500 + world.shifted;
  const children: AdNode[] = [
    {
      ref_id: `@${s}:e1`,
      role: "list",
      name: world.listSwapped ? "Threads" : "Messages",
      bounds: world.listSwapped ? { x: 20, y: 40, width: 300, height: 200 } : world.pageScrolls ? { x: 20, y: 40 - world.scrollTop, width: 700, height: 1200 } : { x: 20, y: 40, width: 700, height: 420 },
      available_actions: ["Scroll"],
      children: [
        ...world.messages.map((text, index) => ({ role: "statictext", value: text, bounds: { x: 40, y: 60 + index * 40 - world.scrollTop, width: 500, height: 30 } })),
        ...(world.rowOutsideList ? [] : [{ ref_id: `@${s}:e9`, role: "link", name: "Old Message", states: itemY > 430 || itemY < 40 ? ["offscreen"] : [], bounds: { x: 40, y: itemY, width: 500, height: 30 } }]),
        { ref_id: `@${s}:sb1`, role: "scrollbar", name: "Vertical", value: world.scrollbarValue, bounds: { x: 700, y: 40, width: 16, height: 420 }, available_actions: ["SetValue"] },
      ],
    },
    {
      ref_id: `@${s}:side`,
      role: "list",
      name: "Channels",
      bounds: { x: 0, y: 0, width: 20, height: 600 },
      children: [{ ref_id: `@${s}:sb2`, role: "scrollbar", name: "Channels bar", value: "0.000", bounds: { x: 0, y: 0, width: 10, height: 600 }, available_actions: ["SetValue"] }],
    },
    {
      role: "group",
      name: "Composer",
      bounds: { x: 20, y: row, width: 760, height: 40 },
      children: [
        ...(world.composerGone ? [] : [{ ref_id: `@${s}:e2`, role: "textfield", name: "Message", ...(world.fieldUnread || world.fieldCut || world.fieldEmptyGroup ? {} : (world.browser && (world.lagShown ?? world.fieldValue) === "" ? {} : { value: world.fieldNewlineWordsInName ? "\n" : world.fieldWordsInName || world.fieldRuns ? "" : world.lagShown ?? world.fieldValue })), ...(world.fieldNewlineWordsInName ? { children: [{ role: "statictext", value: "", name: world.fieldValue }] } : {}), ...(world.fieldRuns ? { children: world.fieldValue.split(/( )/).filter(Boolean).map((run) => ({ role: "statictext", value: run })) } : {}), ...(world.fieldCut ? { subtree_truncated: true, children: [{ role: "group" }] } : {}), ...(world.fieldEmptyGroup ? { children: [{ role: "group" }] } : {}), ...(world.fieldWordsInName ? { children: [{ role: "statictext", value: "", name: world.fieldValue }] } : {}), states: world.focus === "field" ? ["focused"] : [], available_actions: ["SetValue", "TypeText"], bounds: { x: 20, y: row, width: 600, height: 40 } }]),
        { ref_id: `@${s}:e3`, role: "button", name: "Emoji", states: world.buttonPressed ? ["expanded"] : [], available_actions: world.clickMode === "unsupported" ? [] : ["Click"], bounds: { x: 640, y: row, width: 40, height: 40 } },
        ...(world.impostor ? [{ ref_id: `@${s}:e6`, role: "textfield", name: "검색", value: "", states: ["focused"], available_actions: ["SetValue"], bounds: { x: 20, y: row, width: 600, height: 40 } }] : []),
        ...(world.twin ? [{ ref_id: `@${s}:e5`, role: "textfield", name: "Message", value: "", available_actions: ["SetValue"], bounds: { x: 30, y: row, width: 600, height: 40 } }] : []),
        { ref_id: `@${s}:e4`, role: "button", name: world.sendName, ...(world.sendDescription ? { description: world.sendDescription } : {}), states: world.focus === "send" ? ["focused"] : [], available_actions: ["Click"], bounds: { x: 700, y: row, width: 60, height: 40 } },
      ],
    },
  ];
  if (world.rowOutsideList) {
    children.push({ ref_id: `@${s}:e9`, role: "link", name: "Old Message", states: ["offscreen"], bounds: { x: 40, y: 900, width: 500, height: 30 } });
  }
  if (world.manyButtons > 0) {
    children.splice(2, 0, {
      role: "toolbar",
      name: "Tools",
      bounds: { x: 20, y: 470, width: 760, height: 20 },
      children: Array.from({ length: world.manyButtons }, (_, index) => ({ ref_id: `@${s}:t${index}`, role: "button", name: `Tool ${index}`, available_actions: ["Click"], bounds: { x: 20 + (index % 70) * 10, y: 470, width: 9, height: 20 } })),
    });
  }
  if (world.noisyStrip || world.browser) {
    // As a browser draws it: the page in a web area, the browser's own tab strip beside it.
    const page: AdNode = { ref_id: `@${s}:page`, role: "webarea", name: "Page", bounds: { x: 0, y: 30, width: 770, height: 570 }, children: children.splice(0) };
    children.push(page, {
      ref_id: `@${s}:tabs`,
      role: "group",
      name: "Tabs",
      bounds: { x: 780, y: 40, width: 20, height: 400 },
      children: [{ role: "statictext", value: `Tab - Memory usage - ${100 + world.snapshotSeq} MB`, bounds: { x: 780, y: 40 + world.snapshotSeq, width: 20, height: 20 } }],
    });
    if (world.browser) children.unshift({ ref_id: `@${s}:addr`, role: "textfield", name: "Address and search bar", value: "127.0.0.1:8765/index.html", available_actions: ["SetValue"], bounds: { x: 0, y: 0, width: 800, height: 30 } });
  }
  return { app, snapshot_id: s, complete: true, tree: { ref_id: `@${s}:root`, role: "window", name: app, bounds: { x: 0, y: 0, width: 800, height: 600 }, children } };
}

type Harness = {
  host: ActHost;
  world: FakeWorld;
  events: { name: string; fields: Record<string, unknown> }[];
  /** Hands a request in as `hided` would, for a conversation asked over Slack's window unless it says otherwise (`picked: null`: none). */
  act: (raw: Record<string, unknown>) => Promise<ActResult>;
};

function makeHarness(overrides: Partial<FakeWorld> = {}, platform: NodeJS.Platform = "darwin", clock: { now: number } = { now: 1_000 }): Harness {
  const world = makeWorld(overrides);
  const events: { name: string; fields: Record<string, unknown> }[] = [];
  const acting = async (ms: number) => {
    world.childBudgets.push({ at: clock.now, ms });
    clock.now += world.actCost;
    if (world.shiftAfterAct && !world.shifted) world.shifted = world.shiftAfterAct;
    if (world.twinAfterAct) world.twin = true;
    if (world.listSwapAfterAct) world.listSwapped = true;
    if (world.firstNotStarted) {
      world.firstNotStarted = false;
      throw new AgentDesktopError("read", "not_started");
    }
  };
  const reader: ActReader = {
    actFolder: (seq) => `/tmp/act-${seq}`,
    releaseActFolder: (folder) => {
      world.releasedFolders.push(folder);
    },
    actFoldersHeld: () => 0,
    actListWindows: async () => world.windows,
    actSnapshot: async (windowId, _home, ms) => {
      world.childBudgets.push({ at: clock.now, ms: ms ?? Number.POSITIVE_INFINITY });
      clock.now += world.readCost;
      return buildSnapshot(world, windowId);
    },
    actSetValue: async (ref, value, _home, ms) => {
      await acting(ms ?? 0);
      if (ref.endsWith(":sb1")) {
        if (world.scrollbarMode === "unsupported") throw new AgentDesktopError("read", "ACTION_NOT_SUPPORTED");
        world.scrollbarValue = value;
        world.scrollTop += 120;
        return {};
      }
      if (ref.endsWith(":sb2")) throw new Error("the other list's scroll bar was moved");
      if (world.setValueMode === "perm_denied") throw new AgentDesktopError("permission", "PERM_DENIED");
      if (world.setValueMode === "unsupported") throw new AgentDesktopError("read", "ACTION_NOT_SUPPORTED");
      if (world.setValueMode === "policy_denied") throw new AgentDesktopError("read", "POLICY_DENIED");
      if (world.editDuringSetValue !== undefined) world.fieldValue = world.editDuringSetValue;
      if (world.pageLags && world.lagShown === undefined) world.lagShown = world.fieldValue;
      if (world.setValueMode === "ok") world.fieldValue = world.oneLineField ? value.replace(/[\r\n]/g, "") : value;
      return {};
    },
    actClear: async (_ref, _home, ms) => {
      await acting(ms ?? 0);
      if (world.clearRemovesField) {
        world.composerGone = true;
        return {};
      }
      if (world.setValueMode === "ok") world.fieldValue = "";
      return {};
    },
    actClick: async (ref, _home, ms) => {
      await acting(ms ?? 0);
      world.clickCalls.push(ref);
      if (world.clickMode === "unsupported") throw new AgentDesktopError("read", "ACTION_NOT_SUPPORTED");
      if (world.clickMode === "unverified_but_applied") {
        world.buttonPressed = true;
        throw new AgentDesktopError("read", "UNVERIFIED");
      }
      if (world.clickMode === "ok") {
        if (ref.endsWith(":e4") && world.sendMovesFocusOnly) {
          world.focus = "send";
          world.manyButtons = world.manyButtonsOnSend;
        } else if (ref.endsWith(":e4")) {
          if (world.fieldValue) world.messages.push(world.fieldValue);
          if (!world.sendKeepsDraft) world.fieldValue = "";
        } else if (ref.endsWith(":e2")) {
          world.focus = "field";
        } else {
          world.buttonPressed = true;
        }
      }
      return {};
    },
    actFocus: async (ref, _home, ms) => {
      await acting(ms ?? 0);
      world.focusCalls.push(ref);
      world.lagShown = undefined;
      if (ref.endsWith(":e2")) world.focus = "field";
      return {};
    },
    actScrollTo: async (_ref, _home, ms) => {
      await acting(ms ?? 0);
      if (world.scrollToMode === "unsupported") throw new AgentDesktopError("read", "ACTION_NOT_SUPPORTED");
      world.itemShown = true;
      return {};
    },
    actScroll: async (_ref, _direction, _amount, _home, ms) => {
      await acting(ms ?? 0);
      if (world.scrollContainerMode === "unsupported") throw new AgentDesktopError("read", "ACTION_NOT_SUPPORTED");
      world.scrollTop += world.pageScrolls ? 700 : 100;
      return {};
    },
    actType: async (ref, text, _home, ms) => {
      await acting(ms ?? 0);
      world.typeRefs.push(ref);
      if (world.typeMode === "unsupported") throw new AgentDesktopError("read", "ACTION_NOT_SUPPORTED");
      world.fieldValue += world.typeMode === "partial" ? text.slice(0, 1) : text;
      return {};
    },
    actPress: async (key, _home, options, ms) => {
      await acting(ms ?? 0);
      world.pressCalls.push({ key, windowId: options?.windowId });
      if (world.pressMode === "unsupported") throw new AgentDesktopError("read", "ACTION_NOT_SUPPORTED");
      if (world.pressMode === "silent_noop") return {};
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
          setMsaaValue: async (_windowId, bounds, value) => {
            world.msaaBounds.push(bounds);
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
    stack: { read: async () => world.stack },
    winFallback,
    displays: () => [{ x: 0, y: 0, width: 1440, height: 900 }],
    log: { event: (name, fields) => events.push({ name, fields }) },
    sleep: async () => undefined,
    now: () => clock.now,
  });
  const act = (raw: Record<string, unknown>) => host.handle({ picked: SLACK_PICKED, ...raw });
  return { host, world, events, act };
}

const ok = (result: ActResult): Extract<ActResult, { status: "ok" }> => {
  if (result.status !== "ok") throw new Error(`expected ok, got ${JSON.stringify(result).slice(0, 300)}`);
  return result;
};

const refOf = (view: ActReadView, name: string): string => view.elements.find((element) => element.name === name)!.ref;

describe("ActHost", () => {
  // Review O6: an allowed screen step holds the one queue; a read sent meanwhile answers once it ended.
  it("runs a screen step alone in its queue: an act call sent meanwhile waits for it", async () => {
    const { host, act } = makeHarness();
    const order: string[] = [];
    let finish!: () => void;
    const step = host.exclusive(async () => {
      order.push("step started");
      await new Promise<void>((resolve) => (finish = resolve));
      order.push("step ended");
    });
    const read = act({ conversationId: "thread:1", action: { kind: "read" } }).then((result) => order.push(`read ${result.status}`));
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(order).toEqual(["step started"]);
    finish();
    await Promise.all([step, read]);
    expect(order).toEqual(["step started", "step ended", "read ok"]);
  });

  it("reads the picked window, writes via set-value, verifies via re-read, and invalidates stale refs", async () => {
    const { act, world } = makeHarness();
    const read = ok(await act({ conversationId: "thread:1", threadId: 1, action: { kind: "read" } }));
    expect(isActResult(read)).toBe(true);
    expect(read).toMatchObject({ changed: false, read: { app: { name: "Slack" } } });
    const field = refOf(read.read, "Message");
    expect(ok(await act({ conversationId: "thread:1", threadId: 1, action: { kind: "fill", ref: field, text: "안녕" } }))).toMatchObject({ changed: true, via: "set_value" });
    expect(world.fieldValue).toBe("안녕");
    // Writing stops at the box: nothing was sent.
    expect(world.messages).toEqual(["hello"]);
    expect(await act({ conversationId: "thread:1", action: { kind: "fill", ref: field, text: "다시" } })).toMatchObject({ status: "refused", code: "stale_ref" });
  });

  it("refuses a ref from another conversation's read", async () => {
    const { act, world } = makeHarness();
    const read = ok(await act({ conversationId: "thread:1", action: { kind: "read" } }));
    expect(await act({ conversationId: "thread:2", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "x" } })).toMatchObject({ status: "refused", code: "stale_ref" });
    expect(world.fieldValue).toBe("");
  });

  it("writes a field that already held the text again and checks the read now, not the older one", async () => {
    const { act, world } = makeHarness({ fieldValue: "같은 글" });
    const read = ok(await act({ conversationId: "thread:1", action: { kind: "read" } }));
    // The operator changed the field after the agent's read; the agent's request still writes and reads it back.
    world.fieldValue = "바뀐 글";
    expect(ok(await act({ conversationId: "thread:1", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "같은 글" } }))).toMatchObject({ via: "set_value" });
    expect(world.fieldValue).toBe("같은 글");
  });

  it("treats a silent-noop set-value as failed: MSAA at the field's place now on Windows, needs_physical at its place now on macOS", async () => {
    const mac = makeHarness({ setValueMode: "silent_noop", shiftAfterAct: 10 }, "darwin");
    const macRead = ok(await mac.act({ conversationId: "thread:2", action: { kind: "read" } }));
    const macFill = await mac.act({ conversationId: "thread:2", action: { kind: "fill", ref: refOf(macRead.read, "Message"), text: "hello" } });
    expect(isActResult(macFill)).toBe(true);
    // The window was laid out again after the step: the physical point is where the field is now, with its fresh ref.
    expect(macFill).toMatchObject({ status: "needs_physical", reason: "unchanged_after_background", physical: { kind: "fill", app: "Slack", windowId: "w-100", text: "hello", point: { x: 320, y: 530, unit: "point" }, ref: `@s${mac.world.snapshotSeq}:e2` } });

    const win = makeHarness({ setValueMode: "silent_noop", msaaMode: "ok", shiftAfterAct: 10 }, "win32");
    const winRead = ok(await win.act({ conversationId: "thread:3", action: { kind: "read" } }));
    const winFill = ok(await win.act({ conversationId: "thread:3", action: { kind: "fill", ref: refOf(winRead.read, "Message"), text: "카톡 테스트" } }));
    expect(winFill).toMatchObject({ changed: true, via: "msaa_value" });
    expect(winFill.attempts.map((a) => [a.step, a.outcome])).toEqual([["set_value", "unchanged"], ["msaa_value", "verified"]]);
    expect(win.world.msaaBounds).toEqual([{ x: 20, y: 510, width: 600, height: 40 }]);
  });

  it("takes a one-line field that dropped the line breaks as written, and says so", async () => {
    const { act, world } = makeHarness({ oneLineField: true });
    const read = ok(await act({ conversationId: "thread:1", action: { kind: "read" } }));
    const filled = ok(await act({ conversationId: "thread:1", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "첫 줄\n둘째 줄" } }));
    expect(filled.observed).toContain("one line");
    expect(world.fieldValue).toBe("첫 줄둘째 줄");
  });

  it("never takes a field that is gone for an emptied one", async () => {
    const { act } = makeHarness({ fieldValue: "지울 글", clearRemovesField: true });
    const read = ok(await act({ conversationId: "thread:1", action: { kind: "read" } }));
    expect(await act({ conversationId: "thread:1", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "" } })).toMatchObject({ status: "refused", code: "element_not_found" });
  });

  it("handles click: confirms UNVERIFIED when re-read changed, and returns needs_physical when AXPress is missing", async () => {
    const applied = makeHarness({ clickMode: "unverified_but_applied" });
    const r1 = ok(await applied.act({ conversationId: "thread:4", action: { kind: "read" } }));
    expect(ok(await applied.act({ conversationId: "thread:4", action: { kind: "click", ref: refOf(r1.read, "Emoji") } }))).toMatchObject({ changed: true, via: "ax_press" });

    const unsupported = makeHarness({ clickMode: "unsupported" });
    const r2 = ok(await unsupported.act({ conversationId: "thread:4", action: { kind: "read" } }));
    expect(await unsupported.act({ conversationId: "thread:4", action: { kind: "click", ref: refOf(r2.read, "Emoji") } })).toMatchObject({
      status: "needs_physical",
      reason: "no_background_action",
      physical: { kind: "click", label: "Emoji", point: { x: 660, y: 520, unit: "point" } },
    });
  });

  it("does not count a change elsewhere in the window as a press: a browser's tab strip or a new chat message", async () => {
    for (const noise of [{ noisyStrip: true }, { incoming: true }]) {
      const { act, world } = makeHarness({ ...noise, clickMode: "silent_noop" });
      const read = ok(await act({ conversationId: "thread:13", action: { kind: "read" } }));
      const result = await act({ conversationId: "thread:13", action: { kind: "click", ref: refOf(read.read, "Emoji") } });
      expect(result, JSON.stringify(noise)).toMatchObject({ status: "needs_physical", reason: "unchanged_after_background", physical: { kind: "click" } });
      expect(world.buttonPressed).toBe(false);
    }
  });

  it("writes up to the box and refuses a send in every form: the send control, Return, Space on it, and the retired submit", async () => {
    const { act, world, events } = makeHarness({ fieldValue: "" });
    const read = ok(await act({ conversationId: "thread:9", threadId: 9, action: { kind: "read" } }));
    expect(ok(await act({ conversationId: "thread:9", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "비밀 메시지" } }))).toMatchObject({ via: "set_value" });
    const fresh = ok(await act({ conversationId: "thread:9", action: { kind: "read" } }));
    expect(await act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(fresh.read, "Send") } })).toMatchObject({ status: "refused", code: "send_by_user" });
    expect(await act({ conversationId: "thread:9", action: { kind: "press", key: "Return" } })).toMatchObject({ status: "refused", code: "send_by_user" });
    world.focus = "send";
    expect(await act({ conversationId: "thread:9", action: { kind: "press", key: "space" } })).toMatchObject({ status: "refused", code: "send_by_user" });
    expect(await act({ conversationId: "thread:9", action: { kind: "submit" } })).toMatchObject({ status: "refused", code: "invalid_request" });
    expect(world.messages).toEqual(["hello"]);
    expect(world.fieldValue).toBe("비밀 메시지");
    expect(world.clickCalls).toEqual([]);
    expect(world.pressCalls).toEqual([]);
    expect(events.some((event) => event.name !== "ask.act")).toBe(false);
    expect(JSON.stringify(events)).not.toContain("비밀 메시지");
  });

  it("scrolls a far row into view by the ref a read gave, repeating a rung while the list moves", async () => {
    // Scroll-to-visible missing: the list moves 100 a step until the row (at 900) is inside it (bottom 460).
    const container = makeHarness({ scrollToMode: "unsupported" });
    const r1 = ok(await container.act({ conversationId: "thread:5", action: { kind: "read" } }));
    const s1 = ok(await container.act({ conversationId: "thread:5", action: { kind: "scroll", ref: refOf(r1.read, "Old Message") } }));
    expect(s1).toMatchObject({ via: "scroll_container", changed: true });
    expect(s1.read.elements.find((element) => element.name === "Old Message")?.visible).toBe(true);

    // The list's own scroll bar (never the longer one of the other list) when the container does not scroll either.
    const bar = makeHarness({ scrollToMode: "unsupported", scrollContainerMode: "unsupported" });
    const r2 = ok(await bar.act({ conversationId: "thread:5", action: { kind: "read" } }));
    const s2 = ok(await bar.act({ conversationId: "thread:5", action: { kind: "scroll", ref: refOf(r2.read, "Old Message") } }));
    expect(s2.via).toBe("scrollbar_value");
    expect(s2.attempts.map((a) => a.step)).toEqual(["scroll_to", "scroll_container", "scrollbar_value"]);
  });

  it("does not call a scroll done while the row is still out of view, however much the list moved", async () => {
    const { act } = makeHarness({ scrollToMode: "unsupported", scrollbarMode: "unsupported", itemY: 50_000 });
    const read = ok(await act({ conversationId: "thread:5", action: { kind: "read" } }));
    const result = await act({ conversationId: "thread:5", action: { kind: "scroll", ref: refOf(read.read, "Old Message") } });
    expect(result).toMatchObject({ status: "needs_physical", reason: "unchanged_after_background", physical: { kind: "scroll", direction: "down" } });
  });

  it("follows a list that moves with its page as it scrolls, by its name, and answers the move it made", async () => {
    const byRef = makeHarness({ pageScrolls: true, scrollToMode: "unsupported" });
    const read = ok(await byRef.act({ conversationId: "thread:5", action: { kind: "read" } }));
    expect(ok(await byRef.act({ conversationId: "thread:5", action: { kind: "scroll", ref: refOf(read.read, "Old Message") } }))).toMatchObject({ via: "scroll_container", changed: true });
    const down = makeHarness({ pageScrolls: true });
    expect(ok(await down.act({ conversationId: "thread:5", action: { kind: "scroll", direction: "down", amount: 3 } }))).toMatchObject({ via: "scroll_container", changed: true });
  });

  it("stops a scroll whose list left the window, and never moves another list or points at the window's middle", async () => {
    const { act, world } = makeHarness({ scrollToMode: "unsupported", listSwapAfterAct: true });
    const read = ok(await act({ conversationId: "thread:5", action: { kind: "read" } }));
    expect(await act({ conversationId: "thread:5", action: { kind: "scroll", ref: refOf(read.read, "Old Message") } })).toMatchObject({ status: "refused", code: "element_not_found" });
    expect(world.scrollTop).toBe(0);
  });

  it("runs a directional scroll down the ladder to the Windows wheel, then needs_physical", async () => {
    const winWheel = makeHarness({ scrollContainerMode: "unsupported", scrollbarMode: "unsupported", wheelMode: "ok" }, "win32");
    expect(ok(await winWheel.act({ conversationId: "thread:5", action: { kind: "scroll", direction: "down", amount: 3 } })).via).toBe("win_wheel");
    const failAll = makeHarness({ scrollContainerMode: "unsupported", scrollbarMode: "unsupported" }, "darwin");
    expect(await failAll.act({ conversationId: "thread:5", action: { kind: "scroll", direction: "down", amount: 4 } })).toMatchObject({
      status: "needs_physical",
      physical: { kind: "scroll", direction: "down", amount: 4 },
    });
  });

  it("does not count a label changing elsewhere in the window as a scroll", async () => {
    const { act, world } = makeHarness({ noisyStrip: true, scrollContainerMode: "unsupported", scrollbarMode: "unsupported" });
    expect(await act({ conversationId: "thread:12", action: { kind: "scroll", direction: "down" } })).toMatchObject({ status: "needs_physical", reason: "no_background_action" });
    expect(world.scrollTop).toBe(0);
  });

  it("finds the message box in the whole read, past the element cap of what the agent is shown", async () => {
    const { act, world } = makeHarness({ manyButtons: 120 });
    const read = ok(await act({ conversationId: "thread:11", action: { kind: "read" } }));
    expect(read.read.elements.some((element) => element.name === "Message")).toBe(false);
    expect(ok(await act({ conversationId: "thread:11", action: { kind: "type", text: "!" } }))).toMatchObject({ via: "type_text" });
    expect(world.fieldValue).toBe("!");
  });

  it("answers a click on a box that already has the focus as done, with nothing changed", async () => {
    const { act } = makeHarness();
    const read = ok(await act({ conversationId: "thread:4", action: { kind: "read" } }));
    expect(ok(await act({ conversationId: "thread:4", action: { kind: "click", ref: refOf(read.read, "Message") } }))).toMatchObject({ changed: false, observed: "the field has the focus" });
  });

  it("refuses a click on, or Space into, any control whose name or description speaks of sending", async () => {
    for (const label of [{ sendName: "Send (Enter)" }, { sendName: "메시지 전송" }, { sendName: "↑", sendDescription: "Send message" }]) {
      const { act, world } = makeHarness({ fieldValue: "초안", ...label });
      const read = ok(await act({ conversationId: "thread:4", action: { kind: "read" } }));
      const send = read.read.elements.find((element) => element.role === "button" && element.name !== "Emoji")!.ref;
      expect(await act({ conversationId: "thread:4", action: { kind: "click", ref: send } }), JSON.stringify(label)).toMatchObject({ status: "refused", code: "send_by_user" });
      // Space goes to the focused control: with the send control focused it is a send, whatever ref names.
      world.focus = "send";
      expect(await act({ conversationId: "thread:4", action: { kind: "press", key: "space" } }), JSON.stringify(label)).toMatchObject({ status: "refused", code: "send_by_user" });
      const fresh = ok(await act({ conversationId: "thread:4", action: { kind: "read" } }));
      expect(await act({ conversationId: "thread:4", action: { kind: "press", key: "space", ref: refOf(fresh.read, "Emoji") } }), JSON.stringify(label)).toMatchObject({ status: "refused", code: "not_focused" });
      expect(world.clickCalls).toEqual([]);
      expect(world.pressCalls).toEqual([]);
      expect(world.messages).toEqual(["hello"]);
    }
  });

  it("presses nothing in a window while a draft Hide wrote waits in its box: an unlabelled send button, a key, until the box is emptied", async () => {
    const { act, world } = makeHarness({ sendName: "↑" });
    const read = ok(await act({ conversationId: "thread:9", action: { kind: "read" } }));
    ok(await act({ conversationId: "thread:9", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "초안" } }));
    const fresh = ok(await act({ conversationId: "thread:9", action: { kind: "read" } }));
    expect(await act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(fresh.read, "↑") } })).toMatchObject({ status: "refused", code: "draft_pending" });
    expect(await act({ conversationId: "thread:9", action: { kind: "press", key: "space" } })).toMatchObject({ status: "refused", code: "draft_pending" });
    expect(world.clickCalls).toEqual([]);
    expect(world.pressCalls).toEqual([]);
    expect(world.messages).toEqual(["hello"]);
    // The operator sent it themselves: the window is free again.
    world.fieldValue = "";
    const after = ok(await act({ conversationId: "thread:9", action: { kind: "read" } }));
    expect(ok(await act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(after.read, "Emoji") } }))).toMatchObject({ via: "ax_press" });
  });

  it("presses nothing in a window whose box holds text now, whoever wrote it and however it got there, or whose box cannot be read", async () => {
    // The operator's own draft, never written by Hide.
    const own = makeHarness({ sendName: "↑", fieldValue: "사용자 초안" });
    const r1 = ok(await own.act({ conversationId: "thread:9", action: { kind: "read" } }));
    expect(await own.act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(r1.read, "↑") } })).toMatchObject({ status: "refused", code: "draft_pending" });
    // Hide's write whose read after did not fit in the time: the box holds it all the same.
    const clock = { now: 0 };
    const late = makeHarness({ sendName: "↑", actCost: 11_900 }, "darwin", clock);
    const r2 = ok(await late.act({ conversationId: "thread:9", action: { kind: "read" } }));
    clock.now = 0;
    expect(await late.act({ conversationId: "thread:9", action: { kind: "fill", ref: refOf(r2.read, "Message"), text: "초안" } })).toMatchObject({ code: "unconfirmed" });
    late.world.actCost = 0;
    clock.now = 100_000;
    const r3 = ok(await late.act({ conversationId: "thread:9", action: { kind: "read" } }));
    expect(await late.act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(r3.read, "↑") } })).toMatchObject({ status: "refused", code: "draft_pending" });
    // Hide's write, then the composer row moved.
    const moved = makeHarness({ sendName: "↑", shiftAfterAct: 200 });
    const r4 = ok(await moved.act({ conversationId: "thread:9", action: { kind: "read" } }));
    // The box moved away during the write, so Hide cannot tell it is the same box: the write's answer is a refusal, and the box holds the text.
    await moved.act({ conversationId: "thread:9", action: { kind: "fill", ref: refOf(r4.read, "Message"), text: "초안" } });
    expect(moved.world.fieldValue).toBe("초안");
    const r5 = ok(await moved.act({ conversationId: "thread:9", action: { kind: "read" } }));
    expect(await moved.act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(r5.read, "↑") } })).toMatchObject({ status: "refused", code: "draft_pending" });
    // A box whose value cannot be read.
    const unread = makeHarness({ fieldUnread: true });
    const r6 = ok(await unread.act({ conversationId: "thread:9", action: { kind: "read" } }));
    expect(await unread.act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(r6.read, "Emoji") } })).toMatchObject({ status: "refused", code: "draft_pending" });
    for (const harness of [own, late, moved, unread]) expect(harness.world.clickCalls).toEqual([]);
  });

  it("takes a box the read cut at its depth limit for an unread one: nothing is pressed", async () => {
    const { act, world } = makeHarness({ sendName: "↑", fieldCut: true, fieldValue: "숨은 초안" });
    const read = ok(await act({ conversationId: "thread:9", action: { kind: "read" } }));
    expect(await act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(read.read, "↑") } })).toMatchObject({ status: "refused", code: "draft_pending" });
    expect(world.clickCalls).toEqual([]);
  });

  it("reads a box's words as a bundle does, and takes a box with no value and no words for an unread one", async () => {
    for (const shape of [{ fieldWordsInName: true, fieldValue: "이름에 든 초안" }, { fieldEmptyGroup: true }, { fieldNewlineWordsInName: true, fieldValue: "줄바꿈 뒤 초안" }]) {
      const { act, world } = makeHarness({ sendName: "↑", ...shape });
      const read = ok(await act({ conversationId: "thread:9", action: { kind: "read" } }));
      expect(await act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(read.read, "↑") } }), JSON.stringify(shape)).toMatchObject({ status: "refused", code: "draft_pending" });
      expect(world.clickCalls).toEqual([]);
    }
  });

  it("builds a write over the whole box on its runs joined as written, spaces kept", async () => {
    const { act, world } = makeHarness({ fieldRuns: true, fieldValue: "앞 뒤", typeMode: "unsupported" });
    expect(ok(await act({ conversationId: "thread:11", action: { kind: "type", text: "!" } }))).toMatchObject({ via: "set_value" });
    expect(world.fieldValue).toBe("앞 뒤!");
  });

  it("reads a page's box again after focusing it when the write does not show yet, so the write is confirmed and its draft stops a press", async () => {
    const { act, world } = makeHarness({ browser: true, pageLags: true, focus: "none" });
    const read = ok(await act({ conversationId: "thread:11", action: { kind: "read" } }));
    expect(ok(await act({ conversationId: "thread:11", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "초안" } }))).toMatchObject({ via: "set_value", changed: true });
    expect(world.focusCalls).toHaveLength(1);
    const again = ok(await act({ conversationId: "thread:11", action: { kind: "read" } }));
    expect(await act({ conversationId: "thread:11", action: { kind: "click", ref: refOf(again.read, "Emoji") } })).toMatchObject({ status: "refused", code: "draft_pending" });
    const native = makeHarness({ pageLags: true, setValueMode: "silent_noop", focus: "none" });
    const plain = ok(await native.act({ conversationId: "thread:11", action: { kind: "read" } }));
    await native.act({ conversationId: "thread:11", action: { kind: "fill", ref: refOf(plain.read, "Message"), text: "초안" } });
    expect(native.world.focusCalls).toEqual([]);
  });

  it("counts only the page's boxes in a browser: its address bar is no draft, and an input the page hands with no value and nothing inside is empty", async () => {
    const empty = makeHarness({ browser: true, fieldUnread: true });
    const read = ok(await empty.act({ conversationId: "thread:11", action: { kind: "read" } }));
    expect(ok(await empty.act({ conversationId: "thread:11", action: { kind: "click", ref: refOf(read.read, "Emoji") } }))).toMatchObject({ status: "ok" });
    const drafted = makeHarness({ browser: true, fieldValue: "페이지 칸의 초안" });
    const again = ok(await drafted.act({ conversationId: "thread:11", action: { kind: "read" } }));
    expect(await drafted.act({ conversationId: "thread:11", action: { kind: "click", ref: refOf(again.read, "Emoji") } })).toMatchObject({ status: "refused", code: "draft_pending" });
    expect(drafted.world.clickCalls).toEqual([]);
  });

  it("presses nothing whose words changed since the agent's read: the node read now is the one checked", async () => {
    const { act, world } = makeHarness({ sendName: "↑" });
    const read = ok(await act({ conversationId: "thread:9", action: { kind: "read" } }));
    world.sendDescription = "Send message";
    expect(await act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(read.read, "↑") } })).toMatchObject({ status: "refused" });
    expect(world.clickCalls).toEqual([]);
    expect(world.messages).toEqual(["hello"]);
  });

  it("scrolls an element in no list only by scroll-to-visible, and refuses without moving anything when that fails", async () => {
    const { act, world } = makeHarness({ scrollToMode: "unsupported", rowOutsideList: true });
    const read = ok(await act({ conversationId: "thread:5", action: { kind: "read" } }));
    expect(await act({ conversationId: "thread:5", action: { kind: "scroll", ref: refOf(read.read, "Old Message") } })).toMatchObject({ status: "refused", code: "element_not_found" });
    expect(world.scrollTop).toBe(0);
  });

  it("presses no key when the focus cannot be read: where it would go is unknown", async () => {
    const { act, world } = makeHarness({ focus: "none" });
    expect(await act({ conversationId: "thread:5", action: { kind: "press", key: "space" } })).toMatchObject({ status: "refused", code: "not_focused" });
    expect(world.pressCalls).toEqual([]);
  });

  it("never takes a box of another name in the same place for the one written: no write or point goes to it", async () => {
    const { act, world } = makeHarness({ setValueMode: "silent_noop" });
    const read = ok(await act({ conversationId: "thread:9", action: { kind: "read" } }));
    world.composerGone = true;
    world.impostor = true;
    expect(await act({ conversationId: "thread:9", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "" } })).toMatchObject({ status: "refused", code: "element_not_found" });
  });

  it("calls a step whose child never started (its time ran out in the line) timed out, not unconfirmed", async () => {
    const { act, world } = makeHarness({ firstNotStarted: true });
    const read = ok(await act({ conversationId: "thread:6", action: { kind: "read" } }));
    expect(await act({ conversationId: "thread:6", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "글" } })).toMatchObject({ status: "refused", code: "timed_out" });
    expect(world.fieldValue).toBe("");
  });

  it("stops a background write over the whole field when the operator changed the field meanwhile", async () => {
    const { act, world } = makeHarness({ fieldValue: "앞", typeMode: "unsupported", setValueMode: "silent_noop", editDuringSetValue: "사람이 고친 글" }, "win32");
    expect(await act({ conversationId: "thread:11", action: { kind: "type", text: "뒤" } })).toMatchObject({ status: "refused", code: "unconfirmed" });
    expect(world.msaaBounds).toEqual([]);
    expect(world.fieldValue).toBe("사람이 고친 글");
  });

  it("sends no write and no point to a box it cannot tell apart from another of the same name", async () => {
    const { act, world } = makeHarness({ setValueMode: "silent_noop", twinAfterAct: true });
    const read = ok(await act({ conversationId: "thread:2", action: { kind: "read" } }));
    expect(world.twin).toBe(false);
    expect(await act({ conversationId: "thread:2", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "글" } })).toMatchObject({ status: "refused", code: "element_not_found" });
  });

  it("reads the window again before a ref-less action, so it never acts on the agent's older read", async () => {
    const { act, world } = makeHarness();
    ok(await act({ conversationId: "thread:11", action: { kind: "read" } }));
    world.fieldValue = "typed by the operator meanwhile";
    expect(await act({ conversationId: "thread:11", action: { kind: "type", text: "!" } })).toMatchObject({ status: "ok", changed: true, via: "type_text" });
    expect(world.typeRefs).toEqual(["@s2:e2"]);
    expect(world.fieldValue).toBe("typed by the operator meanwhile!");
  });

  it("never writes over a field that changed while typing", async () => {
    const { act, world } = makeHarness({ fieldValue: "앞", typeMode: "partial" });
    expect(await act({ conversationId: "thread:11", action: { kind: "type", text: "뒤에 붙일 글" } })).toMatchObject({ status: "refused", code: "unconfirmed" });
    expect(world.fieldValue).toBe("앞뒤");
  });

  it("answers the host call on a system without an act host with unsupported_os", async () => {
    const call = actHostCall(() => null);
    expect(await call.run({ conversationId: "local", action: { kind: "read" } })).toMatchObject({ status: "refused", code: "unsupported_os" });
    expect(call.timeoutMs).toBeGreaterThan(14_000);
  });

  it("acts by default on the window its own conversation was asked over, and refuses when that window is gone", async () => {
    const { act, world } = makeHarness();
    const calendar: ActPicked = { app: "Calendar", pid: 600, windowId: "w-200", title: "Calendar" };
    expect(await act({ conversationId: "thread:2", picked: calendar, action: { kind: "read" } })).toMatchObject({ status: "ok", read: { window: { id: "w-200" } } });
    expect(await act({ conversationId: "thread:1", action: { kind: "read" } })).toMatchObject({ status: "ok", read: { window: { id: "w-100" } } });
    expect(await act({ conversationId: "pane:p1", picked: null, action: { kind: "read" } })).toMatchObject({ status: "refused", code: "no_target" });
    // The asked-over window closed: another window of the same app, or its number reused by another app, is never taken instead.
    world.windows = [{ ...WINDOW_SLACK, id: "w-101", title: "general" }, WINDOW_CALENDAR];
    expect(await act({ conversationId: "thread:1", action: { kind: "read" } })).toMatchObject({ status: "refused", code: "window_not_found" });
    world.windows = [{ ...WINDOW_CALENDAR, id: "w-100" }];
    expect(await act({ conversationId: "thread:1", action: { kind: "read" } })).toMatchObject({ status: "refused", code: "window_not_found" });
  });

  it("takes a named app by its exact name only, lists the open apps when none matches, and refuses an unclear front window", async () => {
    const { act, world } = makeHarness();
    expect(ok(await act({ conversationId: "thread:10", target: { app: " calendar " }, action: { kind: "read" } })).read.app.name).toBe("Calendar");
    for (const app of ["캘린더", "Cal"]) {
      const result = await act({ conversationId: "thread:10", target: { app }, action: { kind: "read" } });
      expect(result).toMatchObject({ status: "refused", code: "app_not_found" });
      if (result.status === "refused") expect(result.nextAction).toContain("Slack, Calendar");
    }
    expect(await act({ conversationId: "thread:10", target: { app: "  " }, action: { kind: "read" } })).toMatchObject({ status: "refused", code: "invalid_request" });
    // Two Slack windows on macOS with the stack unread: which is in front is unknown.
    world.windows = [WINDOW_SLACK, { ...WINDOW_SLACK, id: "w-101", title: "general" }];
    world.stack = null;
    const unclear = await act({ conversationId: "thread:10", target: { app: "Slack" }, action: { kind: "read" } });
    expect(unclear).toMatchObject({ status: "refused", code: "ambiguous_target" });
    if (unclear.status === "refused") expect(unclear.nextAction).toContain("w-101");
    world.stack = [101, 100];
    expect(await act({ conversationId: "thread:10", target: { app: "Slack" }, action: { kind: "read" } })).toMatchObject({ status: "ok", read: { window: { id: "w-101" } } });
  });

  it("counts an act's time from when the host took it: one that waited too long does nothing, and no child outlives the deadline", async () => {
    const clock = { now: 0 };
    const { act, world } = makeHarness({ readCost: 6_000 }, "darwin", clock);
    const results = await Promise.all([0, 1, 2].map(() => act({ conversationId: "thread:6", action: { kind: "read" } })));
    expect(results.map((result) => result.status)).toEqual(["ok", "ok", "refused"]);
    expect(results[2]).toMatchObject({ code: "timed_out" });
    expect(world.childBudgets).toHaveLength(2);
    for (const child of world.childBudgets) expect(child.at + child.ms + 2_000).toBeLessThanOrEqual(14_000);
  });

  it("calls an act whose step ran but whose read after did not fit unconfirmed, never timed out as if nothing happened", async () => {
    const clock = { now: 0 };
    const { act, world } = makeHarness({ actCost: 11_900 }, "darwin", clock);
    const read = ok(await act({ conversationId: "thread:6", action: { kind: "read" } }));
    clock.now = 0;
    const result = await act({ conversationId: "thread:6", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "글" } });
    expect(result).toMatchObject({ status: "refused", code: "unconfirmed" });
    expect(world.fieldValue).toBe("글");
  });

  it("refuses what waits once the app stops", async () => {
    const { act, host } = makeHarness();
    const first = act({ conversationId: "thread:7", action: { kind: "read" } });
    const queued = act({ conversationId: "thread:7", action: { kind: "read" } });
    await host.stop();
    await first;
    expect(await queued).toMatchObject({ status: "refused", code: "host_unavailable" });
  });

  it("refuses a line break in typed text, which the app would read as Return, before it reaches the app", async () => {
    const { act, world } = makeHarness();
    for (const text of ["one\ntwo", "one\rtwo", "one\u2028two", "one\u2029two"]) {
      expect(await act({ conversationId: "thread:4", action: { kind: "type", text } })).toMatchObject({ status: "refused", code: "use_fill" });
    }
    expect(world.typeRefs).toEqual([]);
    expect(world.pressCalls).toEqual([]);
  });

  it("refuses Return or Enter on press as agent-desktop reads the combo, whatever the modifiers and spaces", async () => {
    const { act, world } = makeHarness();
    for (const key of ["cmd+shift+return", "alt+Return", "option+enter", "ctrl+shift+enter", "KP_Enter", "Shift + NumpadEnter", "re turn", "cmd+ent er"]) {
      expect(await act({ conversationId: "thread:5", action: { kind: "press", key } }), key).toMatchObject({ status: "refused", code: "send_by_user" });
    }
    expect(world.pressCalls).toEqual([]);
    expect(await act({ conversationId: "thread:5", action: { kind: "press", key: "escape" } })).not.toMatchObject({ status: "refused" });
  });

  it("refuses on a system without the feature", async () => {
    const linux = new ActHost({ platform: "linux", ownPid: 1, reader: null, stack: null, winFallback: null, displays: () => [], log: { event: () => undefined } });
    const res: ActResult = await linux.handle({ conversationId: "local", action: { kind: "read" } });
    expect(res).toMatchObject({ status: "refused", code: "unsupported_os" });
  });

  it("validates pure helpers (target resolution, scroll bars, read size, PowerShell handle escaping)", () => {
    const windows = [WINDOW_SLACK, WINDOW_CALENDAR] as (AdWindow & { bounds: AdRect })[];
    expect(resolveTargetWindow(windows, true, { app: "Calendar" }, null)).toMatchObject({ window: { id: "w-200" } });
    expect(resolveTargetWindow([], true, undefined, null)).toEqual({ code: "no_target" });
    expect(nextScrollbarValue("0.2", "down", 3)).toBe("0.350");
    expect(nextScrollbarValue("0.0", "up", 3)).toBeNull();
    expect(nextScrollbarValue("50", "down", 3)).toBe("65");
    const world = makeWorld();
    const tree = buildSnapshot(world, "w-100").tree;
    const messages = tree.children![0]!;
    expect(findScrollbar(tree, messages, "down")?.name).toBe("Vertical");
    // A browser on Windows: the renderer's own scrolling pane holds the document; a directional scroll means the list in the page.
    const list: AdNode = { ref_id: "@s9:l", role: "list", name: "긴 목록", bounds: { x: 10, y: 300, width: 900, height: 200 } };
    const renderer: AdNode = {
      ref_id: "@s9:root",
      role: "window",
      bounds: { x: 0, y: 0, width: 1900, height: 1100 },
      children: [{ ref_id: "@s9:pane", role: "pane", name: "Chrome Legacy Window", available_actions: ["Scroll"], bounds: { x: 0, y: 80, width: 1900, height: 1000 }, children: [{ ref_id: "@s9:doc", role: "document", bounds: { x: 0, y: 80, width: 1900, height: 1000 }, children: [list] }] }],
    };
    expect(findScrollContainer(renderer)).toBe(list);
    expect(() => msaaCommand("not-digits", { x: 0, y: 0, width: 10, height: 10 })).toThrow();
    expect(wheelCommand("12345", { x: 100, y: 200 }, "down", 3)).toContain("12345");
    // The script reaches PowerShell encoded: the command line holds no quote for Windows' quoting to strip.
    const args = powershellArgs(msaaCommand("42", { x: 1, y: 2, width: 3, height: 4 }));
    expect(args.slice(0, 5)).toEqual(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand"]);
    expect(args.join(" ")).not.toMatch(/["']/);
    expect(Buffer.from(args[5]!, "base64").toString("utf16le")).toBe(msaaCommand("42", { x: 1, y: 2, width: 3, height: 4 }));
  });

  it("cuts a read to its byte cap, keeping the newest lines and saying how many went", () => {
    const pieces = Array.from({ length: 400 }, (_, index) => ({ role: "text", text: `line ${index} ${"x".repeat(200)}`, depth: 1, visible: index >= 300 }));
    const view: ActReadView = { readId: "r-1", readAt: 0, unit: "point", app: { name: "Slack", pid: 1 }, window: { id: "w-1", title: "t", url: null }, focus: null, pieces, elements: [], complete: true, lists: [], dropped: {} };
    const cut = fitReadView(view, 30_000);
    expect(new TextEncoder().encode(JSON.stringify(cut)).length).toBeLessThanOrEqual(30_000);
    expect(cut.pieces.at(-1)?.text).toContain("line 399");
    expect(cut.dropped.bytes).toBe(400 - cut.pieces.length);
    expect(fitReadView(view, 10_000_000)).toBe(view);
  });
});
