import { describe, expect, it } from "vitest";
import { AgentDesktopError, type AdNode, type AdRect, type AdSnapshot, type AdWindow, type AgentDesktop } from "../agentDesktop";
import { ActHost, actHostCall, type ActReader } from "./actHost";
import type { PressMarker } from "./arrow";
import { isActResult, parseActRequest, type ActConfirm, type ActPicked, type ActReadView, type ActRequest, type ActResult } from "./contract";
import { tryOf, type EndedAct } from "../notes/appNotes";
import { insertedInto, isWritable, readBox } from "./box";
import { findSameNode } from "./find";
import { findScrollbar, findScrollContainer, listAround, nextScrollbarValue } from "./scroll";
import { resolveTargetWindow } from "./target";
import { buildReadView, fitReadView } from "./view";
import { runScreenStep, screenStep, type HeadedTool } from "../physical/step";
import { clickCommand, msaaCommand, powershellArgs, wheelCommand, type WinBackgroundFallback } from "./winMsaa";

const WINDOW_SLACK: AdWindow = { id: "w-100", title: "Self DM", app_name: "Slack", pid: 500, bounds: { x: 0, y: 0, width: 800, height: 600 }, is_focused: false, visible: true };
const WINDOW_CALENDAR: AdWindow = { id: "w-200", title: "Calendar", app_name: "Calendar", pid: 600, bounds: { x: 100, y: 50, width: 900, height: 700 }, is_focused: false, visible: true };
const SLACK_PICKED: ActPicked = { app: "Slack", pid: 500, windowId: "w-100", title: "Self DM" };

type Mode = "ok" | "silent_noop" | "unsupported";

type FakeWorld = {
  /** Reshapes each read as an app draws it (a nested editor, a combobox, a cut part). */
  change?: (snapshot: AdSnapshot) => void;
  /** The refs every value write and every scroll went to. */
  writes: string[];
  clears: string[];
  /** What a box's own states read live right before a write: a list, or the read fails. */
  liveStates: string[] | "fails";
  /** Live states of the element whose ref ends so, over `liveStates`. */
  liveStatesOf: Record<string, string[]>;
  /** The time each Windows MSAA write was given, and the act's time left when it was asked. */
  msaaTimes: { ms: number; left: number }[];
  /** How long a check inside a write's turn takes on the act's clock. */
  getCost: number;
  /** What a click posted to the window's own queue does: the window's kind takes none, it presses, or it is taken and shows nothing. */
  postMode: "kind" | "took" | "silent" | "failed";
  posted: { x: number; y: number }[];
  /** Turns of the reader's line a write took, and the commands in them. */
  units: number;
  unitSteps: string[];
  /** What a box the read says nothing of answers when it is asked itself: its words, nothing (null), or it fails. */
  ownValue: "words" | "nothing" | "fails";
  asked: string[];
  /** What an add at the end of a box does (`append.ts`): it adds, it does not run, or it may have run and is not told. */
  appendMode: "added" | "not_run" | "unknown";
  /** The words each add was given. */
  appended: string[];
  scrolls: string[];
  /** Where each background wheel went. */
  wheelPoints: { x: number; y: number }[];
  /** Focusing a box fails, as on an app that refuses it. */
  failFocus: boolean | "POLICY_DENIED";
  windows: AdWindow[];
  /** macOS window order front to back, or null when it could not be read. */
  stack: number[] | null;
  passThrough?: (window: AdWindow) => boolean;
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
  /** As a browser draws it: the page in a web area, under the browser's own toolbar with its address bar (`address`) and a menu. */
  browser: boolean;
  address: string;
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
  setValueMode: Mode | "policy_denied" | "perm_denied" | "fails";
  clickMode: Mode | "unverified_but_applied";
  scrollToMode: "ok" | "unsupported";
  scrollContainerMode: "ok" | "unsupported";
  scrollbarMode: "ok" | "unsupported";
  typeMode: "ok" | "unsupported" | "partial";
  pressMode: Mode;
  msaaMode: "ok" | "no_match" | "silent_noop" | "refused";
  wheelMode: "ok" | "silent_noop";
  snapshotSeq: number;
  /** Every wait the host took, in ms. */
  naps: number[];
  releasedFolders: string[];
  pressCalls: { key: string; windowId?: string }[];
  clickCalls: string[];
  typeRefs: string[];
  msaaBounds: AdRect[];
  /** A browser tab strip whose label and place change on every read, as Aside's memory figures do. */
  noisyStrip: boolean;
  /** A chat that gets a new message on every read, as a live conversation does. */
  incoming: boolean;
  /** Words the window draws against the list's right edge, as a chat draws what the person said. */
  mine?: string;
  /** How long each read and each act child take on the act's clock, and what each child was given. */
  readCost: number;
  actCost: number;
  /** Whether Ask with a hotkey is on, and whether the operator turns it off while the act's first step runs. */
  on: boolean;
  offDuringAct: boolean;
  /** The operator turns it off as the box says its states, before the write. */
  offDuringCheck: boolean;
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
    address: "127.0.0.1:8765/index.html",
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
    naps: [],
    releasedFolders: [],
    pressCalls: [],
    clickCalls: [],
    typeRefs: [],
    msaaBounds: [],
    noisyStrip: false,
    incoming: false,
    readCost: 0,
    actCost: 0,
    on: true,
    offDuringAct: false,
    offDuringCheck: false,
    childBudgets: [],
    writes: [],
    clears: [],
    ownValue: "nothing",
    appendMode: "added",
    appended: [],
    liveStates: ["focused"],
    getCost: 0,
    postMode: "kind",
    posted: [],
    liveStatesOf: {},
    msaaTimes: [],
    units: 0,
    unitSteps: [],
    asked: [],
    scrolls: [],
    wheelPoints: [],
    failFocus: false,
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
        ...world.messages.map((text, index) => ({ role: "statictext", value: text, bounds: text === world.mine ? { x: 560, y: 60 + index * 40 - world.scrollTop, width: 140, height: 30 } : { x: 40, y: 60 + index * 40 - world.scrollTop, width: 500, height: 30 } })),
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
    if (world.browser) {
      // Its own toolbar above the page, the address bar and a menu that hands no words in it, as Chrome reads (measured in round 4).
      children.unshift({
        role: "toolbar",
        bounds: { x: 0, y: 0, width: 800, height: 30 },
        children: [
          { ref_id: `@${s}:addr`, role: "textfield", name: "Address and search bar", value: world.address, available_actions: ["SetValue", "TypeText"], bounds: { x: 0, y: 0, width: 700, height: 30 } },
          { ref_id: `@${s}:menu`, role: "combobox", name: "Chrome", available_actions: ["Click", "SetValue", "Select", "SetFocus", "TypeText", "Expand", "Collapse"], bounds: { x: 760, y: 0, width: 30, height: 30 } },
        ],
      });
    }
  }
  return { app, snapshot_id: s, complete: true, tree: { ref_id: `@${s}:root`, role: "window", name: app, bounds: { x: 0, y: 0, width: 800, height: 600 }, children } };
}

type Harness = {
  host: ActHost;
  world: FakeWorld;
  events: { name: string; fields: Record<string, unknown> }[];
  /** What the acts told the per-app notes, and the lines agents left (`../notes/`). */
  learned: EndedAct[];
  noted: [app: string, line: string][];
  /** Whether the notes' file can be written. */
  noting: { saved: boolean };
  /** Hands a request in as `hided` would, for a conversation asked over Slack's window unless it says otherwise (`picked: null`: none). */
  act: (raw: Record<string, unknown>) => Promise<ActResult>;
};

function makeHarness(overrides: Partial<FakeWorld> = {}, platform: NodeJS.Platform = "darwin", clock: { now: number } = { now: 1_000 }, marker: PressMarker | null = null): Harness {
  const world = makeWorld(overrides);
  const events: { name: string; fields: Record<string, unknown> }[] = [];
  const acting = async (ms: number) => {
    world.childBudgets.push({ at: clock.now, ms });
    clock.now += world.actCost;
    if (world.offDuringAct) world.on = false;
    if (world.shiftAfterAct && !world.shifted) world.shifted = world.shiftAfterAct;
    if (world.twinAfterAct) world.twin = true;
    if (world.listSwapAfterAct) world.listSwapped = true;
    if (world.firstNotStarted) {
      world.firstNotStarted = false;
      throw new AgentDesktopError("read", "not_started");
    }
  };
  const raw: Omit<ActReader, "actUnit"> & Pick<AgentDesktop, "actClear" | "actType"> = {
    actFolder: (seq) => `/tmp/act-${seq}`,
    releaseActFolder: (folder) => {
      world.releasedFolders.push(folder);
    },
    actFoldersHeld: () => 0,
    actListWindows: async () => world.windows,
    actSnapshot: async (windowId, _home, ms) => {
      world.childBudgets.push({ at: clock.now, ms: ms ?? Number.POSITIVE_INFINITY });
      clock.now += world.readCost;
      const snapshot = buildSnapshot(world, windowId);
      world.change?.(snapshot);
      return snapshot;
    },
    actSetValue: async (ref, value, _home, ms) => {
      await acting(ms ?? 0);
      world.writes.push(ref);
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
      if (world.setValueMode === "fails") throw new AgentDesktopError("read", "ACTION_FAILED");
      if (world.editDuringSetValue !== undefined) world.fieldValue = world.editDuringSetValue;
      if (world.pageLags && world.lagShown === undefined) world.lagShown = world.fieldValue;
      if (world.setValueMode === "ok") world.fieldValue = world.oneLineField ? value.replace(/[\r\n]/g, "") : value;
      return {};
    },
    actClear: async (ref, _home, ms) => {
      await acting(ms ?? 0);
      world.clears.push(ref);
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
      if (world.failFocus) throw new AgentDesktopError("read", world.failFocus === true ? "ACTION_NOT_SUPPORTED" : world.failFocus);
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
    actScroll: async (ref, _direction, _amount, _home, ms) => {
      world.scrolls.push(ref);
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
    actValue: async (ref) => {
      world.asked.push(ref);
      if (world.ownValue === "fails") throw new AgentDesktopError("read", "APP_UNRESPONSIVE");
      return world.ownValue === "words" ? world.fieldValue : null;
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
      } else if (/^[a-z]$/i.test(key) && world.focus === "field" && world.pressMode === "ok") {
        world.fieldValue += key;
      }
      return {};
    },
  };
  // Every write into a box goes through one turn of the reader's line, its live check first (`ActHost.written`).
  let inUnit = false;
  const outside = (what: string) => {
    if (!inUnit) throw new Error(`a write outside one turn of the reader's line: ${what}`);
  };
  const reader: ActReader = {
    ...raw,
    actSetValue: (ref, value, home, ms) => {
      if (!ref.includes(":sb")) outside(ref);
      return raw.actSetValue(ref, value, home, ms);
    },
    actPress: (key, home, options, ms) => {
      if (world.focus === "field" && /^[a-z]$|^space$|^backspace$|^delete$|^tab$/i.test(key)) outside(key);
      return raw.actPress(key, home, options, ms);
    },
    actUnit: async (_home, ms, job) => {
      world.units += 1;
      inUnit = true;
      try {
        return await job(async (args) => {
          const words = args.slice(args.indexOf("--") + 1);
          world.unitSteps.push(args[0] === "get" ? `get ${args[2]}` : args[0]!);
          switch (args[0]) {
            case "get":
              clock.now += world.getCost;
              if (world.offDuringCheck) world.on = false;
              if (args[2] === "states") {
                const own = Object.entries(world.liveStatesOf).find(([suffix]) => words[0]!.endsWith(suffix));
                if (own) return { value: own[1] };
                if (world.liveStates === "fails") throw new AgentDesktopError("read", "AMBIGUOUS_TARGET");
                return { value: world.liveStates };
              }
              world.asked.push(words[0]!);
              if (world.ownValue === "fails") throw new AgentDesktopError("read", "APP_UNRESPONSIVE");
              return { value: world.ownValue === "words" ? world.fieldValue : null };
            case "set-value":
              return raw.actSetValue(words[0]!, words[1]!, "", ms);
            case "clear":
              return raw.actClear(words[0]!, "", ms);
            case "type":
              return raw.actType(words[0]!, words[1]!, "", ms);
            case "list-windows":
              return { windows: world.windows };
            case "snapshot":
              return raw.actSnapshot(args[2]!, "", ms);
            case "click":
              return raw.actClick(words[0]!, "", ms);
            case "press":
              return raw.actPress(words[0]!, "", { windowId: args[2] }, ms);
            default:
              throw new Error(`an act verb a write does not use: ${args[0]}`);
          }
        });
      } finally {
        inUnit = false;
      }
    },
  };
  const winFallback: WinBackgroundFallback | null =
    platform === "win32"
      ? {
          setMsaaValue: async (_windowId, bounds, value, ms) => {
            world.msaaTimes.push({ ms, left: 15_000 - clock.now });
            world.msaaBounds.push(bounds);
            if (world.msaaMode === "no_match" || world.msaaMode === "refused") return world.msaaMode;
            if (world.msaaMode === "ok") world.fieldValue = value;
            return "ok";
          },
          postClick: async (_windowId, point) => {
            world.posted.push(point);
            if (world.postMode === "kind" || world.postMode === "failed") return world.postMode;
            if (world.postMode === "took") world.buttonPressed = true;
            return "sent";
          },
          postWheel: async (_windowId, point) => {
            world.wheelPoints.push(point);
            if (world.wheelMode === "ok") world.scrollTop += 90;
            return true;
          },
          stop: async () => undefined,
        }
      : null;
  const learned: EndedAct[] = [];
  const noted: [string, string][] = [];
  const noting = { saved: true };
  const host = new ActHost({
    on: () => world.on,
    platform,
    ownPid: 1,
    reader,
    stack: { read: async () => world.stack },
    winFallback,
    appender: {
      append: async (_window, _bounds, text, way) => {
        world.appended.push(text);
        if (world.appendMode === "not_run") return { outcome: "not_run", why: "kind" };
        const before = world.fieldValue.length;
        if (way === "empty" && before > 0) return { outcome: "filled", count: before };
        world.fieldValue = way === "all" ? text : world.fieldValue + text;
        return world.appendMode === "unknown" ? { outcome: "unknown", why: "write" } : { outcome: "added", before, after: world.fieldValue.length, units: text.length };
      },
      stop: async () => undefined,
    },
    displays: () => [{ x: 0, y: 0, width: 1440, height: 900 }],
    log: { event: (name, fields) => events.push({ name, fields }) },
    sleep: async (ms) => void world.naps.push(ms),
    now: () => clock.now,
    marker,
    passThrough: world.passThrough,
    notes: {
      ended: (one) => void learned.push(one),
      keep: (app, line) => (noted.push([app, line]), noting.saved),
    },
  });
  const act = (raw: Record<string, unknown>) => host.handle({ picked: SLACK_PICKED, ...raw });
  return { host, world, events, learned, noted, noting, act };
}

const ok = (result: ActResult): Extract<ActResult, { status: "ok" }> => {
  if (result.status !== "ok") throw new Error(`expected ok, got ${JSON.stringify(result).slice(0, 300)}`);
  return result;
};

const refOf = (view: ActReadView, name: string): string => view.elements.find((element) => element.name === name)!.ref;

/**
 * The message box holding `words` Hide wrote itself for `conversationId`
 * (which `type` adds after; a person's it does not), then the app as `world`
 * says, with the counters of that first write cleared.
 */
const wroteFirst = async (harness: Harness, words: string, world: Partial<FakeWorld> = {}, conversationId = "thread:1"): Promise<Harness> => {
  const read = ok(await harness.act({ conversationId, action: { kind: "read" } }));
  ok(await harness.act({ conversationId, action: { kind: "fill", ref: refOf(read.read, "Message"), text: words } }));
  harness.world.writes.length = 0;
  Object.assign(harness.world, world);
  return harness;
};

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
    expect(ok(await act({ conversationId: "thread:1", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "같은 글", replace: true } }))).toMatchObject({ via: "set_value" });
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
    expect(await act({ conversationId: "thread:1", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "", replace: true } })).toMatchObject({ status: "refused", code: "element_not_found" });
  });

  // One question, only where the operator can tell the difference: their own words being replaced.
  it("replaces words it did not write only when the operator means it, and its own without asking, in a later turn too", async () => {
    const filling = async (harness: Harness, text: string, more: Record<string, unknown> = {}, turn = 1) => {
      const view = ok(await harness.act({ conversationId: "thread:1", turn, action: { kind: "read" } })).read;
      return harness.act({ conversationId: "thread:1", turn, action: { kind: "fill", ref: refOf(view, "Message"), text, ...more } });
    };
    for (const text of ["새 글", ""]) {
      const theirs = makeHarness({ fieldValue: "사람이 쓴 글" });
      expect(await filling(theirs, text)).toMatchObject({ status: "refused", code: "replaces_text" });
      expect([theirs.world.fieldValue, theirs.world.units]).toEqual(["사람이 쓴 글", 0]);
      expect(ok(await filling(theirs, text, { replace: true })).changed).toBe(true);
    }
    // The same words again replace nothing.
    expect((await filling(makeHarness({ fieldValue: "같은 글" }), "같은 글")).status).toBe("ok");
    const own = makeHarness();
    ok(await filling(own, "초안 하나"));
    ok(await filling(own, "초안 둘", {}, 2));
    // The operator edited it meanwhile: theirs now.
    own.world.fieldValue = "초안 둘, 고침";
    expect(await filling(own, "초안 셋", {}, 3)).toMatchObject({ code: "replaces_text" });
    // Words of the operator's own that Hide was asked to write once more stay theirs, and so do old words of Hide's they put back.
    const same = makeHarness({ fieldValue: "내 글" });
    expect(await filling(same, "내 글")).toMatchObject({ status: "ok", changed: false });
    expect(await filling(same, "다른 글", {}, 2)).toMatchObject({ code: "replaces_text" });
    const back = makeHarness();
    ok(await filling(back, "첫 글"));
    ok(await filling(back, "둘째 글", {}, 2));
    back.world.fieldValue = "첫 글";
    expect(await filling(back, "셋째 글", {}, 3)).toMatchObject({ code: "replaces_text" });
    // The same words in another box of the window are not Hide's.
    const beside: Harness = makeHarness({ change: (snapshot) => void snapshot.tree.children!.push({ ref_id: "@x:memo", role: "textfield", name: "Memo", value: "같은 말", available_actions: ["SetValue", "TypeText"], bounds: { x: 20, y: 560, width: 600, height: 30 } }) });
    ok(await filling(beside, "같은 말"));
    ok(await beside.act({ conversationId: "thread:1", turn: 2, action: { kind: "read" } }));
    expect(await beside.act({ conversationId: "thread:1", turn: 2, action: { kind: "fill", ref: "@x:memo", text: "새 말" } })).toMatchObject({ code: "replaces_text" });
    // Typed into Hide's own words, and one of those changed by the operator before it was read back: theirs now; untouched, still Hide's.
    for (const [edit, code, platform] of (["darwin", "win32"] as const).flatMap((os) => [[(words: string) => words.replace("나", "너"), "refused", os], [(words: string) => words, "ok", os]] as const)) {
      const typed: Harness = makeHarness({ change: (snapshot) => {
        if (typed.world.typeRefs.length !== 1) return;
        typed.world.fieldValue = edit(typed.world.fieldValue);
        snapshot.tree.children!.flatMap((part) => part.children ?? []).find((box) => box.name === "Message")!.value = typed.world.fieldValue;
      } }, platform);
      ok(await filling(typed, "가나다"));
      ok(await typed.act({ conversationId: "thread:1", turn: 2, action: { kind: "type", text: "라" } }));
      expect((await filling(typed, "새 글", {}, 3)).status).toBe(code);
    }
    // Hide types nothing after the operator's own words, and the box stays theirs.
    const mixed = makeHarness({ fieldValue: "사람 글 " });
    expect(await mixed.act({ conversationId: "thread:1", turn: 1, action: { kind: "type", text: "덧붙임" } })).toMatchObject({ code: "replaces_text" });
    expect(await filling(mixed, "새 글")).toMatchObject({ code: "replaces_text" });
  });

  it("writes a box once more only while it holds what it held, and never after a write that may have run", async () => {
    for (const action of [{ kind: "fill", text: "새 글" }, { kind: "type", text: "새 글" }]) {
      const trying = async (world: Partial<FakeWorld>) => {
        const harness = makeHarness(world, "win32");
        const { read } = ok(await harness.act({ conversationId: "thread:1", action: { kind: "read" } }));
        const result = await harness.act({ conversationId: "thread:1", action: { ...action, ref: refOf(read, "Message") } });
        return { code: result.status === "refused" ? result.code : result.status, msaa: harness.world.msaaBounds.length, holds: harness.world.fieldValue };
      };
      // The operator wrote into the box while the first way did nothing: their words stay.
      const edited = { ownValue: "words", setValueMode: "silent_noop", typeMode: "unsupported", editDuringSetValue: "사람이 쓴 글" } as const;
      expect(await trying(edited), action.kind).toEqual({ code: "unconfirmed", msaa: 0, holds: "사람이 쓴 글" });
      // Whether the first way ran is not known: no other way goes.
      expect(await trying({ setValueMode: "fails", typeMode: "unsupported" }), action.kind).toMatchObject({ code: "unconfirmed", msaa: 0 });
      // One the app refused did nothing: the next way goes.
      expect(await trying({ setValueMode: "unsupported", typeMode: "unsupported" }), action.kind).toMatchObject({ code: "ok", msaa: 1 });
    }
  });

  it("locks the window whole once a turn wrote into more of its boxes than it keeps one by one", async () => {
    const boxes = (count: number): AdNode[] => Array.from({ length: count }, (_, n) => ({ role: "row", bounds: { x: 0, y: n * 8, width: 300, height: 8 }, children: [{ ref_id: `@x:r${n}`, role: "textfield", name: `칸 ${n}`, value: "", available_actions: ["SetValue", "TypeText"], bounds: { x: 0, y: n * 8, width: 300, height: 8 } }] }));
    const after = async (count: number) => {
      const words = new Map<string, string>();
      const harness = makeHarness({ focus: "none", clickMode: "silent_noop", change: (snapshot) => {
        const rows = boxes(count).map((row) => ({ ...row, children: row.children!.map((box) => ({ ...box, value: words.get(box.ref_id!) ?? "" })) }));
        snapshot.tree.children = [{ role: "table", bounds: { x: 0, y: 0, width: 300, height: 590 }, children: rows }, { role: "group", bounds: { x: 400, y: 0, width: 300, height: 300 }, children: [{ ref_id: "@x:far", role: "button", name: "확인", available_actions: ["Click"], bounds: { x: 400, y: 0, width: 60, height: 30 } }] }];
      } });
      for (let n = 0; n < count; n += 1) {
        ok(await harness.act({ conversationId: "thread:1", turn: 1, action: { kind: "read" } }));
        await harness.act({ conversationId: "thread:1", turn: 1, action: { kind: "fill", ref: `@x:r${n}`, text: "글" } });
      }
      ok(await harness.act({ conversationId: "thread:1", turn: 1, action: { kind: "read" } }));
      await harness.act({ conversationId: "thread:1", turn: 1, action: { kind: "click", ref: "@x:far" } });
      return harness.world.clickCalls.length;
    };
    expect([await after(16), await after(17)]).toEqual([1, 0]);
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

  it("shows where it presses only while the press runs, gone before its result is read, and only over a target in sight", async () => {
    const order: string[] = [];
    const marker = { on: true, show: (point: { x: number; y: number }) => order.push(`show ${point.x},${point.y}`), hide: () => order.push("hide") };
    const press = async (world: Partial<FakeWorld>, on = true, platform: NodeJS.Platform = "darwin") => {
      order.length = 0;
      const harness = makeHarness({ clickMode: "silent_noop", ...world }, platform, { now: 1_000 }, { ...marker, on });
      const read = ok(await harness.act({ conversationId: "thread:13", action: { kind: "read" } }));
      const reads = harness.world.snapshotSeq;
      harness.world.change = () => void order.push(`read ${harness.world.snapshotSeq - reads}`);
      await harness.act({ conversationId: "thread:13", action: { kind: "click", ref: refOf(read.read, "Emoji") } });
      return order.filter((step) => !step.startsWith("read") || order.indexOf(step) < order.indexOf("hide") + 2);
    };
    // Read before the press, the arrow, the press, gone, then the read that judges it.
    expect(await press({})).toEqual(["read 1", "show 660,520", "hide", "read 2"]);
    // Slack's window stands behind Calendar's where the button is, or the order is not known, or it is off: no arrow, the press all the same.
    expect((await press({ stack: [200, 100], windows: [{ ...WINDOW_SLACK }, { ...WINDOW_CALENDAR, bounds: { x: 600, y: 480, width: 300, height: 100 } }] })).filter((step) => step !== "hide")).not.toContain("show 660,520");
    expect((await press({ stack: null })).some((step) => step.startsWith("show"))).toBe(false);
    // Hide's own window over the button covers it as another app's does.
    const own: AdWindow = { id: "w-300", title: "Hide", app_name: "Hide", pid: 1, bounds: { x: 0, y: 0, width: 800, height: 600 }, is_focused: false, visible: true };
    expect((await press({ windows: [own, WINDOW_SLACK], stack: [300, 100] })).some((step) => step.startsWith("show"))).toBe(false);
    expect((await press({ windows: [own, WINDOW_SLACK], stack: [100, 300] })).some((step) => step.startsWith("show"))).toBe(true);
    const overlay = { ...own, id: "w-301" };
    const parked = { stack: null, passThrough: (window: AdWindow) => window.id === overlay.id };
    expect(await press({ ...parked, windows: [overlay, WINDOW_SLACK] }, true, "win32")).toContain("show 660,520");
    expect(await press({ ...parked, windows: [overlay, own, WINDOW_SLACK] }, true, "win32")).not.toContain("show 660,520");
    expect((await press({}, false)).some((step) => step.startsWith("show"))).toBe(false);
  });

  it("never presses again by itself once a press may have run, and asks the operator to look before one real click", async () => {
    for (const platform of ["darwin", "win32"] as const) {
      const late = makeHarness({ clickMode: "silent_noop", postMode: "took" }, platform);
      const read = ok(await late.act({ conversationId: "thread:13", action: { kind: "read" } }));
      expect(await late.act({ conversationId: "thread:13", action: { kind: "click", ref: refOf(read.read, "Emoji") } })).toMatchObject({ status: "needs_physical", physical: { kind: "click", mayHaveRun: true } });
      // No other background way ran: the press went once, and only the operator's allow can make it again.
      expect([late.world.clickCalls.length, late.world.posted]).toEqual([1, []]);
    }
  });

  // Measured on Windows 11 with agent-desktop 1.4.1: the reader's press on one of these is a real double click where it is in sight, and nothing where another window stands over it.
  it("never has the reader press what Windows presses with the real mouse: the window's own event goes, then the mouse is asked for", async () => {
    const press = async (entry: Partial<AdNode>, postMode: FakeWorld["postMode"], platform: "darwin" | "win32" = "win32") => {
      const harness: Harness = makeHarness({ clickMode: "silent_noop", postMode, change: (snapshot) => {
        const done = harness.world.posted.length + harness.world.clickCalls.length > 0 && postMode === "took";
        snapshot.tree.children = [{ role: "group", name: done ? "열림" : "목록", bounds: { x: 0, y: 0, width: 800, height: 600 }, children: done ? [] : [{ ref_id: "@x:entry", role: "option", name: "결과 줄", available_actions: ["Click", "ScrollTo"], bounds: { x: 20, y: 100, width: 400, height: 30 }, ...entry }] }];
      } }, platform);
      ok(await harness.act({ conversationId: "thread:13", action: { kind: "read" } }));
      const result = await harness.act({ conversationId: "thread:13", action: { kind: "click", ref: "@x:entry" } });
      return { status: result.status, mayHaveRun: result.status === "needs_physical" && result.physical.kind === "click" ? result.physical.mayHaveRun === true : undefined, reader: harness.world.clickCalls.length, posted: harness.world.posted.length };
    };
    const select = ["Click", "Select", "ScrollTo"];
    for (const entry of [{ role: "option" }, { role: "treeitem" }, { role: "row" }, { role: "row", available_actions: select }, { role: "cell" }, { role: "cell", available_actions: select }]) {
      expect(await press(entry, "took"), JSON.stringify(entry)).toEqual({ status: "ok", mayHaveRun: undefined, reader: 0, posted: 1 });
      // No window there that takes a posted click: nothing ran, so the operator is asked for the mouse with no warning.
      expect(await press(entry, "kind"), JSON.stringify(entry)).toEqual({ status: "needs_physical", mayHaveRun: false, reader: 0, posted: 1 });
      // macOS makes none of these with the mouse.
      expect(await press(entry, "took", "darwin"), JSON.stringify(entry)).toMatchObject({ status: "ok", reader: 1, posted: 0 });
    }
    // An entry the reader selects, and every other control, goes through the reader as before.
    for (const entry of [{ role: "option", available_actions: select }, { role: "treeitem", available_actions: select }, { role: "menuitem" }, { role: "tab" }, { role: "link" }, { role: "button" }]) {
      expect(await press(entry, "took"), JSON.stringify(entry)).toMatchObject({ status: "ok", reader: 1, posted: 0 });
    }
  });

  it("posts a click for a row where nothing in it takes a press of its own, else judges what it would land on", async () => {
    const box = (width: number, x = 20) => ({ x, y: 100, width, height: 30 });
    const press = async (inside: AdNode[], { draft = "", into = "메모", postMode = "took", entry = {} }: { draft?: string; into?: string; postMode?: FakeWorld["postMode"]; entry?: Partial<AdNode> } = {}) => {
      const harness: Harness = makeHarness({ focus: "none", clickMode: "silent_noop", postMode, change: (snapshot) => {
        const done = harness.world.posted.length > 0 && postMode === "took";
        const words: AdNode = { ref_id: "@x:words", role: "textfield", name: into, value: draft, available_actions: ["SetValue", "TypeText"], bounds: { x: 20, y: 20, width: 400, height: 30 } };
        snapshot.tree.children = [{ role: "dialog", name: done ? "열림" : "찾기", bounds: { x: 0, y: 0, width: 800, height: 600 }, children: done ? [] : [words, { ref_id: "@x:entry", role: "option", name: "결과 줄", available_actions: ["Click"], bounds: box(400), children: inside, ...entry }] }];
      } }, "win32");
      ok(await harness.act({ conversationId: "thread:13", action: { kind: "read" } }));
      const result = await harness.act({ conversationId: "thread:13", action: { kind: "click", ref: "@x:entry" } });
      return { answer: result.status === "refused" ? result.code : result.status, at: harness.world.posted, reader: harness.world.clickCalls.length };
    };
    const inner = (role: string, bounds: AdRect | undefined, name = "삭제"): AdNode => ({ ref_id: "@x:in", role, name, available_actions: ["Click"], ...(bounds ? { bounds } : {}) });
    const middle = { x: 220, y: 115 };
    expect((await press([])).at).toMatchObject([middle]);
    // A control in the middle: the click goes beside it.
    for (const role of ["button", "link", "checkbox"]) {
      const beside = await press([inner(role, box(100, 170))]);
      expect(beside, role).toMatchObject({ answer: "ok", reader: 0 });
      expect(beside.at[0]!.x < 170 || beside.at[0]!.x > 270, role).toBe(true);
    }
    // One that fills the row, or whose place is not known, is pressed as a person's click would.
    for (const bounds of [box(400), undefined]) {
      expect(await press([inner("button", bounds, "열기")])).toMatchObject({ answer: "ok", at: [middle] });
      // But never one that is hard to undo: no click by place makes such a step.
      expect(await press([inner("button", bounds)])).toEqual({ answer: "send_by_user", at: [], reader: 0 });
    }
    // Beside words someone wrote, a button or a group with no name may send them, wherever it is drawn: asked about first. One that says it deletes is only gone around.
    for (const bounds of [box(100, 170), box(400), undefined]) {
      for (const role of ["button", "group", "image"]) {
        expect(await press([inner(role, bounds, "")], { draft: "알림" }), role).toEqual({ answer: "needs_confirm", at: [], reader: 0 });
        // A search's words are no draft, so its results go on, whatever is drawn in them.
        expect(await press([inner(role, bounds, "")], { draft: "알림", into: "찾기" }), role).toMatchObject({ answer: "ok", reader: 0 });
        const beside = await press([inner(role, bounds)], { draft: "알림" });
        if (bounds?.width !== 100) expect(beside, role).toEqual({ answer: "send_by_user", at: [], reader: 0 });
        else expect([beside.answer, beside.at[0]!.x < 170 || beside.at[0]!.x > 270], role).toEqual(["ok", true]);
      }
      // A search's result with its link, as most are, goes on.
      expect(await press([inner("link", bounds, "알림 채널")], { draft: "알림" })).toMatchObject({ answer: "ok", reader: 0 });
    }
    expect(await press([{ role: "statictext", value: "알림 채널", bounds: box(400) }], { draft: "알림" })).toMatchObject({ answer: "ok", at: [middle] });
    // Nothing pressed yet is never answered as done because the cell already had the focus.
    for (const postMode of ["kind", "silent"] as const) {
      const cell = await press([], { postMode, entry: { role: "option", states: ["focused"], available_actions: ["Click", "SetValue", "TypeText"], value: "" } });
      expect(cell, postMode).toMatchObject({ answer: "needs_physical", reader: 0 });
    }
  });

  it("says a key that went and changed nothing may have run, and one the app refused did not", async () => {
    const press = async (pressMode: FakeWorld["pressMode"]) => {
      const harness = makeHarness({ focus: "none", pressMode, change: (snapshot) => void snapshot.tree.children!.push({ ref_id: "@x:row", role: "option", name: "줄", states: ["focused"], available_actions: ["Click"], bounds: { x: 20, y: 560, width: 300, height: 30 } }) }, "win32");
      const result = await harness.act({ conversationId: "thread:13", action: { kind: "press", key: "space" } });
      expect(result).toMatchObject({ status: "needs_physical", physical: { kind: "press", key: "space" } });
      return result.status === "needs_physical" && result.physical.kind === "press" ? result.physical.mayHaveRun === true : undefined;
    };
    expect([await press("silent_noop"), await press("unsupported")]).toEqual([true, false]);
  });

  it("goes to the window's own event only after the app refused the press, then to the real mouse only when that went nowhere", async () => {
    const press = async (postMode: FakeWorld["postMode"]) => {
      const harness = makeHarness({ clickMode: "unsupported", postMode }, "win32");
      const read = ok(await harness.act({ conversationId: "thread:13", action: { kind: "read" } }));
      const result = await harness.act({ conversationId: "thread:13", action: { kind: "click", ref: refOf(read.read, "Emoji") } });
      return { result, posted: harness.world.posted.length, pressed: harness.world.buttonPressed };
    };
    expect(await press("took")).toMatchObject({ result: { status: "ok", via: "window_event" }, posted: 1, pressed: true });
    // Taken and nothing seen: it may have run, so the operator is told so before any real click.
    expect(await press("silent")).toMatchObject({ result: { status: "needs_physical", physical: { mayHaveRun: true } }, posted: 1 });
    // The helper failed or timed out, so whether the click was posted is not known: told so too.
    expect(await press("failed")).toMatchObject({ result: { status: "needs_physical", physical: { mayHaveRun: true } }, posted: 1 });
    // A window of a kind not known to take one gets nothing, and the real mouse is asked for.
    expect(await press("kind")).toMatchObject({ result: { status: "needs_physical", physical: { kind: "click" } }, posted: 1, pressed: false });
    // The read after the refused press stopped short: what stands over the place may be left out of it, so no click is posted there.
    const short: Harness = makeHarness({ clickMode: "unsupported", postMode: "took", change: (snapshot) => {
      if (short.world.clickCalls.length === 0) return;
      Object.assign(snapshot, { complete: false, tree: { ...snapshot.tree, children: [snapshot.tree.children!.at(-1)!] } });
    } }, "win32");
    const shown = ok(await short.act({ conversationId: "thread:13", action: { kind: "read" } }));
    expect(await short.act({ conversationId: "thread:13", action: { kind: "click", ref: refOf(shown.read, "Emoji") } })).toMatchObject({ status: "needs_physical" });
    expect(short.world.posted).toEqual([]);
    // macOS has no such way yet: the real mouse comes next.
    const mac = makeHarness({ clickMode: "unsupported" });
    const read = ok(await mac.act({ conversationId: "thread:13", action: { kind: "read" } }));
    expect(await mac.act({ conversationId: "thread:13", action: { kind: "click", ref: refOf(read.read, "Emoji") } })).toMatchObject({ status: "needs_physical" });
  });

  it("posts a click only to a window kind the table passed, at the point in that window's own coordinates", () => {
    const script = Buffer.from(powershellArgs(clickCommand("42", { x: 10.4, y: 20.6 })).at(-1)!, "base64").toString("utf16le");
    expect(script).toContain("} 42 10 21");
    expect(script).toContain("$taken = ($kind -eq 'Button') -or ($kind -eq 'Chrome_RenderWidgetHostHWND')");
    expect(script.indexOf("if (-not $taken)")).toBeLessThan(script.indexOf("PostMessage($here, 0x0201"));
    expect(() => clickCommand("4; rm", { x: 0, y: 0 })).toThrow();
  });

  it("does not count a change elsewhere in the window as a press: a browser's tab strip or a new chat message", async () => {
    for (const noise of [{ noisyStrip: true }, { incoming: true }]) {
      const { act, world } = makeHarness({ ...noise, clickMode: "silent_noop" });
      const read = ok(await act({ conversationId: "thread:13", action: { kind: "read" } }));
      const result = await act({ conversationId: "thread:13", action: { kind: "click", ref: refOf(read.read, "Emoji") } });
      // The press went and nothing it reaches changed: it may still take effect, so the operator looks before any real click.
      expect(result, JSON.stringify(noise)).toMatchObject({ status: "needs_physical", physical: { mayHaveRun: true } });
      expect(world.buttonPressed).toBe(false);
    }
  });

  it("writes up to the box, and leaves a send in every form to the operator's yes: the send control, Return, Space on it", async () => {
    const { act, world, events } = makeHarness({ fieldValue: "" });
    const read = ok(await act({ conversationId: "thread:9", threadId: 9, action: { kind: "read" } }));
    expect(ok(await act({ conversationId: "thread:9", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "비밀 메시지" } }))).toMatchObject({ via: "set_value" });
    const fresh = ok(await act({ conversationId: "thread:9", action: { kind: "read" } }));
    expect(await act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(fresh.read, "Send") } })).toMatchObject({ status: "needs_confirm" });
    expect(await act({ conversationId: "thread:9", action: { kind: "press", key: "Return" } })).toMatchObject({ status: "needs_confirm" });
    world.focus = "send";
    expect(await act({ conversationId: "thread:9", action: { kind: "press", key: "space" } })).toMatchObject({ status: "needs_confirm" });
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

  it("presses no control whose name or description speaks of sending, by a click or by Space, before the operator's yes", async () => {
    for (const label of [{ sendName: "Send (Enter)" }, { sendName: "메시지 전송" }, { sendName: "↑", sendDescription: "Send message" }]) {
      const { act, world } = makeHarness({ fieldValue: "초안", ...label });
      const read = ok(await act({ conversationId: "thread:4", action: { kind: "read" } }));
      const send = read.read.elements.find((element) => element.role === "button" && element.name !== "Emoji")!.ref;
      expect(await act({ conversationId: "thread:4", action: { kind: "click", ref: send } }), JSON.stringify(label)).toMatchObject({ status: "needs_confirm" });
      // Space goes to the focused control: with the send control focused it is a send, whatever ref names.
      world.focus = "send";
      expect(await act({ conversationId: "thread:4", action: { kind: "press", key: "space" } }), JSON.stringify(label)).toMatchObject({ status: "needs_confirm" });
      const fresh = ok(await act({ conversationId: "thread:4", action: { kind: "read" } }));
      expect(await act({ conversationId: "thread:4", action: { kind: "press", key: "space", ref: refOf(fresh.read, "Emoji") } }), JSON.stringify(label)).toMatchObject({ status: "refused", code: "not_focused" });
      expect(world.clickCalls).toEqual([]);
      expect(world.pressCalls).toEqual([]);
      expect(world.messages).toEqual(["hello"]);
    }
  });

  it("asks before anything unlabelled is pressed while a draft Hide wrote waits in its box: a send button, Space on it, until the operator's next message with the box emptied", async () => {
    const { act, world } = makeHarness({ sendName: "↑" });
    const turn = { conversationId: "thread:9", turn: 1 };
    const read = ok(await act({ ...turn, action: { kind: "read" } }));
    ok(await act({ ...turn, action: { kind: "fill", ref: refOf(read.read, "Message"), text: "초안" } }));
    const fresh = ok(await act({ ...turn, action: { kind: "read" } }));
    expect(await act({ ...turn, action: { kind: "click", ref: refOf(fresh.read, "↑") } })).toMatchObject({ status: "needs_confirm" });
    world.focus = "send";
    expect(await act({ ...turn, action: { kind: "press", key: "space" } })).toMatchObject({ status: "needs_confirm" });
    expect(world.clickCalls).toEqual([]);
    expect(world.pressCalls).toEqual([]);
    expect(world.messages).toEqual(["hello"]);
    // The operator sent it themselves: the same turn still asks there, whatever the box reads, and their next message frees the window.
    world.fieldValue = "";
    const same = ok(await act({ ...turn, action: { kind: "read" } }));
    expect(await act({ ...turn, action: { kind: "click", ref: refOf(same.read, "↑") } })).toMatchObject({ status: "needs_confirm" });
    const next = { conversationId: "thread:9", turn: 2 };
    const after = ok(await act({ ...next, action: { kind: "read" } }));
    world.sendMovesFocusOnly = true;
    world.focus = "field";
    expect(ok(await act({ ...next, action: { kind: "click", ref: refOf(after.read, "↑") } }))).toMatchObject({ via: "ax_press" });
  });

  it("asks before an unlabelled button is pressed beside a box that holds text now, whoever wrote it and however it got there, or whose box cannot be read", async () => {
    // The operator's own draft, never written by Hide.
    const own = makeHarness({ sendName: "↑", fieldValue: "사용자 초안" });
    const r1 = ok(await own.act({ conversationId: "thread:9", action: { kind: "read" } }));
    expect(await own.act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(r1.read, "↑") } })).toMatchObject({ status: "needs_confirm" });
    // Hide's write whose read after did not fit in the time: the box holds it all the same.
    const clock = { now: 0 };
    const late = makeHarness({ sendName: "↑", actCost: 11_900 }, "darwin", clock);
    const r2 = ok(await late.act({ conversationId: "thread:9", action: { kind: "read" } }));
    clock.now = 0;
    expect(await late.act({ conversationId: "thread:9", action: { kind: "fill", ref: refOf(r2.read, "Message"), text: "초안" } })).toMatchObject({ code: "unconfirmed" });
    late.world.actCost = 0;
    clock.now = 100_000;
    const r3 = ok(await late.act({ conversationId: "thread:9", action: { kind: "read" } }));
    expect(await late.act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(r3.read, "↑") } })).toMatchObject({ status: "needs_confirm" });
    // Hide's write, then the composer row moved.
    const moved = makeHarness({ sendName: "↑", shiftAfterAct: 200 });
    const r4 = ok(await moved.act({ conversationId: "thread:9", action: { kind: "read" } }));
    // The box moved away during the write, so Hide cannot tell it is the same box: the write's answer is a refusal, and the box holds the text.
    await moved.act({ conversationId: "thread:9", action: { kind: "fill", ref: refOf(r4.read, "Message"), text: "초안" } });
    expect(moved.world.fieldValue).toBe("초안");
    const r5 = ok(await moved.act({ conversationId: "thread:9", action: { kind: "read" } }));
    // Its send button moved out of the window with it: nothing is pressed there either way.
    expect(await moved.act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(r5.read, "↑") } })).toMatchObject({ status: "refused" });
    // A box whose value cannot be read.
    const unread = makeHarness({ sendName: "↑", fieldUnread: true });
    const r6 = ok(await unread.act({ conversationId: "thread:9", action: { kind: "read" } }));
    expect(await unread.act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(r6.read, "↑") } })).toMatchObject({ status: "needs_confirm" });
    for (const harness of [own, late, moved, unread]) expect(harness.world.clickCalls).toEqual([]);
  });

  it("takes a box the read cut at its depth limit for an unread one: nothing is pressed", async () => {
    const { act, world } = makeHarness({ sendName: "↑", fieldCut: true, fieldValue: "숨은 초안" });
    const read = ok(await act({ conversationId: "thread:9", action: { kind: "read" } }));
    expect(await act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(read.read, "↑") } })).toMatchObject({ status: "needs_confirm" });
    expect(world.clickCalls).toEqual([]);
  });

  it("reads a box's words as a bundle does, and takes a box with no value and no words for an unread one", async () => {
    for (const shape of [{ fieldWordsInName: true, fieldValue: "이름에 든 초안" }, { fieldEmptyGroup: true }, { fieldNewlineWordsInName: true, fieldValue: "줄바꿈 뒤 초안" }]) {
      const { act, world } = makeHarness({ sendName: "↑", ...shape });
      const read = ok(await act({ conversationId: "thread:9", action: { kind: "read" } }));
      expect(await act({ conversationId: "thread:9", action: { kind: "click", ref: refOf(read.read, "↑") } }), JSON.stringify(shape)).toMatchObject({ status: "needs_confirm" });
      expect(world.clickCalls).toEqual([]);
    }
  });

  it("builds a write over the whole box on its runs joined as written, spaces kept", async () => {
    const { act, world } = makeHarness({ fieldRuns: true, fieldValue: "앞 뒤", typeMode: "unsupported" });
    const read = ok(await act({ conversationId: "thread:11", action: { kind: "read" } }));
    expect(ok(await act({ conversationId: "thread:11", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "!", append: true } }))).toMatchObject({ via: "set_value" });
    expect(world.fieldValue).toBe("앞 뒤!");
  });

  it("reads a page's box again after focusing it when the write does not show yet, so the write is confirmed and its draft makes a send ask", async () => {
    const { act, world } = makeHarness({ sendName: "↑", browser: true, pageLags: true, focus: "none" });
    const read = ok(await act({ conversationId: "thread:11", action: { kind: "read" } }));
    expect(ok(await act({ conversationId: "thread:11", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "초안" } }))).toMatchObject({ via: "set_value", changed: true });
    expect(world.focusCalls).toHaveLength(1);
    const again = ok(await act({ conversationId: "thread:11", action: { kind: "read" } }));
    expect(await act({ conversationId: "thread:11", action: { kind: "click", ref: refOf(again.read, "↑") } })).toMatchObject({ status: "needs_confirm" });
    const native = makeHarness({ pageLags: true, setValueMode: "silent_noop", focus: "none" });
    const plain = ok(await native.act({ conversationId: "thread:11", action: { kind: "read" } }));
    await native.act({ conversationId: "thread:11", action: { kind: "fill", ref: refOf(plain.read, "Message"), text: "초안" } });
    expect(native.world.focusCalls).toEqual([]);
  });

  it("presses in a browser's page whatever its own bars hold, and asks beside a draft of the page's box", async () => {
    const empty = makeHarness({ browser: true, fieldUnread: true });
    const read = ok(await empty.act({ conversationId: "thread:11", action: { kind: "read" } }));
    expect(ok(await empty.act({ conversationId: "thread:11", action: { kind: "click", ref: refOf(read.read, "Emoji") } }))).toMatchObject({ status: "ok" });
    const drafted = makeHarness({ sendName: "↑", browser: true, fieldValue: "페이지 칸의 초안" });
    const again = ok(await drafted.act({ conversationId: "thread:11", action: { kind: "read" } }));
    expect(await drafted.act({ conversationId: "thread:11", action: { kind: "click", ref: refOf(again.read, "↑") } })).toMatchObject({ status: "needs_confirm" });
    expect(drafted.world.clickCalls).toEqual([]);
    // Words someone is typing into the address bar are the browser's own: a press in the page sends none of them.
    const typing = makeHarness({ browser: true, address: "hide 단축키" });
    const bar = ok(await typing.act({ conversationId: "thread:11", action: { kind: "read" } }));
    expect(await typing.act({ conversationId: "thread:11", action: { kind: "click", ref: refOf(bar.read, "Emoji") } })).toMatchObject({ status: "ok" });
    const local = makeHarness({ browser: true, address: "localhost:5173/app" });
    const served = ok(await local.act({ conversationId: "thread:11", action: { kind: "read" } }));
    expect(ok(await local.act({ conversationId: "thread:11", action: { kind: "click", ref: refOf(served.read, "Emoji") } }))).toMatchObject({ status: "ok" });
  });

  // As Windows' Aside reads (measured at 150%): an empty document where the page stands, a pixel taller, ahead of it, others of no size, and an address bar of no size.
  it("takes an empty document handed where the page stands for no second page: a press goes through, beside a draft in the page or a write it asks", async () => {
    const none = { x: 0, y: 0, width: 0, height: 0 };
    const aside = (inShell: AdNode[] = []) => (snapshot: AdSnapshot) => {
      const [bar, page] = snapshot.tree.children!;
      bar!.children![0]!.bounds = none;
      Object.assign(page!, { role: "document", value: "http://127.0.0.1:8765/index.html" });
      const empty = (bounds: AdRect, inside: AdNode[]): AdNode => ({ role: "document", available_actions: ["ScrollTo"], bounds, children: [{ role: "group", available_actions: ["ScrollTo"], bounds, children: inside }] });
      snapshot.tree.children!.splice(1, 0, empty({ ...page!.bounds!, height: page!.bounds!.height + 1 }, inShell));
      snapshot.tree.children!.push(...Array.from({ length: 4 }, () => empty(none, [])));
    };
    const pressing = async (world: Partial<FakeWorld>, first?: (harness: Harness) => Promise<void>) => {
      const harness = makeHarness({ sendName: "↑", sendMovesFocusOnly: true, browser: true, ...world }, "win32");
      await first?.(harness);
      const read = ok(await harness.act({ conversationId: "thread:11", action: { kind: "read" } }));
      const result = await harness.act({ conversationId: "thread:11", action: { kind: "click", ref: refOf(read.read, "↑") } });
      return [result.status === "refused" ? result.code : result.status, harness.world.clickCalls.length];
    };
    expect(await pressing({ change: aside() })).toEqual(["ok", 1]);
    expect(await pressing({ change: aside(), fieldValue: "페이지 칸의 초안" })).toEqual(["needs_confirm", 0]);
    // What another document holds, a draft or a part read in part, is no part of the page pressed in.
    const box: AdNode = { role: "textfield", value: "다른 문서의 글", available_actions: ["SetValue"], bounds: { x: 20, y: 500, width: 100, height: 20 } };
    for (const held of [box, { role: "group", subtree_truncated: true }] as AdNode[]) {
      expect(await pressing({ change: aside([held]) }), JSON.stringify(held)).toEqual(["ok", 1]);
    }
    const wrote = async (harness: Harness) => {
      const read = ok(await harness.act({ conversationId: "thread:11", action: { kind: "read" } }));
      ok(await harness.act({ conversationId: "thread:11", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "시험" } }));
      harness.world.fieldValue = "";
    };
    expect(await pressing({ change: aside() }, wrote)).toEqual(["needs_confirm", 0]);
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
    const read = ok(await act({ conversationId: "thread:11", action: { kind: "read" } }));
    expect(await act({ conversationId: "thread:11", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "뒤", append: true } })).toMatchObject({ status: "refused", code: "unconfirmed" });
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
    // The read now shows the operator's words, which Hide types nothing after.
    const typed = await act({ conversationId: "thread:11", action: { kind: "type", text: "!" } });
    expect(typed).toMatchObject({ status: "refused", code: "replaces_text" });
    expect((typed as { message: string }).message).toContain("typed by the operator meanwhile");
    expect([world.typeRefs, world.fieldValue]).toEqual([[], "typed by the operator meanwhile"]);
  });

  it("never writes over a field that changed while typing", async () => {
    const { act, world } = makeHarness({ typeMode: "partial" });
    expect(await act({ conversationId: "thread:11", action: { kind: "type", text: "뒤에 붙일 글" } })).toMatchObject({ status: "refused", code: "unconfirmed" });
    expect(world.fieldValue).toBe("뒤");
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

  // What a press reaches decides it, never the window as a whole. Calendar as macOS reads it (measured): a toolbar with
  // its add button and a search box that holds only its magnifier, a sidebar whose calendars are each a box in a row.
  describe.each(["darwin", "win32"] as const)("judging a press by what it reaches (%s)", (platform) => {
    const at = (x: number, y: number, width = 120, height = 18): AdRect => ({ x, y, width, height });
    const nameBox = (row: number, more: Partial<AdNode> = {}): AdNode => ({ ref_id: `@x:name${row}`, role: "textfield", name: `Calendar ${row}`, value: `달력 ${row}`, available_actions: ["Click", "SetValue", "SetFocus"], bounds: at(40, 60 + row * 20), ...more });
    const row = (n: number, box: Partial<AdNode> = {}): AdNode => ({ role: "treeitem", bounds: at(10, 60 + n * 20, 180), children: [{ role: "cell", bounds: at(10, 60 + n * 20, 180), children: [{ ref_id: `@x:check${n}`, role: "checkbox", name: `Show ${n}`, available_actions: ["Click"], bounds: at(12, 60 + n * 20, 16) }, nameBox(n, box)] }] });
    const search = (more: Partial<AdNode> = {}): AdNode => ({ ref_id: "@x:find", role: "textfield", name: "Search", available_actions: ["SetValue", "TypeText"], bounds: at(500, 5, 200, 22), children: [{ role: "button", name: "Search", bounds: at(500, 5, 20, 22) }], ...more });
    const calendar = (parts: { search?: Partial<AdNode>; rows?: Partial<AdNode>[]; extra?: AdNode[]; addName?: string } = {}): AdNode[] => [
      { role: "toolbar", bounds: at(0, 0, 800, 30), children: [{ ref_id: "@x:add", role: "button", name: parts.addName ?? "", description: parts.addName === undefined ? "Add" : "", available_actions: ["Click"], bounds: at(300, 5, 24, 22) }, search(parts.search)] },
      { role: "group", bounds: at(0, 30, 800, 570), children: [{ role: "outline", name: "Calendars", bounds: at(0, 40, 200, 500), children: (parts.rows ?? [{}, {}]).map((box, n) => row(n, box)) }, { role: "grid", name: "Month", bounds: at(210, 40, 580, 540), children: [{ ref_id: "@x:day", role: "button", name: "15", available_actions: ["Click"], bounds: at(220, 60, 60, 60) }] }] },
      ...(parts.extra ?? []),
    ];
    const pressing = async (world: Partial<FakeWorld>, children: AdNode[], ref: string, action: "click" | string = "click") => {
      const harness = makeHarness({ focus: "none", clickMode: "silent_noop", ...world, change: (snapshot) => void (snapshot.tree.children = structuredClone(children)) }, platform);
      ok(await harness.act({ conversationId: "thread:12", action: { kind: "read" } }));
      const result = await harness.act({ conversationId: "thread:12", action: action === "click" ? { kind: "click", ref } : { kind: "press", key: action } });
      // A press that went with nothing seen of it (`unconfirmed`) was pressed all the same.
      return { code: result.status === "needs_confirm" ? "asks" : result.status === "refused" && result.code !== "unconfirmed" ? result.code : "pressed", asked: harness.world.asked.length, presses: harness.world.clickCalls.length + harness.world.pressCalls.length };
    };

    it("presses Calendar's add button beside a calendar's name and a search, and asks for one with no name only beside words that are no search", async () => {
      // What is looked up is sent to no one: the search box is not even asked, whatever it holds.
      for (const search of [{}, { value: "회의" }]) expect(await pressing({ ownValue: "words", fieldValue: "회의" }, calendar({ search }), "@x:add")).toEqual({ code: "pressed", asked: 0, presses: 1 });
      // An unnamed button beside a box that is no search: one that says nothing of its words is asked once, and words in it, or no answer, are asked about.
      const note = { name: "Note", description: "" };
      expect(await pressing({ ownValue: "words", fieldValue: "" }, calendar({ search: note, addName: "" }), "@x:add")).toEqual({ code: "pressed", asked: 1, presses: 1 });
      expect(await pressing({ ownValue: "words", fieldValue: "회의" }, calendar({ search: note, addName: "" }), "@x:add")).toMatchObject({ code: "asks", presses: 0 });
      expect(await pressing({ ownValue: "fails" }, calendar({ search: note, addName: "" }), "@x:add")).toMatchObject({ code: "asks", presses: 0 });
      // The month's day sits apart from the toolbar's box: it is pressed whatever the box holds.
      expect(await pressing({}, calendar({ search: { value: "회의" } }), "@x:day")).toMatchObject({ code: "pressed", presses: 1 });
    });

    it("presses a row with no name by its words, though wrappers with no name stand at the same place", async () => {
      // A list's entry with the part a click lands on inside it, and a page's plain row, each inside a wrapper of its own size.
      const row = (n: number, entry: boolean): AdNode => {
        const part: AdNode = { ref_id: `@x:row${n}`, role: "group", available_actions: ["Click"], bounds: at(20, 100 + n * 30, 300, 24), children: [{ role: "statictext", value: `# 항목 ${n}`, bounds: at(30, 104 + n * 30, 80, 16) }] };
        const held: AdNode = entry ? { ref_id: `@x:entry${n}`, role: "treeitem", name: `항목 ${n}`, available_actions: ["Select"], bounds: part.bounds, children: [part] } : part;
        return { role: "group", bounds: part.bounds, children: [held] };
      };
      const page: AdNode = { role: "webarea", bounds: at(0, 30, 800, 570), children: [{ role: "group", bounds: at(0, 90, 800, 300), children: [{ role: "outline", bounds: at(0, 90, 400, 100), children: [row(0, true), row(1, true)] }, row(2, false), row(3, false)] }] };
      for (const n of [0, 1, 2, 3]) expect(await pressing({}, [page], `@x:row${n}`), `row ${n}`).toEqual({ code: "pressed", asked: 0, presses: 1 });
    });

    it("presses ten links of a page beside a search box that still holds its words, asking nothing", async () => {
      const links = Array.from({ length: 10 }, (_, n): AdNode => ({ ref_id: `@x:link${n}`, role: "link", name: `결과 ${n + 1}`, available_actions: ["Click"], bounds: at(20, 100 + n * 30, 400, 24) }));
      const page: AdNode = { role: "webarea", bounds: at(0, 30, 800, 570), children: [{ role: "group", bounds: at(0, 30, 800, 60), children: [{ ref_id: "@x:q", role: "textfield", name: "Search", value: "단축키 묻기", available_actions: ["SetValue", "TypeText"], bounds: at(20, 40, 400, 24) }, { role: "button", name: "", available_actions: ["Click"], bounds: at(430, 40, 30, 24) }] }, { role: "list", bounds: at(0, 90, 800, 500), children: links.map((link) => ({ role: "listitem", bounds: link.bounds, children: [link] })) }] };
      const answers = [];
      for (let n = 0; n < 10; n += 1) answers.push(await pressing({}, [page], `@x:link${n}`));
      expect(answers).toEqual(Array.from({ length: 10 }, () => ({ code: "pressed", asked: 0, presses: 1 })));
    });

    it("keeps a box in a row to that row: what is pressed in another row or outside the list is apart, what is in its row is not", async () => {
      // The other row's own box is empty: what is in a row reaches that row's box too.
      const editing = calendar({ rows: [{ states: ["focused"], value: "고치는 중" }, { value: "" }] });
      // A drawn button with no name in each row: what is pressed there is not told.
      for (const n of [0, 1]) Object.assign(editing[1]!.children![0]!.children![n]!.children![0]!.children![0]!, { role: "button", name: "" });
      expect(await pressing({ ownValue: "words", fieldValue: "" }, editing, "@x:check1")).toMatchObject({ code: "pressed" });
      expect(await pressing({ ownValue: "words", fieldValue: "" }, editing, "@x:check0")).toMatchObject({ code: "asks", presses: 0 });
      // A row is selected by a press on it, or on its cell, whatever its name box holds.
      const named = calendar({ search: { value: "" } });
      const cellOf = (children: AdNode[]) => children[1]!.children![0]!.children![0]!.children![0]!;
      Object.assign(cellOf(named), { ref_id: "@x:cell0", name: "달력 0", available_actions: ["Click"] });
      expect(await pressing({}, named, "@x:cell0")).toMatchObject({ code: "pressed" });
      named[1]!.children![0]!.ref_id = "@x:list";
      named[1]!.children![0]!.available_actions = ["Click"];
      expect(await pressing({}, named, "@x:list")).toMatchObject({ code: "pressed" });
    });

    it("keeps a box in a form or a dialog to it: what is pressed outside is apart, its own buttons are not", async () => {
      const form: AdNode = { role: "form", bounds: at(210, 300, 300, 100), children: [{ ref_id: "@x:q", role: "textfield", name: "Query", value: "검색어", available_actions: ["SetValue"], bounds: at(220, 310, 200, 22) }, { ref_id: "@x:go", role: "button", name: "", available_actions: ["Click"], bounds: at(430, 310, 40, 22) }] };
      for (const region of ["form", "search", "dialog", "sheet", "popover"]) {
        const children = calendar({ search: { value: "" }, extra: [{ ...form, role: region }] });
        expect(await pressing({}, children, "@x:day"), region).toMatchObject({ code: "pressed" });
        // Looking something up sends nothing; the same unnamed button in any other part may.
        expect(await pressing({}, children, "@x:go"), region).toMatchObject(region === "search" ? { code: "pressed" } : { code: "asks", presses: 0 });
      }
    });

    it("goes from words just written in a dialog's search to the result in it, and to a button beside them, with no question", async () => {
      const finder = (words: string, part: string, choice: string): AdNode => ({ role: part, bounds: at(100, 50, 600, 500), children: [
        // What a finder shows moves its box once it has results.
        { ref_id: "@x:find", role: "textfield", name: "찾기", value: words, available_actions: ["SetValue", "TypeText"], bounds: at(120, words ? 60 : 250, 500, 30) },
        { role: "listbox", bounds: at(120, 100, 560, 400), children_count: 40, children: ["알림", "일반"].map((name, n) => ({ ref_id: `@x:hit${n}`, role: choice, name, available_actions: ["Click"], bounds: at(120, 100 + n * 30, 560, 30) })) },
        { ref_id: "@x:apply", role: "button", name: "적용", available_actions: ["Click"], bounds: at(640, 60, 50, 30) },
        { ref_id: "@x:drawn", role: "group", name: "적용", available_actions: ["Click"], bounds: at(640, 510, 50, 30) },
      ] });
      const finding = async (ref: string, part = "dialog", choice = "option") => {
        const presses = () => harness.world.clickCalls.length + harness.world.posted.length;
        const harness: Harness = makeHarness({ focus: "none", clickMode: "silent_noop", postMode: "took", change: (snapshot) => {
          // The result pressed, the finder goes and what it named stands in its place.
          snapshot.tree.children = presses() > 0 ? [{ role: "group", name: "알림", bounds: at(0, 0, 800, 600) }] : [finder(harness.world.writes.length > 0 ? "알림" : "", part, choice)];
        } }, platform);
        ok(await harness.act({ conversationId: "thread:12", turn: 1, action: { kind: "read" } }));
        await harness.act({ conversationId: "thread:12", turn: 1, action: { kind: "fill", ref: "@x:find", text: "알림" } });
        ok(await harness.act({ conversationId: "thread:12", turn: 1, action: { kind: "read" } }));
        const result = await harness.act({ conversationId: "thread:12", turn: 1, action: { kind: "click", ref } });
        return [result.status === "refused" ? result.code : result.status, presses()];
      };
      // macOS reads a page's focusable list entry as a group, and some drawn ones as a kind of no name.
      for (const choice of ["option", "row", "listitem", "treeitem", "link", "tab", "menuitem", "group", "unknown"]) expect(await finding("@x:hit0", "dialog", choice), choice).toEqual(["ok", 1]);
      for (const part of ["form", "search", "popover", "group"]) expect(await finding("@x:hit0", part), part).toEqual(["ok", 1]);
      // Words to find something are sent to no one, so a button beside them is pressed too.
      for (const part of ["dialog", "form", "search"]) for (const ref of ["@x:apply", "@x:drawn"]) expect(await finding(ref, part), `${part} ${ref}`).toEqual(["ok", 1]);
    });

    it("takes no list or table for a box, whatever it says it takes: its entries and the buttons beside it are pressed", async () => {
      // As a web listbox and a grid read on Windows (measured): they take a value and typed text, and hold none.
      for (const [list, entry] of [["listbox", "option"], ["grid", "cell"]] as const) {
        const page: AdNode = { role: "document", bounds: at(0, 0, 800, 600), children: [{ ref_id: "@x:list", role: list, name: "결과", available_actions: ["Select", "SetValue", "TypeText", "ScrollTo"], bounds: at(0, 50, 600, 200), children: [{ ref_id: "@x:one", role: entry, name: "하나", available_actions: ["Click", "Select", "ScrollTo"], bounds: at(0, 50, 600, 30) }] }, { ref_id: "@x:more", role: "button", name: "더 보기", available_actions: ["Click"], bounds: at(0, 300, 100, 30) }] };
        for (const ref of ["@x:one", "@x:more"]) expect(await pressing({}, [page], ref), `${list} ${ref}`).toMatchObject({ code: "pressed" });
        // One that gives words of its own may hold what someone wrote, which a button with no name may send.
        page.children![1]!.name = "";
        expect(await pressing({}, [{ ...page, role: "form" }], "@x:more"), list).toMatchObject({ code: "pressed" });
        page.children![0]!.value = "쓰던 글";
        expect(await pressing({}, [{ ...page, role: "form" }], "@x:more"), `${list} with words`).toMatchObject({ code: "asks", presses: 0 });
      }
    });

    it("presses a named link inside the box a draft is in, and asks for one with no name", async () => {
      const box: AdNode = { ref_id: "@x:q", role: "textfield", name: "Message", value: "초안 링크", available_actions: ["SetValue", "TypeText"], bounds: at(20, 500, 600, 40), children: [{ ref_id: "@x:in", role: "link", name: "링크", available_actions: ["Click"], bounds: at(60, 505, 60, 20) }] };
      expect(await pressing({}, [box], "@x:in")).toMatchObject({ code: "pressed" });
      box.children![0]!.name = "";
      expect(await pressing({}, [box], "@x:in")).toMatchObject({ code: "asks", presses: 0 });
    });

    it("takes a control with no name or description beside a box it shares only the window with as one that may send it", async () => {
      const loose: AdNode = { ref_id: "@x:note", role: "textfield", name: "Note", value: "초안", available_actions: ["SetValue"], bounds: at(220, 500, 200, 22) };
      expect(await pressing({}, calendar({ search: { value: "" }, extra: [loose] }), "@x:add")).toMatchObject({ code: "pressed" });
      expect(await pressing({}, calendar({ search: { value: "" }, addName: "", extra: [loose] }), "@x:add")).toMatchObject({ code: "asks", presses: 0 });
    });

    it("presses in a Windows window whose title bar reads as a box with words", async () => {
      const titleBar: AdNode = { role: "group", value: "ACT forms", available_actions: ["SetValue", "TypeText", "SetFocus"], bounds: at(0, 0, 800, 30), children: [{ role: "button", name: "닫기", available_actions: ["Click"], bounds: at(770, 0, 30, 30) }] };
      expect(await pressing({}, [titleBar, ...calendar({ search: { value: "" } }).slice(1)], "@x:day")).toMatchObject({ code: "pressed" });
    });

    it("presses a shortcut once even beside a draft", async () => {
      const focused = calendar({ search: { value: "" }, rows: [{ value: "초안" }, {}] });
      (focused[1]!.children![1]!.children![0]! as AdNode).states = ["focused"];
      expect(await pressing({}, focused, "", "escape")).toMatchObject({ code: "pressed" });
      for (const key of ["cmd+comma", "cmd+n"]) expect(await pressing({}, focused, "", key), key).toMatchObject({ code: "pressed", presses: 1 });
    });

    it("reads once more when the read right before a press stopped short, and presses on what the whole one shows", async () => {
      const harness = makeHarness({ focus: "none", clickMode: "silent_noop", change: (snapshot) => void Object.assign(snapshot, { tree: { ...snapshot.tree, children: calendar({ search: { value: "" } }) }, complete: harness.world.snapshotSeq !== 2 }) }, platform);
      ok(await harness.act({ conversationId: "thread:12", action: { kind: "read" } }));
      await harness.act({ conversationId: "thread:12", action: { kind: "click", ref: "@x:day" } });
      expect(harness.world.clickCalls).toEqual(["@x:day"]);
    });

    it("asks, while the read stopped short, for a press whose name does not say what it does", async () => {
      const harness = makeHarness({ focus: "none", clickMode: "silent_noop", change: (snapshot) => void Object.assign(snapshot, { tree: { ...snapshot.tree, children: calendar({ search: { value: "" }, addName: "" }) }, complete: harness.world.snapshotSeq === 1 }) }, platform);
      ok(await harness.act({ conversationId: "thread:12", action: { kind: "read" } }));
      expect(await harness.act({ conversationId: "thread:12", action: { kind: "click", ref: "@x:add" } })).toMatchObject({ status: "needs_confirm", confirm: { whole: false } });
      // Read twice: once more after the first stopped short.
      expect(harness.world.snapshotSeq).toBe(3);
      expect(harness.world.clickCalls).toEqual([]);
    });

    it("never picks a box for a message from several none has the keyboard in: names each, and asks only as one card can", async () => {
      const asking = async (names: (string | undefined)[]) => {
        const boxes = names.map((name, n): AdNode => ({ ref_id: `@x:box${n}`, role: "textfield", ...(name === undefined ? {} : { name }), value: "", available_actions: ["SetValue", "TypeText"], bounds: at(220, 60 + n * 24, 200) }));
        const harness = makeHarness({ composerGone: true, focus: "none", change: (snapshot) => void snapshot.tree.children!.push({ role: "group", bounds: at(210, 40, 580, 540), children: boxes }) }, platform);
        const result = await harness.act({ conversationId: "thread:12", action: { kind: "type", text: "글" } });
        expect([result, harness.world.typeRefs]).toMatchObject([{ status: "refused", code: "ambiguous_target" }, []]);
        return result.status === "refused" ? result.nextAction : "";
      };
      const named = (count: number) => Array.from({ length: count }, (_, n) => `칸 ${n + 1}`);
      expect(await asking(named(2))).toMatch(/ask them once which.*`--option` each.*@x:box1/);
      expect(await asking(named(6))).toContain("`--option` each");
      // One card offers six answers: past that the one question is answered in words, and what is left out is said.
      expect(await asking(named(7))).toMatch(/ask them once which, in one question with no choices.*@x:box6/);
      expect(await asking(named(13))).toMatch(/@x:box11 .*and 1 more not named here/);
      // Two a person could not tell apart by name, or one with none, are no question: the operator shows which themselves.
      expect(await asking(["메모", "메모"])).toMatch(/do not ask which: ask the operator to click/);
      expect(await asking(["메모", undefined])).toMatch(/do not ask which: ask the operator to click/);
    });

    it("takes no row's own name for a message box, unless it is being edited or named", async () => {
      const typing = async (rows: Partial<AdNode>[], ref?: string) => {
        const harness = makeHarness({ focus: "none", change: (snapshot) => void (snapshot.tree.children = structuredClone(calendar({ rows }).slice(1))) }, platform);
        if (ref) ok(await harness.act({ conversationId: "thread:12", action: { kind: "read" } }));
        const result = await harness.act({ conversationId: "thread:12", action: { kind: "type", text: "글", ...(ref ? { ref } : {}) } });
        return [result.status === "refused" ? result.code : result.status, harness.world.typeRefs];
      };
      expect(await typing([{ states: ["selected"] }])).toEqual(["element_not_found", []]);
      // A row's own box being edited, or named, is the box: its name is a person's words, which Hide types nothing after.
      expect(await typing([{ states: ["focused"] }])).toEqual(["replaces_text", []]);
      expect(await typing([{}], "@x:name0")).toEqual(["replaces_text", []]);
    });

    it("counts a box a page's row holds beside another, and takes a row's words alone for no message box", async () => {
      const find: AdNode = { ref_id: "@x:find", role: "textfield", name: "검색", value: "", available_actions: ["SetValue", "TypeText"], bounds: at(20, 20, 300, 24) };
      const reply = (role: string, value: string): AdNode => ({ ref_id: "@x:reply", role, name: "댓글", value, available_actions: ["SetValue", "TypeText"], bounds: at(30, 110, 400, 60) });
      const rows = (inside: AdNode): AdNode => ({ role: "list", bounds: at(0, 100, 600, 200), children: [{ role: "listitem", bounds: at(0, 100, 600, 100), children: [inside] }] });
      const typing = async (children: AdNode[]) => {
        const harness = makeHarness({ focus: "none", change: (snapshot) => void (snapshot.tree.children = [{ role: "webarea", bounds: at(0, 0, 800, 600), children: structuredClone(children) }]) }, platform);
        const result = await harness.act({ conversationId: "thread:12", action: { kind: "type", text: "글" } });
        return [result.status === "refused" ? result.code : "typed", harness.world.typeRefs];
      };
      for (const box of [reply("textarea", ""), reply("textarea", "쓰던 댓글"), reply("textfield", ""), reply("textfield", "쓰던 댓글")]) {
        for (const inside of [box, { role: "form", bounds: at(0, 100, 600, 100), children: [box] }]) {
          expect(await typing([find, rows(inside)]), JSON.stringify([box.role, box.value, inside.role])).toEqual(["ambiguous_target", []]);
        }
      }
      expect(await typing([rows(reply("textarea", ""))])).toEqual(["typed", ["@x:reply"]]);
      expect(await typing([rows(reply("textfield", "이름"))])).toEqual(["element_not_found", []]);
    });

    it("takes a form as one part even when it fills its window or its page: its own sign of a button reaches its box", async () => {
      const form = (role: string): AdNode => ({ role, bounds: at(0, 0, 800, 600), children: [{ ref_id: "@x:q", role: "textfield", name: "Message", value: "초안", available_actions: ["SetValue", "TypeText"], bounds: at(20, 500, 600, 40) }, { ref_id: "@x:go", role: "button", name: "↑", available_actions: ["Click"], bounds: at(640, 500, 40, 40) }] });
      for (const role of ["form", "sheet", "dialog"]) {
        expect(await pressing({}, [form(role)], "@x:go"), role).toMatchObject({ code: "asks", presses: 0 });
        expect(await pressing({}, [{ role: "webarea", bounds: at(0, 0, 800, 600), children: [form(role)] }], "@x:go"), role).toMatchObject({ code: "asks", presses: 0 });
      }
      // A list inside the form is still the form's: a box in one of its rows goes with the form's button, and a link outside the form does not.
      const rowed = form("form");
      rowed.children![0] = { role: "list", bounds: at(0, 400, 620, 150), children: [{ role: "listitem", bounds: at(0, 400, 620, 150), children: [rowed.children![0]!] }] };
      const link: AdNode = { ref_id: "@x:out", role: "link", name: "도움말", available_actions: ["Click"], bounds: at(20, 20, 100, 20) };
      rowed.bounds = at(0, 100, 800, 500);
      const page: AdNode = { role: "webarea", bounds: at(0, 0, 800, 600), children: [link, rowed] };
      expect(await pressing({}, [page], "@x:go")).toMatchObject({ code: "asks", presses: 0 });
      expect(await pressing({}, [page], "@x:out")).toMatchObject({ code: "pressed" });
      // A dialog's own button goes with what a form inside it holds, and what was just written there is held back the same.
      const dialog: AdNode = { role: "dialog", bounds: at(0, 0, 800, 600), children: [{ role: "form", bounds: at(0, 0, 800, 480), children: [rowed.children![0]!] }, rowed.children![1]!] };
      for (const part of [page, dialog]) {
        expect(await pressing({}, [part], "@x:go")).toMatchObject({ code: "asks", presses: 0 });
        let words = "";
        const harness = makeHarness({ focus: "none", change: (snapshot) => {
          const now = structuredClone(part);
          const box = (function find(node: AdNode): AdNode | undefined { return node.ref_id === "@x:q" ? node : node.children?.map(find).find(Boolean); })(now)!;
          if (harness.world.writes.length > 0) words = "새 글";
          box.value = words;
          snapshot.tree.children = [now];
        } }, platform);
        ok(await harness.act({ conversationId: "thread:12", turn: 1, action: { kind: "read" } }));
        ok(await harness.act({ conversationId: "thread:12", turn: 1, action: { kind: "fill", ref: "@x:q", text: "새 글" } }));
        expect(await harness.act({ conversationId: "thread:12", turn: 1, action: { kind: "click", ref: "@x:go" } })).toMatchObject({ status: "needs_confirm" });
        expect(harness.world.clickCalls).toEqual([]);
      }
      // With no form, a page's row is no part of its own either: a reply written in one goes with a button beside the list.
      const loose = form("group");
      loose.children![0] = rowed.children![0]!;
      const header: AdNode = { role: "heading", name: "댓글", bounds: at(0, 0, 800, 30) };
      expect(await pressing({}, [{ role: "webarea", bounds: at(0, 0, 800, 600), children: [header, loose] }], "@x:go")).toMatchObject({ code: "asks", presses: 0 });
      // A part the read left out of one row says nothing of a button outside the list.
      const cut = structuredClone(loose);
      cut.children![0]!.children![0]!.children![0] = { role: "group", bounds: at(20, 420, 600, 40), subtree_truncated: true };
      expect(await pressing({}, [{ role: "webarea", bounds: at(0, 0, 800, 600), children: [header, cut] }], "@x:go")).toMatchObject({ code: "pressed" });
      // Nor is a box of several lines in an app's own row.
      const note = structuredClone(loose);
      note.children![0]!.children![0]!.children![0]!.role = "textarea";
      expect(await pressing({}, [header, note], "@x:go")).toMatchObject({ code: "asks", presses: 0 });
      // The same two in a plain group share only the window: a button that says what it does is apart, a sign is not.
      const apart = form("group");
      expect(await pressing({}, [apart], "@x:go")).toMatchObject({ code: "asks" });
      apart.children![1]!.name = "도구";
      expect(await pressing({}, [apart], "@x:go")).toMatchObject({ code: "pressed" });
    });
  });

  // agent-desktop answers a read its time cut with the part it had and no error (measured on Windows: 6 KB of 149 KB at 250 ms).
  it("never takes what a read its time cut leaves out for gone: a box a page puts back is left to the keyboard, and a press it did not see is not done", async () => {
    const whole = 2_000;
    const late = async (world: Partial<FakeWorld>, action: (read: ActReadView) => unknown) => {
      const clock = { now: 0 };
      const harness = makeHarness({ browser: true, readCost: whole, ...world }, "win32", clock);
      harness.world.change = (snapshot) => {
        if (harness.world.childBudgets.at(-1)!.ms < whole) Object.assign(snapshot, { complete: false, tree: { ...snapshot.tree, children: snapshot.tree.children!.slice(0, 1) } });
      };
      const read = ok(await harness.act({ conversationId: "thread:6", action: { kind: "read" } }));
      clock.now = 0;
      const result = await harness.act({ conversationId: "thread:6", action: action(read.read) });
      return { result, ms: clock.now, world: harness.world };
    };
    const fill = (read: ActReadView) => ({ kind: "fill", ref: refOf(read, "Message"), text: "글" });
    const press = (read: ActReadView) => ({ kind: "click", ref: refOf(read, "Emoji") });
    const back = await late({ setValueMode: "silent_noop", failFocus: "POLICY_DENIED", actCost: 1_300 }, fill);
    expect(back.result).toMatchObject({ status: "needs_physical", physical: { kind: "fill" } });
    // A focus that was denied moved nothing: one read after it, no wait.
    expect([back.world.focusCalls.length, back.ms]).toEqual([1, 10_600]);
    expect((await late({ clickMode: "silent_noop", actCost: 6_000 }, press)).result).toMatchObject({ status: "needs_physical", physical: { mayHaveRun: true } });
    // With no time for a whole read after the press, what it did is unknown.
    expect((await late({ clickMode: "silent_noop", actCost: 9_000 }, press)).result).toMatchObject({ status: "refused", code: "unconfirmed" });
  });

  it("reads once after a Windows write that found no box to write, and waits on no more", async () => {
    const { act, world } = makeHarness({ setValueMode: "unsupported", msaaMode: "no_match" }, "win32");
    const read = ok(await act({ conversationId: "thread:6", action: { kind: "read" } }));
    const reads = world.snapshotSeq;
    expect(await act({ conversationId: "thread:6", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "글" } })).toMatchObject({ status: "needs_physical" });
    // One before the write, four after the set-value that may still show, one after the write that found nothing.
    expect([world.msaaBounds.length, world.snapshotSeq - reads]).toEqual([1, 6]);
  });

  describe("with a window read only in part", () => {
    const browser = { browser: true, focus: "none" as const };
    // The page left out, whatever cut the read: its time with all of it given, its depth limit, or a part that says it has more.
    const cuts: Record<string, (snapshot: AdSnapshot) => void> = {
      "a read that stopped short": (snapshot) => void (snapshot.complete = false),
      "a part cut at the depth limit": (snapshot) => void (snapshot.tree.subtree_truncated = true),
      "a part with more in it than was read": (snapshot) => void (snapshot.tree.children_count = 9),
    };
    const pageless = (cut: (snapshot: AdSnapshot) => void) => (snapshot: AdSnapshot) => {
      snapshot.tree.children = snapshot.tree.children!.filter((node) => node.role !== "webarea");
      cut(snapshot);
    };
    /** The agent's read whole, then the act, whose reads are cut from its `from`th on. */
    const acting = async (world: Partial<FakeWorld>, from: number, change: (snapshot: AdSnapshot) => void, action: (read: ActReadView) => unknown) => {
      const harness = makeHarness({ ...browser, ...world });
      const read = ok(await harness.act({ conversationId: "thread:6", action: { kind: "read" } }));
      const first = harness.world.snapshotSeq + from;
      harness.world.change = (snapshot) => void (harness.world.snapshotSeq >= first && change(snapshot));
      const result = await harness.act({ conversationId: "thread:6", action: action(read.read) });
      return { answer: result.status === "refused" ? result.code : result.status, world: harness.world };
    };
    const fill = (read: ActReadView) => ({ kind: "fill", ref: refOf(read, "Message"), text: "글" });
    const type = () => ({ kind: "type", text: "글" });
    const press = (read: ActReadView) => ({ kind: "click", ref: refOf(read, "Emoji") });
    const key = () => ({ kind: "press", key: "tab" });

    for (const [how, cut] of Object.entries(cuts)) {
      it(`says of nothing it leaves out that it is gone, nor that a step it cannot see worked: ${how}`, async () => {
        for (const write of [fill, type]) {
          const unread = await acting({}, 1, pageless(cut), write);
          expect([unread.answer, unread.world.writes, unread.world.typeRefs]).toEqual(["read_failed", [], []]);
        }
        // Nor is a box picked for a message while another may be left out.
        expect((await acting({}, 1, cut, type)).answer).toBe("read_failed");
        expect((await acting({ setValueMode: "silent_noop" }, 2, pageless(cut), fill)).answer).toBe("unconfirmed");
        const pressed = await acting({ clickMode: "silent_noop" }, 2, pageless(cut), press);
        expect([pressed.answer, pressed.world.clickCalls.length]).toEqual(["unconfirmed", 1]);
        expect((await acting({ pressMode: "silent_noop", focus: "field" }, 2, pageless(cut), key)).answer).toBe("unconfirmed");
        // The button still shows as it was and its neighbours do not: no effect is seen, and one may have been left out.
        const half = (snapshot: AdSnapshot) => {
          const row = snapshot.tree.children!.find((node) => node.role === "webarea")!.children!.find((node) => node.name === "Composer")!;
          row.children = row.children!.filter((node) => node.name === "Emoji");
          cut(snapshot);
        };
        expect((await acting({ clickMode: "silent_noop" }, 2, half, press)).answer).toBe("unconfirmed");
        // Nor is one seen where the part left out only makes what is left look new: first in order, its words or states cut short, or another of the same name left alone.
        const looksNew: ((row: AdNode, emoji: AdNode) => void)[] = [
          (row) => void (row.children = row.children!.slice(1)),
          (_row, emoji) => void Object.assign(emoji, { name: "Emo", states: [] }),
          (row, emoji) => void (row.children = row.children!.filter((node) => node !== emoji)),
        ];
        for (const shape of looksNew) {
          let reads = 0;
          const shaped = await acting({ clickMode: "silent_noop" }, 1, (snapshot) => {
            const row = snapshot.tree.children!.find((node) => node.role === "webarea")!.children!.find((node) => node.name === "Composer")!;
            const emoji = row.children!.find((node) => node.name === "Emoji")!;
            emoji.states = ["pressed"];
            row.children!.push({ ...emoji, ref_id: "@x:twin", states: ["expanded"], bounds: { ...emoji.bounds!, x: 30, y: 100 } });
            reads += 1;
            if (reads === 1) return;
            shape(row, emoji);
            cut(snapshot);
          }, press);
          expect([shaped.answer, shaped.world.clickCalls.length], String(shape)).toEqual(["unconfirmed", 1]);
        }
        // What it does show is so for a press; a write is done by a whole read of its box, which a cut elsewhere in the window takes nothing from.
        expect((await acting({}, 2, half, press)).answer).toBe("ok");
        expect((await acting({}, 2, cut, fill)).answer).toBe("ok");
      });
    }

    it("takes a box for gone from no read with a part cut, wherever that part says it stands", async () => {
      // The group the box was in, now of no size and cut: its place says nothing of what is in it.
      const nowhere = (snapshot: AdSnapshot) => {
        const row = snapshot.tree.children!.find((node) => node.role === "webarea")!.children!.find((node) => node.name === "Composer")!;
        Object.assign(row, { bounds: { x: 0, y: 0, width: 0, height: 0 }, children: [], subtree_truncated: true });
      };
      const before = await acting({}, 1, nowhere, fill);
      expect([before.answer, before.world.writes]).toEqual(["read_failed", []]);
      expect((await acting({ setValueMode: "silent_noop" }, 2, nowhere, fill)).answer).toBe("unconfirmed");
      const typed = await acting({ typeMode: "unsupported" }, 2, nowhere, (read) => ({ kind: "type", ref: refOf(read, "Message"), text: "글" }));
      expect([typed.answer, typed.world.writes]).toEqual(["unconfirmed", []]);
    });

    it("still picks the message box beside a list whose rows are not all loaded", async () => {
      expect((await acting({}, 1, (snapshot) => void (snapshot.tree.children!.find((node) => node.role === "webarea")!.children![0]!.children_count = 500), type)).answer).toBe("ok");
    });

    it("ends a scroll whose list a read left out as not known, never as a list that is gone", async () => {
      const far = (read: ActReadView) => ({ kind: "scroll", ref: refOf(read, "Old Message") });
      expect((await acting({ scrollToMode: "unsupported" }, 1, pageless(cuts["a read that stopped short"]!), far)).answer).toBe("unconfirmed");
      expect((await acting({ scrollToMode: "unsupported" }, 1, pageless(() => undefined), far)).answer).toBe("element_not_found");
    });

    it("writes nothing more once a read after a step failed, since the operator may have written there meanwhile", async () => {
      const harness = await wroteFirst(makeHarness(), "ab", { typeMode: "unsupported" }, "thread:6");
      const read = ok(await harness.act({ conversationId: "thread:6", action: { kind: "read" } }));
      const typed = harness.world.snapshotSeq + 3;
      harness.world.change = () => {
        // The second read after the typing hangs; the operator edits the box while it does.
        if (harness.world.snapshotSeq < typed) return;
        harness.world.fieldValue = "사람이 고친 글";
        throw new AgentDesktopError("read", "timed_out");
      };
      const result = await harness.act({ conversationId: "thread:6", action: { kind: "type", ref: refOf(read.read, "Message"), text: "z" } });
      expect(result).toMatchObject({ status: "refused", code: "unconfirmed" });
      expect([harness.world.typeRefs.length, harness.world.writes, harness.world.fieldValue]).toEqual([1, [], "사람이 고친 글"]);
    });
  });

  it("answers a write into a box that left before it with one read, and writes nothing", async () => {
    const harness = makeHarness({ browser: true }, "win32");
    const read = ok(await harness.act({ conversationId: "thread:6", action: { kind: "read" } }));
    harness.world.composerGone = true;
    const reads = harness.world.snapshotSeq;
    expect(await harness.act({ conversationId: "thread:6", action: { kind: "fill", ref: refOf(read.read, "Message"), text: "글" } })).toMatchObject({ status: "refused", code: "element_not_found" });
    expect([harness.world.snapshotSeq - reads, harness.world.writes]).toEqual([1, []]);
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

  it("asks before Return or Enter in a written box, whatever the modifiers and spaces", async () => {
    const { act, world } = makeHarness({ fieldValue: "글" });
    ok(await act({ conversationId: "thread:5", action: { kind: "read" } }));
    for (const key of ["cmd+shift+return", "alt+Return", "option+enter", "ctrl+shift+enter", "KP_Enter", "Shift + NumpadEnter", "re turn", "cmd+ent er"]) {
      expect(await act({ conversationId: "thread:5", action: { kind: "press", key } }), key).toMatchObject({ status: "needs_confirm" });
    }
    expect(world.pressCalls).toEqual([]);
    expect(await act({ conversationId: "thread:5", action: { kind: "press", key: "escape" } })).not.toMatchObject({ status: "refused" });
  });

  it("does nothing while Ask with a hotkey is off: no act starts a child", async () => {
    const { act, world } = makeHarness({ on: false });
    for (const action of [{ kind: "read" }, { kind: "click", ref: "@s1:e3" }, { kind: "fill", ref: "@s1:e1", text: "hi" }, { kind: "press", key: "escape" }]) {
      expect(await act({ conversationId: "thread:5", action }), action.kind).toMatchObject({ status: "refused", code: "host_unavailable" });
    }
    expect([world.childBudgets, world.clickCalls, world.pressCalls, world.writes]).toEqual([[], [], [], []]);
  });

  it("turned off between a write's check and the write, writes nothing", async () => {
    const harness = makeHarness({ offDuringCheck: true });
    const { read } = ok(await harness.act({ conversationId: "thread:5", action: { kind: "read" } }));
    expect(await harness.act({ conversationId: "thread:5", action: { kind: "fill", ref: refOf(read, "Message"), text: "글" } })).toMatchObject({ status: "refused", code: "host_unavailable" });
    expect([harness.world.unitSteps, harness.world.writes]).toEqual([["get states"], []]);
  });

  it("turned off while a press runs, starts no child after it and asks for no mouse", async () => {
    const { act, world } = makeHarness({ clickMode: "unsupported" });
    const read = ok(await act({ conversationId: "thread:5", action: { kind: "read" } })).read;
    world.offDuringAct = true;
    const result = await act({ conversationId: "thread:5", action: { kind: "click", ref: refOf(read, "Emoji") } });
    expect(world.clickCalls).toHaveLength(1);
    const children = world.childBudgets.length;
    expect(result.status).toBe("refused");
    expect(await act({ conversationId: "thread:5", action: { kind: "read" } })).toMatchObject({ code: "host_unavailable" });
    expect(world.childBudgets).toHaveLength(children);
  });

  it("refuses on a system without the feature", async () => {
    const linux = new ActHost({ on: () => true, platform: "linux", ownPid: 1, reader: null, stack: null, winFallback: null, displays: () => [], log: { event: () => undefined } });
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

// Mission-156 round 2, act-recheck c1 on main after #3981: each case below
// failed there (a fake app counts every send, write, scroll and key) and
// holds the class it stands for, not the one shape found.
describe("ActHost after a write and around drafts", () => {
  const conversation = { conversationId: "thread:1" };
  const readNow = async (harness: Harness): Promise<ActReadView> => ok(await harness.act({ ...conversation, action: { kind: "read" } })).read;
  /** The composer box in a read, inside the page when the window shows one. */
  const composer = (snapshot: AdSnapshot): AdNode => {
    const root = snapshot.tree.children!.find((node) => node.role === "webarea" || node.role === "document") ?? snapshot.tree;
    return root.children!.find((node) => node.name === "Composer")!.children![0]!;
  };
  const presses = (world: FakeWorld) => world.clickCalls.length + world.pressCalls.length;

  // A page's message box before its history, as some chats draw it: the send beside it is asked, and so is its Return in
  // a form or a box that picks from a list; a one-line box with nothing that sends beside it is a known limit (no card).
  describe("a Return or a send beside a list", () => {
    const page = (snapshot: AdSnapshot): AdNode => snapshot.tree.children!.find((node) => node.role === "webarea")!;
    const reorder = (snapshot: AdSnapshot) => {
      const [list, , box] = page(snapshot).children!;
      page(snapshot).children = [box!, list!];
    };
    const sendOf = async (world: Partial<FakeWorld>, action: ActRequest["action"]) => {
      const harness = makeHarness({ browser: true, focus: "field", fieldValue: "x", ...world });
      await readNow(harness);
      const result = await harness.act({ ...conversation, action });
      return [result.status, harness.world.messages.length];
    };
    it("asks the unlabelled send beside a box with a list after it", async () => {
      expect(await sendOf({ sendName: "↑", change: reorder }, { kind: "click", ref: "@s1:e4" })).toEqual(["needs_confirm", 1]);
    });
    it("asks a Return in a combobox beside a send, and in a form's box whose list is open", async () => {
      const combo = (snapshot: AdSnapshot) => void Object.assign(composer(snapshot), { role: "combobox", states: ["focused", "collapsed"], available_actions: ["SetValue", "TypeText"] });
      expect(await sendOf({ change: combo }, { kind: "press", key: "return" })).toEqual(["needs_confirm", 1]);
      const form = (snapshot: AdSnapshot) => {
        const part = page(snapshot).children!.find((node) => node.name === "Composer")!;
        part.role = "form";
        composer(snapshot).states = ["focused", "expanded"];
      };
      expect(await sendOf({ change: form }, { kind: "press", key: "return" })).toEqual(["needs_confirm", 1]);
    });
    it("asks a Return in a one-line box whose own tools sit in a part of their own beside its send", async () => {
      const wrap = (snapshot: AdSnapshot) => {
        const part = page(snapshot).children!.find((node) => node.name === "Composer")!;
        const [field, emoji, send] = part.children!;
        part.children = [{ role: "group", bounds: { x: 20, y: field!.bounds!.y, width: 660, height: 40 }, children: [field!, emoji!] }, send!];
      };
      expect(await sendOf({ change: wrap }, { kind: "press", key: "return" })).toEqual(["needs_confirm", 1]);
    });
    it("asks a Return in a one-line box beside a hidden list of suggestions, and beside a list of its own buttons", async () => {
      const arrange = (shape: (field: AdNode, emoji: AdNode, send: AdNode) => AdNode[]) => (snapshot: AdSnapshot) => {
        const part = page(snapshot).children!.find((node) => node.name === "Composer")!;
        const [field, emoji, send] = part.children!;
        part.children = shape(field!, emoji!, send!);
      };
      const hiddenList = arrange((field, _emoji, send) => [{ role: "group", bounds: field.bounds, children: [field, { role: "listbox", states: ["hidden"], bounds: field.bounds }] }, send]);
      expect(await sendOf({ change: hiddenList }, { kind: "press", key: "return" })).toEqual(["needs_confirm", 1]);
      const listed = arrange((field, emoji, send) => [field, { role: "list", bounds: send.bounds, children: [{ role: "listitem", children: [emoji] }, { role: "listitem", children: [send] }] }]);
      expect(await sendOf({ change: listed }, { kind: "press", key: "return" })).toEqual(["needs_confirm", 1]);
    });
    it("takes a Return in a one-line box alone before a list as no send: a known limit", async () => {
      const alone = (snapshot: AdSnapshot) => {
        reorder(snapshot);
        const part = page(snapshot).children![0]!;
        part.children = [part.children![0]!];
      };
      expect(await sendOf({ sendName: "↑", change: alone }, { kind: "press", key: "return" })).toEqual(["ok", 2]);
    });
  });

  // Anything not positively empty, or not read whole, may be what an unlabelled button sends.
  const unknownOrDraft: Record<string, (snapshot: AdSnapshot) => void> = {
    "an incomplete read": (snapshot) => {
      snapshot.complete = false;
    },
    "a box cut at the depth limit": (snapshot) => {
      composer(snapshot).subtree_truncated = true;
    },
    "a box with rows not loaded": (snapshot) => {
      composer(snapshot).children = [{ role: "group", children_count: 1 }];
    },
    "a box with no value and an empty group": (snapshot) => {
      composer(snapshot).children = [{ role: "group" }];
    },
    "a box with words": (snapshot) => {
      composer(snapshot).value = "x";
    },
    "words in a group under a blank value": (snapshot) => {
      Object.assign(composer(snapshot), { value: " \n ", children: [{ role: "group", children: [{ role: "statictext", name: "x" }] }] });
    },
    "a page cut at the depth limit": (snapshot) => {
      snapshot.tree.children![1]!.subtree_truncated = true;
    },
  };
  for (const [shape, change] of Object.entries(unknownOrDraft)) {
    it(`asks before an unlabelled button beside ${shape}, and presses a named one and a key that writes nothing`, async () => {
      const pressing = async (action: (view: ActReadView) => object) => {
        const harness = makeHarness({ browser: true, sendName: "↑", change });
        const view = await readNow(harness);
        const result = await harness.act({ ...conversation, action: action(view) });
        return [result.status === "needs_confirm", presses(harness.world)];
      };
      expect(await pressing((view) => ({ kind: "click", ref: refOf(view, "↑") }))).toEqual([true, 0]);
      expect(await pressing((view) => ({ kind: "click", ref: refOf(view, "Emoji") }))).toEqual([false, 1]);
      expect(await pressing(() => ({ kind: "press", key: "escape" }))).toEqual([false, 1]);
    });
  }

  it("reads a box's runs as written, spaces and all, and knows which words it cannot rebuild", () => {
    expect(readBox({ role: "edit", value: "\n", children: ["a", " ", "  ", "b"].map((value) => ({ role: "text", value })) })).toEqual({ text: "a   b", read: true, exact: true });
    expect(readBox({ role: "edit", value: "\n", children: [{ role: "text", children: [{ role: "statictext", value: "x" }] }] })).toEqual({ text: "x", read: true, exact: true });
    expect(readBox({ role: "edit", value: "\n", children: [{ role: "link", name: "x" }] })).toEqual({ text: "x", read: true, exact: false });
  });

  // An unlabelled send button beside a draft the read shows, in each shape an editor hands it.
  const drafts: Record<string, (box: AdNode) => void> = {
    "a run inside a run": (box) => {
      box.value = "\n";
      box.children = [{ role: "text", children: [{ role: "statictext", value: "x" }] }];
    },
    "a link's name": (box) => {
      box.value = "\n";
      box.children = [{ role: "link", name: "x" }];
    },
    "an editable combobox": (box) => {
      box.role = "combobox";
    },
  };
  for (const [shape, draft] of Object.entries(drafts)) {
    it(`never presses an unlabelled send button beside a draft in ${shape}`, async () => {
      const harness = makeHarness({ browser: true, fieldValue: "x", sendName: "↑", change: (snapshot) => draft(composer(snapshot)) });
      const view = await readNow(harness);
      expect(view.pieces.some((piece) => piece.text === "x" || piece.value === "x")).toBe(true);
      const result = await harness.act({ ...conversation, action: { kind: "click", ref: "@s1:e4" } });
      expect([harness.world.clickCalls.length, harness.world.messages.length, result.status]).toEqual([0, 1, "needs_confirm"]);
    });
  }

  it("locks the window it wrote into for the turn, whatever a read shows after: a late page and a failed focus", async () => {
    const harness = makeHarness({ browser: true, sendName: "↑", pageLags: true, failFocus: true, focus: "none" });
    ok(await harness.act({ ...conversation, turn: 7, action: { kind: "read" } }));
    const written = await harness.act({ ...conversation, turn: 7, action: { kind: "fill", ref: "@s1:e2", text: "x" } });
    // The box holds the text, but the page still shows it empty and the box could not be focused.
    expect([written.status, harness.world.fieldValue, harness.world.focusCalls.length]).toEqual(["needs_physical", "x", 1]);
    const later = ok(await harness.act({ ...conversation, turn: 7, action: { kind: "read" } })).read;
    expect(await harness.act({ ...conversation, turn: 7, action: { kind: "click", ref: refOf(later, "↑") } })).toMatchObject({ status: "needs_confirm" });
    // Another conversation is asked about it too, and scrolling and reading go on.
    const other = ok(await harness.act({ conversationId: "thread:2", action: { kind: "read" } })).read;
    expect(await harness.act({ conversationId: "thread:2", action: { kind: "click", ref: refOf(other, "↑") } })).toMatchObject({ status: "needs_confirm" });
    expect(await harness.act({ ...conversation, turn: 7, action: { kind: "scroll", direction: "down" } })).not.toMatchObject({ status: "refused" });
    expect([harness.world.clickCalls, harness.world.pressCalls, harness.world.messages]).toEqual([[], [], ["hello"]]);
    // The operator's next message ends the turn and its lock; the window is judged as it reads then.
    harness.world.fieldValue = "";
    harness.world.lagShown = undefined;
    const next = ok(await harness.act({ ...conversation, turn: 8, action: { kind: "read" } })).read;
    harness.world.sendMovesFocusOnly = true;
    expect(await harness.act({ ...conversation, turn: 8, action: { kind: "click", ref: refOf(next, "↑") } })).toMatchObject({ status: "ok" });
  });

  it("tells a screen step what is hard to undo by the judge its own presses use: the box Hide wrote first, then the boxes", async () => {
    const harness = makeHarness();
    const slack = { id: "w-100", pid: 500 };
    const snapshot = (value: string): AdSnapshot => buildSnapshot(makeWorld({ sendName: "↑", fieldValue: value }), "w-100");
    const hard = (window: { id: string; pid: number }, at: AdSnapshot) => harness.host.hardToUndo(window, at, at.tree.children![2]!.children![2]!, { x: 0, y: 0, unit: "point" });
    expect([await hard(slack, snapshot("")), await hard(slack, snapshot("x"))]).toEqual([false, true]);
    // The agent was asked about a click, then wrote: the click the operator allows meanwhile finds the box locked, though it reads empty.
    await harness.act({ ...conversation, turn: 5, action: { kind: "type", text: "x" } });
    harness.world.fieldValue = "";
    expect(await hard(slack, snapshot(""))).toBe(true);
    // Another app that took the window's number is another window.
    expect(await hard({ id: "w-100", pid: 999 }, snapshot(""))).toBe(false);
    ok(await harness.act({ ...conversation, turn: 6, action: { kind: "read" } }));
    expect(await hard(slack, snapshot(""))).toBe(false);
  });

  it("keeps a lock through an earlier or no turn number, and a pane's for as long as its window is open", async () => {
    const sending = async (of: Harness, by: object) => {
      const { read } = ok(await of.act({ ...by, action: { kind: "read" } }));
      return of.act({ ...by, action: { kind: "click", ref: refOf(read, "↑") } });
    };
    const harness = makeHarness({ sendName: "↑" });
    await harness.act({ ...conversation, turn: 9, action: { kind: "type", text: "x" } });
    // The box reads empty again (the operator cleared it): the lock holds all the same.
    harness.world.fieldValue = "";
    for (const turn of [9, 3, undefined]) {
      expect(await sending(harness, { ...conversation, turn }), String(turn)).toMatchObject({ status: "needs_confirm" });
    }
    const pane = makeHarness({ sendName: "↑" });
    await pane.act({ conversationId: "pane:h1:p1", action: { kind: "type", text: "x" } });
    pane.world.fieldValue = "";
    expect(await sending(pane, { conversationId: "pane:h1:p1" })).toMatchObject({ status: "needs_confirm" });
  });

  it("refuses a write past the lock cap rather than letting a lock go, and lets go of the locks of closed windows", async () => {
    const harness = makeHarness({ stack: null });
    const windows = Array.from({ length: 64 }, (_, index) => ({ ...WINDOW_SLACK, id: `w-${1000 + index}`, pid: 2000 + index }));
    for (const window of windows) {
      harness.world.windows = [window];
      const picked: ActPicked = { app: "Slack", pid: window.pid, windowId: window.id, title: window.title };
      // Each window's box starts empty: the fake world has one box for all of them.
      harness.world.fieldValue = "";
      expect(await harness.act({ conversationId: "pane:h1:p1", picked, action: { kind: "type", text: "x" } })).toMatchObject({ status: "ok" });
    }
    const extra = { ...WINDOW_SLACK, id: "w-3000", pid: 4000 };
    harness.world.windows = [...windows, extra];
    const fresh: ActPicked = { app: "Slack", pid: extra.pid, windowId: extra.id, title: extra.title };
    harness.world.fieldValue = "";
    expect(await harness.act({ conversationId: "pane:h1:p2", picked: fresh, action: { kind: "type", text: "x" } })).toMatchObject({ status: "refused", code: "busy" });
    expect(harness.events.some((event) => event.name === "ask.act.locks_full")).toBe(true);
    // One locked window closed: its lock goes, and the write finds room.
    harness.world.windows = [...windows.slice(1), extra];
    harness.world.fieldValue = "";
    expect(await harness.act({ conversationId: "pane:h1:p2", picked: fresh, action: { kind: "type", text: "x" } })).toMatchObject({ status: "ok" });
  });

  for (const kind of ["fill", "type"] as const) {
    it(`writes nothing first when the ${kind} ref's box cannot be told from another`, async () => {
      const harness = makeHarness({ twin: true });
      await readNow(harness);
      const result = await harness.act({ ...conversation, action: { kind, ref: "@s1:e2", text: "x" } });
      expect([result.status, harness.world.writes.length + harness.world.typeRefs.length]).toEqual(["refused", 0]);
    });
  }

  it("types and fills only into a box: never into a send control or a button", async () => {
    const harness = makeHarness({ focus: "send", fieldValue: "x", typeMode: "unsupported", setValueMode: "unsupported" });
    await readNow(harness);
    for (const action of [{ kind: "type", ref: "@s1:e4", text: " " }, { kind: "fill", ref: "@s1:e3", text: "x" }]) {
      expect(await harness.act({ ...conversation, action })).toMatchObject({ status: "refused", code: "element_not_found" });
    }
    expect([harness.world.typeRefs.length, harness.world.writes.length, harness.world.clickCalls.length]).toEqual([0, 0, 0]);
  });

  it("writes added text over the whole box only when it can rebuild the box's words", async () => {
    const nested = makeHarness({
      browser: true,
      fieldValue: "x",
      typeMode: "unsupported",
      change: (snapshot) => {
        const box = composer(snapshot);
        box.children = [{ role: "text", children: [{ role: "statictext", value: box.value }] }];
        box.value = "\n";
      },
    });
    await readNow(nested);
    await nested.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "y", append: true } });
    expect(nested.world.fieldValue).toBe("xy");
    const linked = makeHarness({
      browser: true,
      fieldValue: "x",
      typeMode: "unsupported",
      change: (snapshot) => {
        const box = composer(snapshot);
        box.children = [{ role: "link", name: box.value }];
        box.value = "\n";
      },
    });
    await readNow(linked);
    expect(await linked.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "y", append: true } })).toMatchObject({ status: "refused", code: "read_failed" });
    expect([linked.world.fieldValue, linked.world.writes, linked.world.typeRefs]).toEqual(["x", [], []]);
  });

  it("stops before a write when the box's description changed, and never hands a point for it", async () => {
    const harness = makeHarness(
      {
        setValueMode: "unsupported",
        change: (snapshot) => {
          composer(snapshot).description = snapshot.snapshot_id === "s1" ? "a" : "b";
        },
      },
      "win32",
    );
    await readNow(harness);
    expect(await harness.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "x" } })).toMatchObject({ status: "refused", code: "element_not_found" });
    expect([harness.world.msaaBounds.length, harness.world.writes.length]).toEqual([0, 0]);
  });

  it("never scrolls a list's twin when the list it pinned is gone", async () => {
    const harness = makeHarness({
      scrollToMode: "unsupported",
      change: (snapshot) => {
        const [messages, channels] = snapshot.tree.children!;
        messages!.name = channels!.name = "";
        if (snapshot.snapshot_id !== "s1") snapshot.tree.children!.shift();
      },
    });
    await readNow(harness);
    expect(await harness.act({ ...conversation, action: { kind: "scroll", ref: "@s1:e9" } })).toMatchObject({ status: "refused", code: "element_not_found" });
    expect([harness.world.scrolls, harness.world.writes]).toEqual([[], []]);
  });

  it("never scrolls another list for a page's element that sits in no list", async () => {
    const harness = makeHarness({ browser: true, rowOutsideList: true, scrollToMode: "unsupported", scrollContainerMode: "unsupported" });
    await readNow(harness);
    expect(await harness.act({ ...conversation, action: { kind: "scroll", ref: "@s1:e9" } })).toMatchObject({ status: "refused", code: "element_not_found" });
    expect([harness.world.scrolls, harness.world.writes]).toEqual([[], []]);
  });

  it("stops before another scroll when the list it scrolled was replaced by one of another name", async () => {
    const harness = makeHarness({ scrollToMode: "unsupported", listSwapAfterAct: true });
    await readNow(harness);
    expect(await harness.act({ ...conversation, action: { kind: "scroll", ref: "@s1:e9" } })).toMatchObject({ status: "refused", code: "element_not_found" });
    expect(harness.world.scrolls).toEqual([]);
  });

  for (const kind of ["click", "fill", "press", "type"] as const) {
    it(`refuses a ${kind} by ref once the window's number belongs to another app`, async () => {
      const harness = makeHarness();
      await readNow(harness);
      harness.world.windows[0] = { ...WINDOW_SLACK, pid: 999, app_name: "Another" };
      const action = kind === "click" ? { kind, ref: "@s1:e3" } : kind === "press" ? { kind, ref: "@s1:e2", key: "space" } : { kind, ref: "@s1:e2", text: "x" };
      const result = await harness.act({ ...conversation, action });
      const world = harness.world;
      expect([world.writes.length + world.clickCalls.length + world.typeRefs.length + world.pressCalls.length, result.status]).toEqual([0, "refused"]);
    });
  }

  it("binds a read's refs to its turn and to the window the conversation was asked over then", async () => {
    const harness = makeHarness();
    ok(await harness.act({ ...conversation, turn: 4, action: { kind: "read" } }));
    // The next message asked over Calendar: Slack's refs are the earlier turn's.
    const calendar: ActPicked = { app: "Calendar", pid: 600, windowId: "w-200", title: "Calendar" };
    expect(await harness.act({ ...conversation, picked: calendar, action: { kind: "fill", ref: "@s1:e2", text: "x" } })).toMatchObject({ status: "refused", code: "stale_ref" });
    ok(await harness.act({ ...conversation, turn: 4, action: { kind: "read" } }));
    expect(await harness.act({ ...conversation, turn: 5, action: { kind: "fill", ref: "@s2:e2", text: "x" } })).toMatchObject({ status: "refused", code: "stale_ref" });
    expect(harness.world.writes).toEqual([]);
    // A window named by app keeps its refs whatever the conversation's own window.
    ok(await harness.act({ ...conversation, turn: 5, target: { app: "Slack" }, action: { kind: "read" } }));
    expect(await harness.act({ ...conversation, turn: 5, picked: calendar, action: { kind: "fill", ref: "@s3:e2", text: "x" } })).toMatchObject({ status: "ok" });
  });

  it("acts by default on each turn's own window, and on none once a turn carries none", async () => {
    const harness = makeHarness();
    const a = await readNow(harness);
    const b = ok(await harness.act({ ...conversation, picked: { app: "Calendar", pid: 600, windowId: "w-200", title: "Calendar" }, action: { kind: "read" } }));
    const none = await harness.act({ ...conversation, picked: null, action: { kind: "read" } });
    expect([a.window.id, b.read.window.id, none.status === "refused" && none.code]).toEqual(["w-100", "w-200", "no_target"]);
  });

  it("refuses a fresh read once the window's number belongs to another process", async () => {
    const harness = makeHarness();
    harness.world.windows[0] = { ...WINDOW_SLACK, pid: 999 };
    expect(await harness.act({ ...conversation, action: { kind: "read" } })).toMatchObject({ status: "refused", code: "window_not_found" });
  });

  it("takes text up to 16000 bytes and a turn number only as a whole number", () => {
    for (const kind of ["fill", "type"] as const) {
      const text = `${"가".repeat(5333)}x`;
      const accepts = (body: string) => parseActRequest({ ...conversation, action: { kind, ref: "@a", text: body } }) !== null;
      expect([Buffer.byteLength(text), accepts(text), accepts(`${text}x`)]).toEqual([16_000, true, false]);
    }
    expect(parseActRequest({ ...conversation, turn: 12, action: { kind: "read" } })).toMatchObject({ turn: 12 });
    for (const turn of [-1, 1.5, "12"]) expect(parseActRequest({ ...conversation, turn, action: { kind: "read" } })).toBeNull();
  });

  it("keeps a read within its byte cap counting every byte, the count of what was cut included", () => {
    const max = 256 * 1024;
    const window = { ...WINDOW_SLACK, bounds: WINDOW_SLACK.bounds! };
    const runs = Array.from({ length: 6000 }, () => ({ role: "statictext", value: "a" }));
    const snapshot: AdSnapshot = { app: "a", snapshot_id: "s", complete: true, tree: { role: "window", children: runs } };
    const view = () => buildReadView({ snapshot, window, unit: "point", readAt: 1, readId: "r-1", displays: [window.bounds] });
    const bytes = (value: unknown) => Buffer.byteLength(JSON.stringify(value));
    // Grow the last run until the read sits just under the cap before its count of cuts is added.
    const room = max - 1 - bytes({ ...fitReadView(view(), max), dropped: {} });
    expect(room).toBeGreaterThanOrEqual(0);
    runs.at(-1)!.value += "a".repeat(room);
    const cut = fitReadView(view(), max);
    expect(cut.dropped.bytes).toBeGreaterThan(0);
    expect(bytes(cut)).toBeLessThanOrEqual(max);
  });

  // Round 1 of #3993's review: each stands for one way a write, a scroll or a lock still missed.
  const typesUnsupported = { fieldValue: "ab", typeMode: "unsupported" as const };
  const typeInto = async (harness: Harness, ref?: string, text = "z") => {
    const view = await readNow(harness);
    return harness.act({ ...conversation, action: { kind: "type", ref: ref ?? refOf(view, "Message"), text } });
  };

  it("never writes over a box whose read left a part of it out", async () => {
    for (const cut of [{ subtree_truncated: true }, { children_count: 2 }]) {
      const harness = makeHarness({
        ...typesUnsupported,
        change: (snapshot) => {
          const box = composer(snapshot);
          Object.assign(box, { children: [{ role: "statictext", value: box.value!.slice(0, 1) }], value: "\n", ...cut });
        },
      });
      expect(await typeInto(harness)).toMatchObject({ status: "refused", code: "read_failed" });
      expect([harness.world.writes, harness.world.typeRefs, harness.world.fieldValue]).toEqual([[], [], "ab"]);
    }
    // Nor one cut so in a read that stopped short, at the first write over it or at the next; the box read whole in such a read is written as in a whole one.
    for (const from of ["typeRefs", "writes"] as const) {
      for (const boxCut of [true, false]) {
        const harness = await wroteFirst(makeHarness({}, "win32"), "ab", { typeMode: "unsupported", setValueMode: "unsupported" });
        harness.world.change = (snapshot) => {
          if (harness.world[from].length > 0) return;
          snapshot.complete = false;
          if (boxCut) composer(snapshot).subtree_truncated = true;
        };
        const result = await typeInto(harness);
        if (boxCut) expect(result, from).toMatchObject({ status: "refused" });
        else expect([result.status, harness.world.fieldValue], from).toEqual(["ok", "abz"]);
        if (boxCut) expect(harness.world.fieldValue, from).toBe("ab");
      }
    }
    // Nor one cut deeper, under a run the read did give.
    expect(readBox({ role: "edit", value: "\n", children: [{ role: "group", subtree_truncated: true, children: [{ role: "text", value: "a" }] }] })).toEqual({ text: "a", read: true, exact: false });
  });

  it("checks the box again before each later write: one turned read-only, or whose words became a link, is not written over", async () => {
    const readonly = await wroteFirst(makeHarness(), "ab", { typeMode: "unsupported" });
    readonly.world.change = (snapshot) => {
      if (readonly.world.typeRefs.length > 0) composer(snapshot).states = ["readonly"];
    };
    expect(await typeInto(readonly)).toMatchObject({ status: "refused", code: "element_not_found" });
    expect([readonly.world.writes, readonly.world.fieldValue]).toEqual([[], "ab"]);
    const linked = await wroteFirst(makeHarness({}, "win32"), "ab", { typeMode: "unsupported", setValueMode: "unsupported" });
    linked.world.change = (snapshot) => {
      const box = composer(snapshot);
      if (linked.world.writes.length > 0) Object.assign(box, { children: [{ role: "link", name: box.value }], value: "\n" });
    };
    expect(await typeInto(linked)).toMatchObject({ status: "refused", code: "unconfirmed" });
    expect(linked.world.msaaBounds).toEqual([]);
    // A fill's fallback too.
    const filled = makeHarness(
      {
        setValueMode: "unsupported",
        change: (snapshot) => {
          if (filled.world.writes.length > 0) composer(snapshot).states = ["readonly"];
        },
      },
      "win32",
    );
    await readNow(filled);
    expect(await filled.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "x" } })).toMatchObject({ status: "refused", code: "element_not_found" });
    expect(filled.world.msaaBounds).toEqual([]);
  });

  it("types into an empty box, and never after words a person wrote, which it names back for `fill --append`", async () => {
    const hidden = makeHarness({ fieldValue: "a\u200bb", typeMode: "unsupported" });
    expect(await typeInto(hidden)).toMatchObject({ status: "refused", code: "replaces_text", nextAction: expect.stringContaining("--append") });
    expect([hidden.world.fieldValue, hidden.world.writes, hidden.world.typeRefs]).toEqual(["a\u200bb", [], []]);
    const empty = makeHarness({ browser: true, typeMode: "unsupported" });
    expect(await typeInto(empty)).toMatchObject({ status: "ok", via: "set_value" });
    expect(empty.world.fieldValue).toBe("z");
  });

  describe("with a password box or one whose words are not read whole", () => {
    /** The composer as a box whose words are not read whole, from the `from`th read on. */
    const unread: Record<string, (box: AdNode) => void> = {
      "a box with a part cut": (box) => Object.assign(box, { children: [{ role: "statictext", value: "a" }], subtree_truncated: true }),
      "a box that holds a link": (box) => Object.assign(box, { value: "\n", children: [{ role: "link", name: "a" }] }),
    };
    /** The composer as a password box, as readers hand one. */
    const secret: Record<string, (box: AdNode) => void> = {
      "an empty password box": (box) => Object.assign(box, { value: "", states: ["focused", "secure"] }),
      "a password box whose value is withheld": (box) => void (delete box.value, (box.states = ["focused", "secure"])),
      "a password box that shows a mask": (box) => Object.assign(box, { value: "••••", states: ["focused", "secure"] }),
      "a box a reader calls a password box by its subrole alone": (box) => Object.assign(box, { subrole: "AXSecureTextField", states: ["focused"] }),
      "a box the system protects": (box) => Object.assign(box, { states: ["focused", "protected"] }),
    };
    /** Every way Hide writes, points a real step at a box or takes a key there. */
    const tries = ({ world, events }: Harness) => [world.typeRefs, world.writes, world.clears, world.msaaBounds, world.focusCalls, world.pressCalls, world.appended, events.filter((event) => event.fields.status === "needs_physical")];
    const none = [[], [], [], [], [], [], [], []];
    const writes = (world: FakeWorld) => world.typeRefs.length + world.writes.length + world.clears.length + world.msaaBounds.length;

    for (const [what, shape] of Object.entries(unread)) {
      for (const platform of ["darwin", "win32"] as const) {
        it(`tries no write and asks for none into ${what} (${platform})`, async () => {
          const actions: [(ref: string) => object, from: number][] = [
            [(ref) => ({ kind: "fill", ref, text: "x" }), 1],
            [(ref) => ({ kind: "fill", ref, text: "" }), 1],
            [(ref) => ({ kind: "type", ref, text: "x" }), 1],
            [(ref) => ({ kind: "fill", ref, text: "x" }), 2],
            [(ref) => ({ kind: "type", ref, text: "x" }), 2],
          ];
          for (const [action, from] of actions) {
            const harness: Harness = makeHarness({ typeMode: "unsupported", setValueMode: "unsupported", msaaMode: "no_match", change: (snapshot) => void (harness.world.snapshotSeq >= from && shape(composer(snapshot))) }, platform);
            await readNow(harness);
            expect(await harness.act({ ...conversation, action: action("@s1:e2") })).toMatchObject({ status: "refused", code: "read_failed" });
            expect(tries(harness)).toEqual(none);
          }
        });
      }
    }

    // The operator's decision: an agent writes into a password box too (a login is a real task); such a box shows nothing of what it holds, so a write there is never read back and never made twice.
    for (const [what, shape] of Object.entries(secret)) {
      for (const platform of ["darwin", "win32"] as const) {
        it(`writes into ${what} once and never reads it back (${platform})`, async () => {
          for (const action of [(ref: string) => ({ kind: "fill", ref, text: "x" }), (ref: string) => ({ kind: "fill", ref, text: "" }), (ref: string) => ({ kind: "type", ref, text: "x" }), () => ({ kind: "type", text: "x" }), () => ({ kind: "press", key: "ctrl+v" })]) {
            // A box that takes the write and shows no change: still written once, and no other way tried.
            const harness: Harness = makeHarness({ setValueMode: "silent_noop", pressMode: "silent_noop", change: (snapshot) => shape(composer(snapshot)) }, platform);
            await readNow(harness);
            const result = await harness.act({ ...conversation, action: action("@s1:e2") });
            expect(result, JSON.stringify(action("@s1:e2"))).toMatchObject({ status: "ok", observed: expect.stringContaining("not read back") });
            expect(writes(harness.world) + harness.world.pressCalls.length).toBe(1);
          }
        });
      }
    }

    it("tries the next way into a password box only when the app refused the one before, and stops at one whose run is not known", async () => {
      const box = (snapshot: AdSnapshot) => void Object.assign(composer(snapshot), { value: "", states: ["secure"] });
      const refusedFirst = makeHarness({ setValueMode: "unsupported", change: box }, "win32");
      await readNow(refusedFirst);
      expect(await refusedFirst.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "x" } })).toMatchObject({ status: "ok", via: "msaa_value" });
      const unknown = makeHarness({ setValueMode: "fails", change: box }, "win32");
      await readNow(unknown);
      expect(await unknown.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "x" } })).toMatchObject({ status: "refused", code: "unconfirmed" });
      expect(unknown.world.msaaBounds).toEqual([]);
      // Nothing could write it: the operator types it, and the words meant for it are in no part of the answer, nor is a key.
      for (const platform of ["darwin", "win32"] as const) {
        for (const action of [{ kind: "fill", ref: "@s1:e2", text: "q9-비밀" }, { kind: "type", ref: "@s1:e2", text: "q9-비밀" }, { kind: "press", key: "q" }]) {
          const harness = makeHarness({ setValueMode: "unsupported", typeMode: "unsupported", pressMode: "unsupported", msaaMode: "no_match", change: (snapshot) => void Object.assign(composer(snapshot), { value: "", states: ["focused", "secure"] }) }, platform);
          await readNow(harness);
          const result = await harness.act({ ...conversation, action });
          expect(result, action.kind).toMatchObject({ status: "needs_physical", physical: { kind: action.kind } });
          expect(isActResult(result)).toBe(true);
          if (result.status !== "needs_physical") continue;
          expect([Object.keys(result.physical).filter((key) => key === "text" || key === "key"), JSON.stringify(result).includes("q9"), result.physical.label]).toEqual([[], false, "Message"]);
        }
      }
    });

    it("goes no further once the box turns into a password box after a write: what it holds is not known then", async () => {
      const harness: Harness = makeHarness({ setValueMode: "silent_noop", change: (snapshot) => void (harness.world.writes.length > 0 && (composer(snapshot).states = ["secure"])) }, "win32");
      await readNow(harness);
      expect(await harness.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "x" } })).toMatchObject({ status: "refused", code: "unconfirmed" });
      expect([harness.world.writes.length, harness.world.msaaBounds]).toEqual([1, []]);
    });

    // Windows gives an app's own empty box no value at all, and a search box holds its own button (measured on WinForms, WPF and macOS Calendar).
    const silent = (box: AdNode): void => void delete box.value;
    const search = (box: AdNode): void => void Object.assign(box, { value: undefined, children: [{ role: "button", name: "Message", available_actions: ["Click"] }] });
    it("asks a box the read says nothing of, and writes into it only when it answers that it is empty", async () => {
      for (const shape of [silent, search]) {
        for (const action of [(ref: string) => ({ kind: "fill", ref, text: "x" }), (ref: string) => ({ kind: "type", ref, text: "x" }), () => ({ kind: "type", text: "x" })]) {
          const say = async (world: Partial<FakeWorld>) => {
            const harness: Harness = makeHarness({ ...world, change: (snapshot) => void (harness.world.fieldValue === (world.fieldValue ?? "") && shape(composer(snapshot))) }, "win32");
            await readNow(harness);
            const result = await harness.act({ ...conversation, action: action("@s1:e2") });
            return [result.status === "refused" ? result.code : result.status, harness.world.fieldValue, harness.world.writes.length + harness.world.typeRefs.length, harness.world.asked.length];
          };
          // Asked before the write, and again with the write itself, in one turn of the reader's line.
          expect(await say({ ownValue: "words" })).toEqual(["ok", "x", 1, 2]);
          // It says nothing of itself, or fails: added at its end, never written over (the next test). It holds words the read did not give: it changed since.
          expect(await say({ ownValue: "nothing" })).toEqual(["ok", "x", 0, 1]);
          expect(await say({ ownValue: "fails" })).toEqual(["ok", "x", 0, 1]);
          expect(await say({ ownValue: "words", fieldValue: "초안" })).toEqual(["read_failed", "초안", 0, 1]);
        }
      }
    });

    it("writes an empty box, refuses one that holds words saying what is there, and adds after or replaces them only as told, a box that does not tell what it holds included", async () => {
      for (const platform of ["darwin", "win32"] as const) {
        for (const silentBox of [true, false]) {
          const box = (fieldValue: string): Harness => makeHarness({ fieldValue, typeMode: "unsupported", msaaMode: "ok", ...(silentBox ? { setValueMode: "unsupported", change: (snapshot) => void delete composer(snapshot).value } : {}) }, platform);
          const fill = async (fieldValue: string, more: object = {}) => {
            const harness = box(fieldValue);
            await readNow(harness);
            const result = await harness.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "시험", ...more } });
            return { result, value: harness.world.fieldValue };
          };
          const at = `${platform} ${silentBox ? "silent" : "read"}`;
          // An empty box is written.
          expect(await fill(""), at).toMatchObject({ result: { status: "ok" }, value: "시험" });
          // One that holds words is refused, saying what is there (its words, or how many for a box that does not show them), and nothing is written.
          const held = await fill("쓰던 글");
          expect(held, at).toMatchObject({ result: { status: "refused", code: "replaces_text" }, value: "쓰던 글" });
          expect((held.result as { message: string }).message, at).toContain(silentBox ? "4 characters" : JSON.stringify("쓰던 글"));
          // Told how, it adds after them or replaces them.
          expect(await fill("쓰던 글", { append: true }), at).toMatchObject({ result: { status: "ok" }, value: "쓰던 글시험" });
          expect(await fill("쓰던 글", { replace: true }), at).toMatchObject({ result: { status: "ok" }, value: "시험" });
        }
        // A box that does not tell what it holds takes no key that may write or erase, and one whose write may have run is never written again blind.
        const silent = (world: Partial<FakeWorld> = {}): Harness => makeHarness({ fieldValue: "", typeMode: "unsupported", setValueMode: "unsupported", focus: "field", ...world, change: (snapshot) => void delete composer(snapshot).value }, platform);
        const keyed = silent({ fieldValue: "쓰던 글" });
        await readNow(keyed);
        expect(await keyed.act({ ...conversation, action: { kind: "press", key: "backspace" } })).toMatchObject({ status: "refused", code: "read_failed" });
        expect([keyed.world.fieldValue, keyed.world.pressCalls]).toEqual(["쓰던 글", []]);
        const unknown = silent({ appendMode: "unknown" });
        await readNow(unknown);
        expect(await unknown.act({ ...conversation, action: { kind: "type", ref: "@s1:e2", text: "시험" } })).toMatchObject({ status: "refused", code: "unconfirmed", nextAction: expect.stringContaining("screenshot") });
        expect(unknown.world.appended).toEqual(["시험"]);
      }
    });

    it("asks a box it found for sure though the window's read was cut short, as in a long chat, and keeps the same rule", async () => {
      // macOS KakaoTalk with a long history: the window's read stops short, and its message box gives no value and no count to the reader.
      for (const platform of ["darwin", "win32"] as const) {
        for (const ownValue of ["nothing", "words"] as const) {
          const write = async (fieldValue: string, action: Record<string, unknown>) => {
            const harness = makeHarness({ fieldValue, ownValue, typeMode: "unsupported", setValueMode: ownValue === "words" ? "ok" : "unsupported", change: (snapshot) => void (Object.assign(snapshot, { complete: false }), delete composer(snapshot).value) }, platform);
            const read = await readNow(harness);
            expect(read.complete).toBe(false);
            const result = await harness.act({ ...conversation, action: { ref: read.elements.find((one) => one.ref.endsWith(":e2"))!.ref, text: "시험", ...action } });
            return { result, value: harness.world.fieldValue };
          };
          const at = `${platform} ${ownValue}`;
          // An empty box is written, by fill and by type.
          expect(await write("", { kind: "fill" }), at).toMatchObject({ result: { status: "ok" }, value: "시험" });
          expect(await write("", { kind: "type" }), at).toMatchObject({ result: { status: "ok" }, value: "시험" });
          if (ownValue === "words") continue;
          // One that holds words is refused with how many, and adds after or replaces them only as told.
          const held = await write("쓰던 글", { kind: "fill" });
          expect(held, at).toMatchObject({ result: { status: "refused", code: "replaces_text" }, value: "쓰던 글" });
          expect((held.result as { message: string }).message, at).toContain("4 characters");
          expect(await write("쓰던 글", { kind: "fill", append: true }), at).toMatchObject({ result: { status: "ok" }, value: "쓰던 글시험" });
          expect(await write("쓰던 글", { kind: "fill", replace: true }), at).toMatchObject({ result: { status: "ok" }, value: "시험" });
        }
        // A box that tells its own value, read whole, is exact by itself in a read cut short: the rest of the window's read takes nothing from it.
        const told = async (fieldValue: string, kind: "fill" | "type") => {
          const harness = makeHarness({ fieldValue, change: (snapshot) => void Object.assign(snapshot, { complete: false }) }, platform);
          const read = await readNow(harness);
          expect(read.complete).toBe(false);
          const result = await harness.act({ ...conversation, action: { kind, ref: read.elements.find((one) => one.ref.endsWith(":e2"))!.ref, text: "시험" } });
          return { result, value: harness.world.fieldValue };
        };
        for (const kind of ["fill", "type"] as const) {
          // One that holds words is refused with those words, for the agent to ask the person, and keeps them.
          const held = await told("쓰던 글", kind);
          expect(held, `${platform} ${kind}`).toMatchObject({ result: { status: "refused", code: "replaces_text" }, value: "쓰던 글" });
          expect((held.result as { message: string }).message, `${platform} ${kind}`).toContain("쓰던 글");
          // A write into an empty one is confirmed by reading the box itself.
          expect(await told("", kind), `${platform} ${kind}`).toMatchObject({ result: { status: "ok", changed: true }, value: "시험" });
        }
      }
    });

    it("checks the box live and writes in one turn of the reader's line, nothing read between", async () => {
      const plain = makeHarness({}, "win32");
      await readNow(plain);
      expect(await plain.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "x" } })).toMatchObject({ status: "ok" });
      expect([plain.world.units, plain.world.unitSteps]).toEqual([1, ["get states", "set-value"]]);
      // A box the read says nothing of is asked in that same turn.
      const silent: Harness = makeHarness({ ownValue: "words", change: (snapshot) => void (silent.world.fieldValue === "" && delete composer(snapshot).value) }, "win32");
      await readNow(silent);
      expect(await silent.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "x" } })).toMatchObject({ status: "ok" });
      expect(silent.world.unitSteps).toEqual(["get states", "get value", "set-value"]);
      // A box that turned into a password box after the read, or whose states cannot be read now, takes nothing.
      for (const [liveStates, code] of [[["readonly"], "element_not_found"], ["fails", "read_failed"]] as const) {
        for (const action of [{ kind: "fill", ref: "@s1:e2", text: "x" }, { kind: "type", ref: "@s1:e2", text: "x" }, { kind: "type", text: "x" }, { kind: "press", key: "a" }]) {
          const harness = makeHarness({ liveStates: liveStates === "fails" ? "fails" : ["focused", ...liveStates] }, "win32");
          await readNow(harness);
          expect(await harness.act({ ...conversation, action }), JSON.stringify([liveStates, action])).toMatchObject({ status: "refused", code });
          expect(tries(harness)).toEqual(none);
        }
      }
    });

    it("writes into a box inside a password box as into the password box itself: never read back", async () => {
      const harness = makeHarness({
        change: (snapshot) => {
          const box = composer(snapshot);
          Object.assign(box, { states: ["secure"], available_actions: [], children: [{ ref_id: `@${snapshot.snapshot_id}:in`, role: "textfield", name: "inner", value: "", available_actions: ["SetValue", "TypeText"], bounds: box.bounds }] });
        },
      });
      await readNow(harness);
      expect(await harness.act({ ...conversation, action: { kind: "fill", ref: "@s1:in", text: "x" } })).toMatchObject({ status: "ok", observed: expect.stringContaining("not read back") });
    });

    it("takes a key that types into the box with the focus, or out of it, for a write", async () => {
      const typed = makeHarness({ sendName: "↑", fieldValue: "" });
      expect(await typed.act({ ...conversation, action: { kind: "press", key: "a" } })).toMatchObject({ status: "ok", observed: "the box's text changed" });
      expect(typed.world.unitSteps).toEqual(["get states", "press"]);
      // The window is locked for the turn, as after any write.
      const read = await readNow(typed);
      expect(await typed.act({ ...conversation, action: { kind: "click", ref: refOf(read, "↑") } })).toMatchObject({ status: "needs_confirm" });
      // A box not read whole takes no key either, Backspace included.
      for (const key of ["backspace", "delete", "space", "a"]) {
        const unread = makeHarness({ fieldCut: true });
        expect(await unread.act({ ...conversation, action: { kind: "press", key } })).toMatchObject({ status: "refused", code: "read_failed" });
        expect(unread.world.pressCalls).toEqual([]);
      }
      // A key that only moves the caret writes nothing.
      const moved = makeHarness({ fieldValue: "" });
      await moved.act({ ...conversation, action: { kind: "press", key: "left" } });
      expect([moved.world.units, moved.world.pressCalls.length]).toEqual([0, 1]);
    });

    it("calls a write done only by what the box reads now: not once it turned into a password box or was cut", async () => {
      const secured: Harness = makeHarness({ change: (snapshot) => void (secured.world.writes.length > 0 && (composer(snapshot).states = ["secure"])) });
      await readNow(secured);
      expect(await secured.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "x" } })).toMatchObject({ status: "refused", code: "unconfirmed" });
      const cut: Harness = makeHarness({ fieldValue: "ab", change: (snapshot) => void (cut.world.clears.length > 0 && Object.assign(composer(snapshot), { subtree_truncated: true, children: [{ role: "group" }] })) });
      await readNow(cut);
      expect(await cut.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "", replace: true } })).toMatchObject({ status: "refused", code: "unconfirmed" });
    });

    it("hands an agent nothing of what a password box holds, its mask and length included", async () => {
      for (const [states, value] of [[["focused", "secure"], "••••"], [["focused", "protected"], "fake-secret"], [["focused"], "pw-by-subrole"]] as const) {
        const harness = makeHarness({ change: (snapshot) => void Object.assign(composer(snapshot), { states: [...states], value, ...(states.length === 1 ? { subrole: "AXSecureTextField" } : {}), children: [{ role: "statictext", value }] }) });
        const answer = JSON.stringify(await harness.act({ ...conversation, action: { kind: "read" } }));
        expect(answer.includes(value), answer.slice(0, 300)).toBe(false);
        expect(answer).toContain("Message");
      }
    });

    it("writes nothing through Windows' fallback once the box's state is not told, or says it takes no text, right before the write", async () => {
      for (const [msaaMode, code] of [["refused", "read_failed"]] as const) {
        const harness = makeHarness({ setValueMode: "unsupported", msaaMode }, "win32");
        await readNow(harness);
        expect(await harness.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "x" } })).toMatchObject({ status: "refused", code: code === "read_failed" ? "unconfirmed" : code });
        expect(harness.world.fieldValue).toBe("");
      }
      const script = Buffer.from(powershellArgs(msaaCommand("1", { x: 0, y: 0, width: 1, height: 1 })).at(-1)!, "base64").toString("utf16le");
      // The state is read again right before the write, and one that is no number writes nothing.
      expect(script.indexOf("now = matches[0].Item1.get_accState")).toBeLessThan(script.indexOf("set_accValue(matches[0]"));
      expect(script).toContain('if (!(now is int)) return "refused";');
    });

    it("writes into no box its live states call read-only or disabled", async () => {
      for (const liveStates of [["readonly"], ["disabled"]]) {
        const harness = makeHarness({ liveStates }, "win32");
        await readNow(harness);
        expect(await harness.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "x" } })).toMatchObject({ status: "refused", code: "element_not_found" });
        expect(tries(harness)).toEqual(none);
      }
    });

    it("takes every key that may write for a write, with a modifier too, and presses none once the focus moved or the box takes no text", async () => {
      for (const key of ["cmd+v", "ctrl+v", "alt+backspace", "ctrl+backspace", "shift+a"]) {
        const cut = makeHarness({ fieldCut: true });
        expect(await cut.act({ ...conversation, action: { kind: "press", key } }), key).toMatchObject({ status: "refused", code: "read_failed" });
        expect(cut.world.pressCalls).toEqual([]);
        const fine = makeHarness({ fieldValue: "" });
        await fine.act({ ...conversation, action: { kind: "press", key } });
        expect(fine.world.unitSteps, key).toEqual(["get states", "press"]);
      }
      // The focus left the box, or a password box has it now: nothing is pressed.
      for (const [liveStates, code] of [[[], "not_focused"], [["focused", "readonly"], "element_not_found"]] as const) {
        const moved = makeHarness({ fieldValue: "", liveStates: [...liveStates] });
        expect(await moved.act({ ...conversation, action: { kind: "press", key: "cmd+v" } })).toMatchObject({ status: "refused", code });
        expect(moved.world.pressCalls).toEqual([]);
      }
      // A key that may write goes to a control that is no box the same way; one that only moves goes as it is.
      const onButton = makeHarness({ focus: "send", liveStates: [] });
      expect(await onButton.act({ ...conversation, action: { kind: "press", key: "a" } })).toMatchObject({ status: "refused", code: "not_focused" });
      const moving = makeHarness({ focus: "send", liveStates: [] });
      await moving.act({ ...conversation, action: { kind: "press", key: "left" } });
      expect([moving.world.units, moving.world.pressCalls.length]).toEqual([0, 1]);
    });

    it("names a password box but never hands what it holds, and makes no page address of it", async () => {
      const named = makeHarness({ change: (snapshot) => void Object.assign(composer(snapshot), { states: ["secure"], name: "암호", description: "로그인", value: "fake-secret", children: [{ role: "statictext", value: "fake-secret" }] }) });
      const answer = JSON.stringify(await named.act({ ...conversation, action: { kind: "read" } }));
      expect([answer.includes("암호"), answer.includes("fake-secret")]).toEqual([true, false]);
      // A browser whose bar is a password box holding an address: no screen step names that address.
      const bar = makeHarness({ browser: true, clickMode: "unsupported", change: (snapshot) => void Object.assign(snapshot.tree.children![0]!.children![0]!, { states: ["secure"], value: "https://secret.test/x" }) });
      const view = await readNow(bar);
      const asked = await bar.act({ ...conversation, action: { kind: "click", ref: refOf(view, "Emoji") } });
      expect(asked.status === "needs_physical" && asked.physical.address).toBeUndefined();
      expect(JSON.stringify(asked).includes("secret.test")).toBe(false);
    });

    it("says a write is not known, never asks for the keyboard, once the box says nothing after the last write", async () => {
      // A box the read says nothing of, which answers nothing either once a write ran: the write may have gone in.
      const silent: Harness = makeHarness({ setValueMode: "silent_noop", ownValue: "nothing", change: (snapshot) => void delete composer(snapshot).value });
      silent.world.ownValue = "words";
      const view = await readNow(silent);
      silent.world.ownValue = "words";
      const original = silent.world.change!;
      silent.world.change = (snapshot) => {
        original(snapshot);
        if (silent.world.writes.length > 0) silent.world.ownValue = "nothing";
      };
      expect(await silent.act({ ...conversation, action: { kind: "fill", ref: refOf(view, "Message"), text: "x" } })).toMatchObject({ status: "refused", code: "unconfirmed" });
    });

    it("locks nothing when the check stopped the write before it was tried", async () => {
      const harness = makeHarness({ liveStates: ["focused", "readonly"] });
      await readNow(harness);
      expect(await harness.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "x" } })).toMatchObject({ code: "element_not_found" });
      harness.world.liveStates = ["focused"];
      const view = await readNow(harness);
      expect(await harness.act({ ...conversation, action: { kind: "click", ref: refOf(view, "Emoji") } })).toMatchObject({ status: "ok" });
    });

    it("checks and writes within the act's own time: no write starts once too little is left, and the act ends in time", async () => {
      const clock = { now: 0 };
      const harness = makeHarness({ getCost: 11_500 }, "darwin", clock);
      const view = await readNow(harness);
      clock.now = 0;
      expect(await harness.act({ ...conversation, action: { kind: "fill", ref: refOf(view, "Message"), text: "x" } })).toMatchObject({ status: "refused", code: "timed_out" });
      expect([harness.world.writes, clock.now <= 14_000]).toEqual([[], true]);
    });

    it("checks the very element a key goes to right before it, not only the box around it", async () => {
      const inner = (snapshot: AdSnapshot) => {
        const box = composer(snapshot);
        box.states = [];
        box.children = [{ ref_id: `@${snapshot.snapshot_id}:clr`, role: "button", states: ["focused"], available_actions: ["Click"], bounds: { ...box.bounds!, width: 20 } }];
      };
      for (const [own, code] of [[[], "not_focused"], [["disabled"], "not_focused"]] as const) {
        const harness = makeHarness({ fieldValue: "", focus: "none", change: inner, liveStatesOf: { ":clr": [...own] } });
        expect(await harness.act({ ...conversation, action: { kind: "press", key: "a" } })).toMatchObject({ status: "refused", code });
        expect(harness.world.pressCalls).toEqual([]);
      }
    });

    it("presses no key into the box that has the focus once it reads read-only or disabled right before", async () => {
      for (const key of ["ctrl+v", "cmd+v"]) {
        for (const state of ["readonly", "disabled"]) {
          const harness = makeHarness({ fieldValue: "", liveStates: ["focused", state] });
          expect(await harness.act({ ...conversation, action: { kind: "press", key } }), `${key} ${state}`).toMatchObject({ status: "refused", code: "element_not_found" });
          expect(harness.world.pressCalls).toEqual([]);
        }
      }
    });

    it("hands no answer what a password box holds, a screen step's included", async () => {
      const harness = makeHarness({ clickMode: "unsupported", change: (snapshot) => void Object.assign(composer(snapshot), { states: ["secure", "readonly"], value: "fake-secret", available_actions: ["Click"] }) });
      await readNow(harness);
      const answer = JSON.stringify(await harness.act({ ...conversation, action: { kind: "click", ref: "@s1:e2" } }));
      expect(answer.includes("fake-secret")).toBe(false);
    });

    it("judges a key into a box as it judges a write: not known when the box does not show it whole, never handed to the keyboard", async () => {
      const silent = makeHarness({ fieldValue: "", pressMode: "silent_noop" });
      expect(await silent.act({ ...conversation, action: { kind: "press", key: "ctrl+v" } })).toMatchObject({ status: "refused", code: "unconfirmed" });
      // The key went in, and the read after it shows the box cut: not known, never `ok`.
      const cut: Harness = makeHarness({ fieldValue: "", change: (snapshot) => void (cut.world.pressCalls.length > 0 && Object.assign(composer(snapshot), { subtree_truncated: true })) });
      expect(await cut.act({ ...conversation, action: { kind: "press", key: "a" } })).toMatchObject({ status: "refused", code: "unconfirmed" });
      // A read after it that stopped short elsewhere shows the box itself whole: the key is seen.
      const long: Harness = makeHarness({ fieldValue: "", change: (snapshot) => void (long.world.pressCalls.length > 0 && (snapshot.complete = false)) });
      expect(await long.act({ ...conversation, action: { kind: "press", key: "a" } })).toMatchObject({ status: "ok" });
    });

    it("gives Windows' fallback write only the act's time left", async () => {
      const clock = { now: 0 };
      const harness = makeHarness({ setValueMode: "unsupported", msaaMode: "no_match" }, "win32", clock);
      const view = await readNow(harness);
      clock.now = 1_000;
      // Each check before the write takes 1.5 s of the turn's 4 s: the write gets what is left of it, not 4 s of its own.
      harness.world.getCost = 1_500;
      await harness.act({ ...conversation, action: { kind: "fill", ref: refOf(view, "Message"), text: "x" } });
      expect(harness.world.msaaTimes.map((time) => time.ms <= 2_500)).toEqual([true]);
    });

    it("writes once into an empty box and keeps what it was given as it was", async () => {
      const text = "첫 줄\n\t둘째  줄 ";
      for (const world of [{}, { browser: true }]) {
        const harness = makeHarness(world);
        await readNow(harness);
        expect(await harness.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text } })).toMatchObject({ status: "ok", via: "set_value" });
        expect([harness.world.fieldValue, harness.world.writes]).toEqual([text, ["@s2:e2"]]);
      }
    });
  });

  it("never writes into or points at a button that also takes a value, named or found by itself", async () => {
    const pressable = (snapshot: AdSnapshot) => {
      const row = snapshot.tree.children!.find((node) => node.name === "Composer")!;
      row.children!.find((node) => node.ref_id?.endsWith(":e4"))!.available_actions = ["Click", "SetValue", "TypeText"];
    };
    for (const action of [{ kind: "type", ref: "@s1:e4", text: " " }, { kind: "fill", ref: "@s1:e4", text: " " }]) {
      const harness = makeHarness({ focus: "send", fieldValue: "x", typeMode: "unsupported", setValueMode: "unsupported", change: pressable }, "win32");
      await readNow(harness);
      expect(await harness.act({ ...conversation, action })).toMatchObject({ status: "refused", code: "element_not_found" });
      expect([harness.world.typeRefs, harness.world.writes, harness.world.msaaBounds]).toEqual([[], [], []]);
    }
    const focused = makeHarness({ focus: "send", change: pressable }, "win32");
    expect(await focused.act({ ...conversation, action: { kind: "type", text: "글" } })).toMatchObject({ status: "ok" });
    expect(focused.world.typeRefs).toEqual(["@s1:e2"]);
    // A text box is one whatever it is called; a control of no text role that sends is not.
    expect(isWritable({ role: "textfield", name: "Reply" })).toBe(true);
    expect(isWritable({ role: "combobox", available_actions: ["SetValue", "TypeText"] })).toBe(true);
    expect(isWritable({ role: "combobox", available_actions: ["Click", "SetValue"] })).toBe(false);
    expect(isWritable({ role: "group", name: "Send", available_actions: ["SetValue"] })).toBe(false);
  });

  for (const shape of ["a neighbour's bar under the same parent", "a bar of a list nested without a ref", "a twin that showed up later and stayed"]) {
    it(`never moves ${shape}`, async () => {
      const harness = makeHarness({
        scrollToMode: "unsupported",
        scrollContainerMode: "unsupported",
        change: (snapshot) => {
          const children = snapshot.tree.children!;
          const [messages, channels] = children as [AdNode, AdNode];
          if (shape.startsWith("a twin")) {
            channels.name = messages.name;
            if (snapshot.snapshot_id === "s1") children.splice(1, 1);
            else if (harness.world.scrolls.length > 0) children.shift();
            return;
          }
          messages.children = messages.children!.filter((node) => node.role !== "scrollbar");
          if (shape.startsWith("a neighbour")) children.push(channels.children!.pop()!);
          else {
            messages.children.push({ ...channels, ref_id: undefined });
            children.splice(1, 1);
          }
        },
      });
      await readNow(harness);
      await harness.act({ ...conversation, action: { kind: "scroll", ref: "@s1:e9" } });
      expect(harness.world.writes).toEqual([]);
    });
  }

  it("still scrolls a list by the bar of the pane it alone fills", () => {
    const list: AdNode = { role: "table", name: "Rows", bounds: { x: 0, y: 0, width: 300, height: 400 }, children: [{ role: "row", name: "far" }] };
    const bar: AdNode = { ref_id: "@s1:bar", role: "scrollbar", value: "0.0", bounds: { x: 290, y: 0, width: 10, height: 400 } };
    const pane: AdNode = { role: "scrollarea", ref_id: "@s1:pane", bounds: { x: 0, y: 0, width: 300, height: 400 }, children: [list, bar] };
    const tree: AdNode = { role: "window", children: [pane, { role: "list", name: "Other", bounds: { x: 400, y: 0, width: 100, height: 400 } }] };
    expect(findScrollbar(tree, list, "down")).toBe(bar);
    // The list has no ref of its own: its pane, which scrolls nothing else, is the one to scroll.
    expect(listAround(tree, list.children![0]!)).toEqual({ list, moved: pane });
    pane.children!.push({ role: "list", name: "Second", bounds: { x: 0, y: 200, width: 300, height: 200 } });
    expect(findScrollbar(tree, list, "down")).toBeNull();
    expect(listAround(tree, list.children![0]!)).toEqual({ list, moved: list });
  });

  it("writes and points only inside the window's frame as it is now, and tells a page's copy outside it apart", async () => {
    const away = makeHarness(
      {
        setValueMode: "unsupported",
        msaaMode: "no_match",
        change: (snapshot) => {
          composer(snapshot).bounds!.x = 1000;
        },
      },
      "win32",
    );
    await readNow(away);
    for (const action of [{ kind: "fill", ref: "@s1:e2", text: "x" }, { kind: "type", ref: `@s1:e2`, text: "x" }]) {
      expect(await away.act({ ...conversation, action })).toMatchObject({ status: "refused" });
    }
    expect([away.world.writes, away.world.typeRefs, away.world.msaaBounds]).toEqual([[], [], []]);
    // The window shrank since the read: the box the read placed inside it no longer is.
    const shrunk = makeHarness();
    await readNow(shrunk);
    shrunk.world.windows[0] = { ...WINDOW_SLACK, bounds: { x: 0, y: 0, width: 800, height: 520 } };
    expect(await shrunk.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "x" } })).toMatchObject({ status: "refused", code: "element_not_found" });
    expect(shrunk.world.writes).toEqual([]);
    // A control out of view, or a copy of one beside the window, is not pressed in the background either: it is scrolled to first.
    const button = (snapshot: AdSnapshot) => {
      snapshot.tree.children!.find((node) => node.name === "Composer")!.children![1]!.bounds!.y = 700;
    };
    const out = makeHarness({ change: button });
    await readNow(out);
    expect(await out.act({ ...conversation, action: { kind: "click", ref: "@s1:e3" } })).toMatchObject({ status: "refused", code: "element_not_found" });
    expect(out.world.clickCalls).toEqual([]);
    const box: AdNode = { ref_id: "@s1:a", role: "textfield", name: "Message", bounds: { x: 10, y: 10, width: 100, height: 20 } };
    const copy: AdNode = { ...box, ref_id: "@s1:b", bounds: { x: -10, y: 5, width: 100, height: 20 } };
    const frame = { x: 0, y: 0, width: 400, height: 400 };
    expect(findSameNode({ role: "window", children: [copy, box] }, box)).toBeUndefined();
    expect(findSameNode({ role: "window", children: [copy, box] }, box, frame)).toBe(box);
  });

  it("reaches what Chrome leaves as a sliver on the window's edge by its ref alone, and never points a screen step at it", async () => {
    // Measured in Chrome: a box scrolled past the top reads 1 high on the page's edge, unmarked; one below the view 0 high and `offscreen`.
    const sliver = (height: number, states: string[]) => (snapshot: AdSnapshot) => {
      for (const node of snapshot.tree.children!.find((part) => part.name === "Composer")!.children!) Object.assign(node, { bounds: { x: 20, y: 40, width: 147, height }, states });
    };
    for (const [over, height, answer, writes] of [
      [{}, 1, { status: "ok", via: "set_value" }, 1],
      [{ setValueMode: "unsupported" as const }, 1, { status: "refused", code: "element_not_found" }, 1],
      [{}, 0, { status: "refused", code: "element_not_found" }, 0],
    ] as const) {
      const harness = makeHarness({ ...over, change: sliver(height, height === 0 ? ["offscreen"] : []) });
      await readNow(harness);
      const result = await harness.act({ ...conversation, action: { kind: "fill", ref: "@s1:e2", text: "x" } });
      expect(result).toMatchObject(answer);
      expect(harness.world.writes).toHaveLength(writes);
      if (result.status === "refused") expect(result.nextAction).toContain("hide app scroll");
    }
  });

  // Round 2 of the review: one rule for every way a box gives its words, and for every read of a scroll.
  it("rebuilds a box only when its value, its insides and the read agree on all of it", () => {
    const run = (value: string): AdNode => ({ role: "statictext", value });
    for (const [box, read] of [
      [{ role: "edit", value: "a", children: [run("a")], children_count: 2, subtree_truncated: true }, { text: "a", read: true, exact: false }],
      // Whole, but the insides say more than the value does.
      [{ role: "edit", value: "a", children: [run("a"), run("b")] }, { text: "a", read: true, exact: false }],
      [{ role: "edit", value: "••", states: ["secure"] }, { text: "••", read: true, exact: false }],
      [{ role: "edit", value: "", states: ["secure"] }, { text: "", read: false, exact: false }],
      [{ role: "edit", value: "\n", children: [run("   ")] }, { text: "   ", read: true, exact: true }],
      [{ role: "edit", value: "ab", children: [run("a  b")] }, { text: "ab", read: true, exact: false }],
      [{ role: "edit", value: "a b", children: [run("ab")] }, { text: "a b", read: true, exact: false }],
      [{ role: "edit", value: "a b", children: [run("a b")] }, { text: "a b", read: true, exact: true }],
      // A text area's value with its line breaks, its insides one run a line.
      [{ role: "textarea", value: "one\ntwo", children: [run("one"), run("two")] }, { text: "one\ntwo", read: true, exact: true }],
      [{ role: "edit", value: "\n", children: [run("\n")] }, { text: "\n", read: true, exact: true }],
      // A value of spaces is what someone typed, not an editor's empty mark: the insides say something else.
      [{ role: "edit", value: "  ", children: [run("ab")] }, { text: "ab", read: true, exact: false }],
      [{ role: "edit", value: "   ", children: [run(" ")] }, { text: " ", read: true, exact: false }],
      [{ role: "edit", value: "  ", children: [run("  ")] }, { text: "  ", read: true, exact: true }],
    ] as [AdNode, ReturnType<typeof readBox>][]) {
      expect(readBox(box), JSON.stringify(box)).toEqual(read);
    }
  });

  it("writes over no box that gave only its first words or a mask, and keeps spaces that stand alone", async () => {
    const shapes: [string, (box: AdNode) => void, string, number][] = [
      ["ab", (box) => Object.assign(box, { value: "a", children: [{ role: "statictext", value: "a" }], children_count: 2, subtree_truncated: true }), "ab", 0],
      ["ab", (box) => Object.assign(box, { value: "••", states: ["focused", "secure"] }), "ab", 0],
      ["   ", (box) => Object.assign(box, { children: [{ role: "statictext", value: box.value }], value: "\n" }), "   z", 1],
    ];
    for (const [fieldValue, shape, after, writes] of shapes) {
      const harness = await wroteFirst(makeHarness(), fieldValue, { typeMode: "unsupported", change: (snapshot) => shape(composer(snapshot)) });
      // A password box goes by no name in a read: its ref is the read's own, the second element of the latest read.
      const view = await readNow(harness);
      await harness.act({ ...conversation, action: { kind: "type", ref: view.elements.find((element) => element.ref.endsWith(":e2"))!.ref, text: "z" } });
      expect([harness.world.fieldValue, harness.world.writes.length]).toEqual([after, writes]);
    }
  });

  it("writes over no box whose insides show spaces its value does not have yet", async () => {
    const harness = await wroteFirst(makeHarness(), "ab", { typeMode: "unsupported" });
    harness.world.change = (snapshot) => {
      // The operator adds two spaces once the typing failed: the page's runs show them, its value still the old words.
      if (harness.world.typeRefs.length > 0 && harness.world.writes.length === 0) harness.world.fieldValue = "a  b";
      Object.assign(composer(snapshot), { value: "ab", children: [{ role: "statictext", value: harness.world.fieldValue }] });
    };
    await typeInto(harness);
    expect([harness.world.writes, harness.world.fieldValue]).toEqual([[], "a  b"]);
  });

  // The recheck of 2026-12-15: the operator's edit showed in the value first, its runs still the old words.
  for (const [before, after] of [[" ", "   "], ["ab", "  "], ["ab", ""], ["ab", "a  b"], ["ab", "ab\n"]] as const) {
    it(`writes over no box whose value went from ${JSON.stringify(before)} to ${JSON.stringify(after)} while its insides still show the first`, async () => {
      const harness = await wroteFirst(makeHarness(), before, { typeMode: "unsupported" });
      harness.world.change = (snapshot) => {
        if (harness.world.typeRefs.length > 0 && harness.world.writes.length === 0) harness.world.fieldValue = after;
        Object.assign(composer(snapshot), { value: harness.world.fieldValue, children: [{ role: "statictext", value: before }] });
      };
      await typeInto(harness);
      expect([harness.world.writes, harness.world.fieldValue]).toEqual([[], after]);
    });
  }

  it("writes over no box whose first read was short, though the later ones are whole and say the same", async () => {
    // A box cut itself is unread; one read whole in a read that stopped short elsewhere holds the operator's words, which are asked about.
    for (const [short, code] of [[(snapshot: AdSnapshot) => void (snapshot.complete = false), "replaces_text"], [(snapshot: AdSnapshot) => void (composer(snapshot).subtree_truncated = true), "read_failed"]] as const) {
      const harness = makeHarness({
        ...typesUnsupported,
        change: (snapshot) => {
          if (harness.world.typeRefs.length === 0) short(snapshot);
        },
      });
      expect(await typeInto(harness)).toMatchObject({ status: "refused", code });
      expect([harness.world.writes, harness.world.typeRefs, harness.world.fieldValue]).toEqual([[], [], "ab"]);
    }
  });

  const scrollFar = async (change: (snapshot: AdSnapshot) => void, platform: NodeJS.Platform = "darwin") => {
    const harness = makeHarness({ scrollToMode: "unsupported", scrollContainerMode: "unsupported", change }, platform);
    await readNow(harness);
    const result = await harness.act({ ...conversation, action: { kind: "scroll", ref: "@s1:e9" } });
    return { result, world: harness.world };
  };

  it("ends a scroll once any read lost its list, even when a list of its name stands there after", async () => {
    const { result, world } = await scrollFar((snapshot) => {
      const children = snapshot.tree.children!;
      const [messages, channels] = children as [AdNode, AdNode];
      if (snapshot.snapshot_id === "s1") children.splice(1, 1);
      else if (snapshot.snapshot_id === "s2") children.splice(0, 2);
      else {
        channels.name = messages.name;
        children.shift();
      }
    });
    expect(result).toMatchObject({ status: "refused", code: "element_not_found" });
    expect([world.scrolls, world.writes]).toEqual([[], []]);
  });

  it("ends a scroll when the list in its pane was replaced, though the pane still stands", async () => {
    const { result, world } = await scrollFar((snapshot) => {
      const [messages, channels] = snapshot.tree.children as [AdNode, AdNode];
      const inside = snapshot.snapshot_id === "s1" ? messages : channels;
      const pane: AdNode = { ref_id: `@${snapshot.snapshot_id}:pane`, role: "scrollarea", name: "viewport", bounds: messages.bounds, children: [{ ...inside, ref_id: undefined, bounds: messages.bounds }] };
      snapshot.tree.children!.splice(0, 2, pane);
    });
    expect(result).toMatchObject({ status: "refused", code: "element_not_found" });
    expect([world.scrolls, world.writes]).toEqual([[], []]);
  });

  it("ends a scroll when its list left the pane, the pane came to scroll another too, or the list lost its place", async () => {
    for (const platform of ["darwin", "win32"] as const) {
      for (const change of [
        (pane: AdNode, list: AdNode, root: AdNode) => void (pane.children!.splice(0, 1), root.children!.push(list)),
        (pane: AdNode) => void pane.children!.push({ role: "table", name: "Second", bounds: { x: 20, y: 200, width: 300, height: 100 } }),
        (_pane: AdNode, list: AdNode) => void delete list.bounds,
      ]) {
        const { result, world } = await scrollFar((snapshot) => {
          const [messages] = snapshot.tree.children as [AdNode];
          const list: AdNode = { ...messages, ref_id: undefined, children: messages.children!.filter((node) => node.role !== "scrollbar") };
          const pane: AdNode = { ref_id: `@${snapshot.snapshot_id}:pane`, role: "scrollarea", name: "viewport", bounds: messages.bounds, children: [list] };
          snapshot.tree.children!.splice(0, 2, pane);
          if (snapshot.snapshot_id !== "s1") change(pane, list, snapshot.tree);
        }, platform);
        expect(result).toMatchObject({ status: "refused", code: "element_not_found" });
        expect([world.scrolls, world.writes, world.wheelPoints]).toEqual([[], [], []]);
      }
    }
  });

  it("sends no wheel and no point to the window's middle for a list whose place is not known", async () => {
    const { result, world } = await scrollFar((snapshot) => {
      const [messages] = snapshot.tree.children as [AdNode];
      messages.children = messages.children!.filter((node) => node.role !== "scrollbar");
      if (snapshot.snapshot_id !== "s1") delete messages.bounds;
    }, "win32");
    expect(result).toMatchObject({ status: "refused", code: "element_not_found" });
    expect(world.wheelPoints).toEqual([]);
  });

  it("says a press that ran without a visible effect is unconfirmed when no screen step can be pointed, so it is not pressed twice", async () => {
    const sliver = (snapshot: AdSnapshot) => {
      snapshot.tree.children!.find((part) => part.name === "Composer")!.children![1]!.bounds = { x: 640, y: 599, width: 40, height: 1 };
    };
    for (const [clickMode, code, clicks] of [["silent_noop", "unconfirmed", 1], ["unsupported", "element_not_found", 1]] as const) {
      const harness = makeHarness({ clickMode, change: sliver });
      await readNow(harness);
      expect(await harness.act({ ...conversation, action: { kind: "click", ref: "@s1:e3" } })).toMatchObject({ status: "refused", code });
      expect(harness.world.clickCalls).toHaveLength(clicks);
    }
  });

  it("types with no ref only into a page's box, never the browser's address bar", async () => {
    const harness = makeHarness({
      browser: true,
      focus: "none",
      change: (snapshot) => {
        composer(snapshot).bounds = { x: 20, y: 40, width: 147, height: 0 };
      },
    });
    expect(await harness.act({ ...conversation, action: { kind: "type", text: "글" } })).toMatchObject({ status: "refused", code: "element_not_found" });
    expect(harness.world.typeRefs).toEqual([]);
  });

  it("keeps a read within its cap when the window's own address alone would pass it, and says it was cut", async () => {
    const harness = makeHarness({
      browser: true,
      address: `https://a.test/${"x".repeat(262_144)}`,
      change: (snapshot) => {
        snapshot.app = "a".repeat(300_000);
      },
    });
    const view = await readNow(harness);
    expect(Buffer.byteLength(JSON.stringify(view))).toBeLessThanOrEqual(256 * 1024);
    expect(view.window.url).toMatch(/^https:\/\/a\.test\/x+…$/);
    expect(view.dropped.cut).toBeGreaterThanOrEqual(2);
    // A description past the cap by itself is an error, never an answer over it.
    expect(() => fitReadView({ ...view, readId: "r".repeat(300_000) }, 256 * 1024)).toThrow(AgentDesktopError);
    // What is in the window is still there: only the long words went.
    expect(view.elements.some((element) => element.name === "Message")).toBe(true);
  });
});

// Round 3 of #3993's review: what the operator allowed is what the real mouse acts on. The act host's own answer goes
// through the screen step on a fake desktop, and only the points handed to the mouse count.
describe("ActHost's request, run by the screen step the operator allowed", () => {
  const conversation = { conversationId: "thread:1" };
  const composerRow = (snapshot: AdSnapshot) => snapshot.tree.children!.find((node) => node.name === "Composer")!;

  /** Asks for `action`, lets the operator allow it, and runs it on the window as `change` left it meanwhile: the request, where the mouse acted and how it ended. */
  async function allowed(harness: Harness, action: Record<string, unknown>, change: (snapshot: AdSnapshot) => void = () => undefined, window: Partial<AdWindow> = {}, meanwhile: () => Promise<unknown> = async () => undefined) {
    ok(await harness.act({ ...conversation, action: { kind: "read" } }));
    const asked = await harness.act({ ...conversation, action });
    if (asked.status !== "needs_physical") throw new Error(`no screen request: ${JSON.stringify(asked).slice(0, 200)}`);
    const step = screenStep(asked.physical)!;
    await meanwhile();
    const mouse: number[][] = [];
    const tool: HeadedTool = {
      windows: async () => [{ ...WINDOW_SLACK, ...window, is_focused: true }],
      snapshot: async (id) => {
        const snapshot = buildSnapshot(harness.world, id);
        harness.world.change?.(snapshot);
        change(snapshot);
        return snapshot;
      },
      focusWindow: async () => undefined,
      moveCursor: async () => undefined,
      value: async () => null,
      click: async (point) => void mouse.push([point.x, point.y]),
      wheel: async (point) => void mouse.push([point.x, point.y]),
    };
    const outcome = await harness.host.exclusive(() => runScreenStep(step, tool, { hardToUndo: (at, snapshot, target, point, ask) => harness.host.hardToUndo(at, snapshot, target, point, ask), pictured: (held) => harness.host.pictured(held), cursor: () => ({ x: 2, y: 3, unit: "point" }), stop: { stopped: false, restoring: false } }));
    return { step, mouse, outcome };
  }

  const click = { kind: "click", ref: "@s1:e3" };
  const clickable = () => makeHarness({ clickMode: "unsupported" });

  it("clicks the control it asked about once, where it stands now", async () => {
    expect(await allowed(clickable(), click)).toMatchObject({ mouse: [[660, 520]], outcome: { outcome: "unconfirmed" } });
    // The window moved a little with everything in it: another screen than the one that was allowed.
    const moved = await allowed(clickable(), click, (snapshot) => {
      for (const node of composerRow(snapshot).children!) node.bounds = { ...node.bounds!, x: node.bounds!.x + 20 };
    }, { bounds: { x: 20, y: 0, width: 800, height: 600 } });
    expect(moved).toMatchObject({ mouse: [], outcome: { outcome: "failed", code: "target_moved", check: "frame" } });
  });

  const others: Record<string, [(snapshot: AdSnapshot) => void, Partial<AdWindow>?]> = {
    "the window's number is another app's": [() => undefined, { pid: 999 }],
    "a link of its name took its place": [(snapshot) => Object.assign(composerRow(snapshot).children![1]!, { role: "link", description: "Open another page" })],
    "its description changed": [(snapshot) => Object.assign(composerRow(snapshot).children![1]!, { description: "Stickers" })],
    "it went out of view and a link of its name stands there": [
      (snapshot) => {
        const row = composerRow(snapshot).children!;
        const button = row[1]!;
        row.push({ ...button, ref_id: "@s9:e88", role: "link", description: "Open another page" });
        Object.assign(button, { bounds: { ...button.bounds!, y: 599, height: 1 }, states: ["offscreen"] });
      },
    ],
    // The recheck of 2026-12-15: every one below was clicked through.
    "it is hidden": [(snapshot) => Object.assign(composerRow(snapshot).children![1]!, { states: ["hidden"] })],
    "it is invisible": [(snapshot) => Object.assign(composerRow(snapshot).children![1]!, { states: ["invisible"] })],
    "it is hidden and the send button stands in its place": [
      (snapshot) => {
        const [, button, send] = composerRow(snapshot).children!;
        button!.states = ["hidden"];
        send!.bounds = { ...button!.bounds! };
      },
    ],
    "a send button in a new dialog covers it": [
      (snapshot) => {
        const { bounds } = composerRow(snapshot).children![1]!;
        snapshot.tree.children!.push({ role: "dialog", bounds: { x: 600, y: 400, width: 200, height: 200 }, children: [{ ref_id: "@s9:e9", role: "button", name: "Send", available_actions: ["Click"], bounds: { ...bounds! } }] });
      },
    ],
    "the words of the row it is for are another's": [(snapshot) => Object.assign(snapshot.tree.children![0]!.children![0]!, { value: "another message" })],
    "what is selected in another list is another": [(snapshot) => Object.assign(snapshot.tree.children![0]!.children![0]!, { states: ["selected"] })],
    "it is gone and one of its kind stands elsewhere": [(snapshot) => Object.assign(composerRow(snapshot).children![1]!, { bounds: { x: 600, y: 520, width: 40, height: 40 } })],
  };
  for (const [what, [change, window]] of Object.entries(others)) {
    it(`clicks nothing when ${what} by the time it is allowed`, async () => {
      expect(await allowed(clickable(), click, change, window)).toMatchObject({ mouse: [], outcome: { outcome: "failed", code: "target_moved" } });
    });
  }

  it("clicks on when only what does not show changed: a copy beside the window, a hidden part, the browser's own bars", async () => {
    const beside = await allowed(clickable(), click, (snapshot) => {
      const button = composerRow(snapshot).children![1]!;
      snapshot.tree.children!.push({ ...button, ref_id: "@s9:e8", bounds: { ...button.bounds!, x: 840 } }, { ...button, ref_id: "@s9:e7", states: ["hidden"], bounds: { ...button.bounds!, x: 310 } }, { role: "dialog", name: "Closed", states: ["hidden"], bounds: { x: 600, y: 400, width: 200, height: 200 } });
    });
    expect(beside.mouse).toEqual([[660, 520]]);
    // The tab strip's figures change with every read.
    const browser = await allowed(makeHarness({ clickMode: "unsupported", browser: true }), click);
    expect(browser.mouse).toEqual([[660, 520]]);
  });

  it("clicks nothing on another of its name it would reach step by step, half a box at a time", async () => {
    const harness = makeHarness({
      clickMode: "unsupported",
      change: (snapshot) => {
        composerRow(snapshot).bounds!.height = 80;
        if (harness.world.clickCalls.length > 0) composerRow(snapshot).children![1]!.bounds!.y = 520;
      },
    });
    const { step, mouse } = await allowed(harness, click, (snapshot) => {
      const button = composerRow(snapshot).children![1]!;
      snapshot.tree.children!.push({ ...button, ref_id: "@s9:e8", bounds: { ...button.bounds!, y: 540 } });
      Object.assign(button, { bounds: { ...button.bounds!, y: 599, height: 1 }, states: ["offscreen"] });
    });
    expect([step.point.y, mouse]).toEqual([540, []]);
  });

  // Review S1 of round 1: what shows is the same, but a hidden part that went made the button's place the next one's, so
  // a dialog over the point that was allowed was looked for over the other's.
  it("clicks nothing when a hidden part beside it went and something stands over the point that was allowed", async () => {
    for (const went of [false, true]) {
      const row = (snapshot: AdSnapshot) => snapshot.tree.children!.find((node) => node.role === "webarea")!.children!.find((node) => node.name === "Composer")!;
      const harness = makeHarness({ browser: true, clickMode: "unsupported", sendName: "Settings", change: (snapshot) => void row(snapshot).children!.splice(1, 0, { role: "group", states: ["hidden"] }) });
      const { mouse, outcome } = await allowed(harness, click, (snapshot) => {
        if (went) row(snapshot).children!.splice(1, 1);
        const bounds = { x: 640, y: 500, width: 40, height: 40 };
        snapshot.tree.children!.push({ role: "dialog", bounds, children: [{ role: "button", name: "Send", available_actions: ["Click"], bounds }] });
      });
      expect([mouse, outcome.code]).toEqual([[], "target_moved"]);
    }
    const alike = makeHarness({ browser: true, clickMode: "unsupported", sendName: "Settings" });
    expect((await allowed(alike, click, (snapshot) => void snapshot.tree.children!.find((node) => node.role === "webarea")!.children![2]!.children!.unshift({ role: "group", states: ["hidden"] }))).mouse).toEqual([]);
  });

  // The screen step judges by what its click reaches, as the act host does.
  it("clicks on beside words the page's click does not reach, and nothing once a box beside it holds some", async () => {
    const native = (value: string): AdNode => ({ role: "textfield", name: "Native input", value, available_actions: ["Click", "TypeText"], bounds: { x: 5, y: 550, width: 600, height: 40 } });
    const apart = await allowed(makeHarness({ clickMode: "unsupported", browser: true }), click, (snapshot) => void snapshot.tree.children!.push(native("앱의 초안")));
    expect(apart.mouse).toEqual([[660, 520]]);
    const row = (snapshot: AdSnapshot) => snapshot.tree.children!.find((node) => node.role === "webarea")!.children!.find((node) => node.name === "Composer")!;
    const beside = await allowed(makeHarness({ clickMode: "unsupported", browser: true }), click, (snapshot) => void (row(snapshot).children![0]!.value = "그 사이 쓴 글"));
    expect([beside.mouse, beside.outcome.code]).toEqual([[], "target_moved"]);
  });

  const drafts: Record<string, (snapshot: AdSnapshot) => void> = {
    "spaces alone in the box": (snapshot) => void (composerRow(snapshot).children![0]!.value = "   "),
    "words in the app's own box beside the page it shows": (snapshot) => {
      composerRow(snapshot).children![0]!.value = "q";
      snapshot.tree.children!.push({ role: "webarea", bounds: { x: 0, y: 0, width: 800, height: 450 }, children: [] });
    },
    "an address alone in the app's own box under the page it shows": (snapshot) => {
      Object.assign(composerRow(snapshot), { role: "toolbar" }).children![0]!.value = "https://example.test/a";
      snapshot.tree.children!.push({ role: "webarea", bounds: { x: 0, y: 0, width: 800, height: 450 }, children: [] });
    },
    "an address alone in the app's own box above the page it shows": (snapshot) => {
      Object.assign(composerRow(snapshot).children![0]!, { value: "https://example.test/a", bounds: { x: 20, y: 0, width: 600, height: 30 } });
      snapshot.tree.children!.push({ role: "webarea", bounds: { x: 0, y: 30, width: 800, height: 450 }, children: [] });
    },
    "the window around a page cut short": (snapshot) => {
      snapshot.tree.subtree_truncated = true;
      snapshot.tree.children!.push({ role: "webarea", bounds: { x: 0, y: 0, width: 800, height: 450 }, children: [] });
    },
    "a box beside the page that cannot be read": (snapshot) => {
      delete composerRow(snapshot).children![0]!.value;
      snapshot.tree.children!.push({ role: "webarea", bounds: { x: 0, y: 0, width: 800, height: 450 }, children: [] });
    },
  };
  for (const [what, change] of Object.entries(drafts)) {
    it(`clicks nothing beside ${what}`, async () => {
      // What is written beside it meanwhile makes it another screen; an address in a toolbar box reads as another page's too.
      expect(await allowed(clickable(), click, change)).toMatchObject({ mouse: [], outcome: { outcome: "failed", code: expect.stringMatching(/target_moved|target_changed/) } });
    });
  }

  // Told when it asks, so the operator is not asked for a step Hide would then not do.
  const unaskable: Record<string, [(snapshot: AdSnapshot) => void, string]> = {
    "a dialog stands over it": [(snapshot) => void snapshot.tree.children!.push({ role: "dialog", bounds: { x: 600, y: 400, width: 200, height: 200 } }), "element_not_found"],
    "another of its name shows too": [(snapshot) => void snapshot.tree.children!.push({ ...composerRow(snapshot).children![1]!, ref_id: "@s9:e8", bounds: { x: 310, y: 500, width: 40, height: 40 } }), "element_not_found"],
    "a send button is drawn over all of it": [(snapshot) => void (composerRow(snapshot).children![1]!.children = [{ role: "button", name: "Send", bounds: { x: 640, y: 500, width: 40, height: 40 } }]), "send_by_user"],
    // Reviews S4 and S5 of round 1.
    "what holds it shows one unit of it": [(snapshot) => void (composerRow(snapshot).bounds!.width = 621), "element_not_found"],
    "the place of the pane that scrolls it is not known": [(snapshot) => void (composerRow(snapshot).children![1] = { role: "scrollarea", children: [{ role: "group", bounds: { x: 640, y: 500, width: 40, height: 40 }, children: [composerRow(snapshot).children![1]!] }] }), "element_not_found"],
    "what holds it is hidden": [(snapshot) => void (composerRow(snapshot).states = ["hidden"]), "element_not_found"],
    "a send button in it stands at a place not known": [(snapshot) => void (composerRow(snapshot).children![1]!.children = [{ role: "button", name: "Send" }]), "send_by_user"],
    "another control stands at a part of it, where the click would go": [(snapshot) => void snapshot.tree.children!.push({ role: "group", name: "Veil", available_actions: ["Click"], bounds: { x: 655, y: 515, width: 10, height: 10 } }), "element_not_found"],
    "its middle is on no display": [(snapshot) => void ((snapshot.tree.bounds = { x: 0, y: 0, width: 1800, height: 600 }), snapshot.tree.children = [{ ...composerRow(snapshot), bounds: { x: 1020, y: 500, width: 760, height: 40 }, children: composerRow(snapshot).children!.map((node) => ({ ...node, bounds: { ...node.bounds!, x: node.bounds!.x + 1000 } })) }]), "element_not_found"],
  };
  for (const [what, [change, code]] of Object.entries(unaskable)) {
    it(`asks for no click when ${what}`, async () => {
      const harness = makeHarness({ clickMode: "unsupported", change, windows: [{ ...WINDOW_SLACK, bounds: { x: 0, y: 0, width: 1800, height: 600 } }, WINDOW_CALENDAR] });
      ok(await harness.act({ ...conversation, action: { kind: "read" } }));
      expect(await harness.act({ ...conversation, action: click })).toMatchObject({ status: "refused", code });
    });
  }

  /** The far row's list, which no ref names and fills the left of its pane alone. */
  const inPane = (snapshot: AdSnapshot) => {
    const [messages] = snapshot.tree.children as [AdNode];
    const list: AdNode = { ...messages, ref_id: undefined, bounds: { x: 20, y: 40, width: 220, height: 420 }, children: messages.children!.filter((node) => node.role !== "scrollbar") };
    snapshot.tree.children!.splice(0, 2, { ref_id: `@${snapshot.snapshot_id}:pane`, role: "scrollarea", name: "Viewport", bounds: messages.bounds, children: [list] });
  };
  const scrollable = () => makeHarness({ scrollToMode: "unsupported", scrollContainerMode: "unsupported", change: inPane });
  const scroll = { kind: "scroll", ref: "@s1:e9" };
  const paneOf = (snapshot: AdSnapshot) => snapshot.tree.children![0]!;

  it("turns the wheel over the list itself, not the middle of the pane around it", async () => {
    const { step, mouse } = await allowed(scrollable(), scroll);
    expect(step.point).toMatchObject({ x: 130, y: 250 });
    expect(mouse).toEqual([[130, 250]]);
  });

  const otherLists: Record<string, (snapshot: AdSnapshot) => void> = {
    "another list took the list's place in its pane": (snapshot: AdSnapshot) => void (paneOf(snapshot).children![0]!.name = "Channels"),
    "the list left its pane": (snapshot: AdSnapshot) => void snapshot.tree.children!.push(paneOf(snapshot).children!.pop()!),
    "the pane came to scroll another list too": (snapshot: AdSnapshot) => void paneOf(snapshot).children!.push({ role: "table", name: "Second", bounds: { x: 300, y: 40, width: 200, height: 400 } }),
    "the list is hidden": (snapshot: AdSnapshot) => void (paneOf(snapshot).children![0]!.states = ["hidden"]),
    "the pane has a part the read left out": (snapshot: AdSnapshot) => void (paneOf(snapshot).children_count = 2),
    "the read stopped short": (snapshot: AdSnapshot) => void (snapshot.complete = false),
    "a row of the list changed": (snapshot: AdSnapshot) => void (paneOf(snapshot).children![0]!.children![0]!.value = "another"),
    "where the list stands is not known": (snapshot: AdSnapshot) => void delete paneOf(snapshot).children![0]!.bounds,
  };
  for (const [what, change] of Object.entries(otherLists)) {
    it(`turns no wheel when ${what} by the time it is allowed`, async () => {
      expect(await allowed(scrollable(), scroll, change)).toMatchObject({ mouse: [], outcome: { outcome: "failed", code: "target_moved" } });
    });
  }

  // Review S5 of round 1: a press on what a send control holds reaches it, in the background too, and with Space.
  it("presses nothing drawn in a control that sends, whatever its role and whether its place is known", async () => {
    for (const around of [{ role: "button" }, { role: "link" }, { role: "group" }]) {
      for (const bounds of [undefined, { x: 640, y: 500, width: 40, height: 40 }]) {
        const harness = makeHarness({
          change: (snapshot) => {
            const row = composerRow(snapshot);
            const button = row.children![1]!;
            button.states = ["focused"];
            row.children![0]!.states = [];
            row.children![1] = { ...around, name: "Send", available_actions: ["Click"], children: [button], ...(bounds ? { bounds } : {}) };
          },
        });
        ok(await harness.act({ ...conversation, action: { kind: "read" } }));
        for (const action of [click, { kind: "press", key: "space" }]) expect(await harness.act({ ...conversation, action })).toMatchObject({ status: "needs_confirm", confirm: { kind: "send" } });
        expect([harness.world.clickCalls, harness.world.pressCalls]).toEqual([[], []]);
      }
    }
  });

  it("presses a button of a message whose own words speak of sending: a list's entry is named by what is in it", async () => {
    const entry = (over: Partial<AdNode> = {}) =>
      makeHarness({
        change: (snapshot) => {
          const row = composerRow(snapshot);
          const button = row.children![1]!;
          row.children![1] = { role: "listitem", name: "답장 보내 주세요", bounds: { ...row.bounds! }, children: [{ role: "statictext", value: "답장 보내 주세요" }, button], ...over };
        },
      });
    const harness = entry();
    ok(await harness.act({ ...conversation, action: { kind: "read" } }));
    expect(await harness.act({ ...conversation, action: click })).toMatchObject({ status: "ok" });
    // One whose own label is the act alone, or that says by its description that it sends, may send.
    for (const over of [{ available_actions: ["Click"], name: "보내기" }, { description: "Send" }]) {
      const said = entry(over);
      ok(await said.act({ ...conversation, action: { kind: "read" } }));
      expect(await said.act({ ...conversation, action: click })).toMatchObject({ status: "needs_confirm" });
    }
  });

  it("points at the middle of what its scrolling pane shows of a control, and at none of which it shows one unit", async () => {
    const clipped = (width: number) => (snapshot: AdSnapshot) => {
      const row = composerRow(snapshot);
      Object.assign(row, { role: "scrollarea", bounds: { x: 20, y: 500, width, height: 40 } });
    };
    const half = await allowed(makeHarness({ clickMode: "unsupported", change: clipped(640) }), click);
    expect(half.mouse).toEqual([[650, 520]]);
    const sliver = makeHarness({ clickMode: "unsupported", change: clipped(621) });
    ok(await sliver.act({ ...conversation, action: { kind: "read" } }));
    expect(await sliver.act({ ...conversation, action: click })).toMatchObject({ status: "refused", code: "element_not_found" });
  });

  // Review S4 of round 2: what holds the list inside its pane may show less of it than both do.
  it("turns the wheel only where the list shows in everything between it and its pane, posted in the background too", async () => {
    const held = (holder: Partial<AdNode>, deeper = false) => (snapshot: AdSnapshot) => {
      inPane(snapshot);
      const pane = paneOf(snapshot);
      const inner = deeper ? [{ role: "group", bounds: { x: 20, y: 40, width: 220, height: 420 }, children: pane.children! }] : pane.children!;
      pane.children = [{ role: "group", name: "Holder", children: inner, ...holder }];
    };
    const bounds = (width: number) => ({ bounds: { x: 20, y: 40, width, height: 420 } });
    for (const deeper of [false, true]) {
      for (const [holder, point] of [[bounds(220), [130, 250]], [bounds(40), [40, 250]], [bounds(1), null], [{}, null], [{ ...bounds(220), states: ["hidden"] }, null]] as [Partial<AdNode>, number[] | null][]) {
        const harness = makeHarness({ scrollToMode: "unsupported", scrollContainerMode: "unsupported", scrollbarMode: "unsupported", wheelMode: "silent_noop", change: held(holder, deeper) }, "win32");
        if (point) expect((await allowed(harness, scroll)).mouse).toEqual([point]);
        else {
          ok(await harness.act({ ...conversation, action: { kind: "read" } }));
          expect(await harness.act({ ...conversation, action: scroll })).toMatchObject({ status: "refused", code: "element_not_found" });
        }
        expect(harness.world.wheelPoints.map(({ x, y }) => [x, y])).toEqual(point ? [point] : []);
      }
    }
  });

  it("scrolls on whatever a box of the window holds, and after a write there: a wheel sends nothing", async () => {
    const harness = scrollable();
    const { mouse } = await allowed(harness, scroll, (snapshot) => void (composerRow(snapshot).children![0]!.value = "x"), {}, () => harness.act({ conversationId: "thread:2", turn: 1, action: { kind: "type", text: "x" } }));
    expect(mouse).toEqual([[130, 250]]);
  });

  // Rounded to the middle, one unit showing puts the mouse on its far edge, in what stands beside it.
  for (const platform of ["darwin", "win32"] as const) {
    it(`turns no wheel, real or posted, at a list that shows one unit in its pane or its window (${platform})`, async () => {
      const narrow = (snapshot: AdSnapshot) => {
        inPane(snapshot);
        Object.assign(paneOf(snapshot).children![0]!, { bounds: { x: 719, y: 40, width: 220, height: 420 } });
      };
      const low = (snapshot: AdSnapshot) => {
        const [messages] = snapshot.tree.children as [AdNode];
        messages.bounds = { x: 20, y: 599, width: 700, height: 420 };
        messages.children = messages.children!.filter((node) => node.role !== "scrollbar");
        snapshot.tree.children!.splice(1, 1);
      };
      for (const change of [narrow, low]) {
        const harness = makeHarness({ scrollToMode: "unsupported", scrollContainerMode: "unsupported", scrollbarMode: "unsupported", wheelMode: "silent_noop", change }, platform);
        ok(await harness.act({ ...conversation, action: { kind: "read" } }));
        expect(await harness.act({ ...conversation, action: scroll })).toMatchObject({ status: "refused", code: "element_not_found" });
        expect(harness.world.wheelPoints).toEqual([]);
      }
    });
  }
});

it("tells words put in at one place from any other change", () => {
  for (const [before, typed, now, only] of [
    ["", "글", "글", true],
    ["가나다", "라", "가나다라", true],
    ["가나다", "라", "가라나다", true],
    ["aaa", "a", "aaaa", true],
    ["abab", "ab", "ababab", true],
    ["가나다", "라", "가너다라", false],
    ["가나다", "라", "라나다라", false],
    ["가나다", "라", "가나다라마", false],
    ["가나", "나라", "가나라나", true],
  ] as const) expect(insertedInto(before, typed, now), `${before}+${typed}=${now}`).toBe(only);
});

// What a confirmed step does to a fake app that counts every message it received.
describe("a step the operator confirmed", () => {
  const conversation = { conversationId: "thread:1" };
  const chat = (over: Partial<FakeWorld> = {}, platform: NodeJS.Platform = "darwin") => makeHarness({ fieldValue: "내일 봐요", mine: over.fieldValue ?? "내일 봐요", ownValue: "words", sendName: "전송", rowOutsideList: true, ...over }, platform);
  const asks = async (harness: Harness, action: (view: ActReadView) => object = (view) => ({ kind: "click", ref: refOf(view, "전송") })): Promise<ActConfirm> => {
    const { read } = ok(await harness.act({ ...conversation, action: { kind: "read" } }));
    const result = await harness.act({ ...conversation, action: action(read) });
    if (result.status !== "needs_confirm") throw new Error(`not asked: ${JSON.stringify(result).slice(0, 200)}`);
    expect([harness.world.clickCalls.length, harness.world.pressCalls.length]).toEqual([0, 0]);
    return result.confirm;
  };
  const confirmed = (harness: Harness, asked: ActConfirm, begin: () => boolean = () => true) => harness.host.exclusive(() => harness.host.confirmed(asked, conversation.conversationId, begin));
  const received = (harness: Harness) => harness.world.messages.length - 1;

  // The agent, not Hide, tells whether it went: Hide presses once, reads the window once and returns, with no wait for proof.
  it("sends once by its button, a Return in its box too, reads the window once after it and returns, and never presses it again", async () => {
    // A key reaches no app's window in the background: a Return beside the one send button is that button's press, asked as the same one card.
    for (const action of [undefined, () => ({ kind: "press", key: "return" })]) {
      const harness = chat();
      const asked = await asks(harness, action);
      expect(asked).toMatchObject({ kind: "send", press: { kind: "click" }, texts: [{ name: "Message", text: "내일 봐요" }], whole: true, windowTitle: "Self DM" });
      let after = 0;
      harness.world.change = () => void (harness.world.clickCalls.length > 0 && (after += 1));
      const began: string[] = [];
      const begin = () => (began.push(`${harness.world.clickCalls.length + harness.world.pressCalls.length} pressed`), began.length === 1);
      const outcome = await confirmed(harness, asked, begin);
      expect(outcome).toMatchObject({ outcome: "done", did: expect.stringContaining("pressed once") });
      expect(outcome.still).toBeUndefined();
      expect([received(harness), harness.world.clickCalls.length, harness.world.pressCalls.length, after, began]).toEqual([1, 1, 0, 1, ["0 pressed"]]);
      // What Hide was told to send is gone, so nothing there is held back any more.
      expect(JSON.stringify(harness.events)).not.toContain("내일 봐요");
      // The agent's next read is the fresh one that shows it.
      expect(JSON.stringify(ok(await harness.act({ ...conversation, action: { kind: "read" } })).read)).toContain("내일 봐요");
      // The same step allowed again presses nothing.
      expect((await confirmed(harness, asked, begin)).outcome).toBe("failed");
      expect([received(harness), harness.world.clickCalls.length]).toEqual([1, 1]);
    }
  });

  it("presses nothing once the text, the room, the window or the button is another than the one shown, and says which", async () => {
    const changes: Record<string, [(world: FakeWorld) => void, string]> = {
      "the text": [(world) => void (world.fieldValue = "내일 봐요!"), "text"],
      "a space in it": [(world) => void (world.fieldValue = "내일  봐요"), "text"],
      "the room": [(world) => void (world.windows = [{ ...WINDOW_SLACK, title: "다른 사람" }, WINDOW_CALENDAR]), "room"],
      "the window": [(world) => void (world.windows = [WINDOW_CALENDAR]), "window"],
      "its number, another app's now": [(world) => void (world.windows = [{ ...WINDOW_SLACK, pid: 999 }]), "window"],
      "the button's words": [(world) => void (world.sendName = "모두에게 전송"), "control"],
      "the box": [(world) => void (world.composerGone = true), "text"],
      "a read that stopped short": [(world) => void (world.change = (snapshot) => void (snapshot.complete = false)), "unread"],
      "the feature, off now": [(world) => void (world.on = false), "off"],
    };
    for (const [what, [change, code]] of Object.entries(changes)) {
      const harness = chat();
      const asked = await asks(harness);
      change(harness.world);
      let began = false;
      expect(await confirmed(harness, asked, () => (began = true)), what).toMatchObject({ outcome: "failed", code });
      expect([received(harness), harness.world.clickCalls.length, began], what).toEqual([0, 0, false]);
    }
  });

  it("presses nothing when the box says other words at the last moment, or the start could not be written down", async () => {
    const late = chat();
    const asked = await asks(late);
    // The read right before it still has the words; the one in the same turn as the press has others.
    late.world.change = () => void (late.world.fieldValue = "그 사이 고친 글");
    expect(await confirmed(late, asked)).toMatchObject({ outcome: "failed", code: "text" });
    // So has the fifth box of a form, and one whose words are only in what is inside it.
    for (const inside of [false, true]) {
      const values = ["하나", "둘", "셋", "넷", "다섯"];
      let reads = 0;
      const form: Harness = makeHarness({ focus: "none", change: (snapshot) => {
        reads += 1;
        // Two reads before the operator is asked, one right before the press, then the one in its own turn.
        const now = reads > 3 ? [...values.slice(0, 4), "여섯"] : values;
        snapshot.tree.children = [{ role: "form", bounds: { x: 0, y: 0, width: 600, height: 500 }, children: [...now.map((value, n): AdNode => ({ ref_id: `@x:b${n}`, role: "textfield", name: `칸 ${n}`, ...(inside && n === 4 ? { children: [{ role: "statictext", value }] } : { value }), available_actions: ["SetValue", "TypeText"], bounds: { x: 0, y: n * 40, width: 300, height: 30 } })), { ref_id: "@x:go", role: "button", name: "제출", available_actions: ["Click"], bounds: { x: 0, y: 300, width: 80, height: 30 } }] }];
      } });
      const card = await asks(form, () => ({ kind: "click", ref: "@x:go" }));
      expect(card.texts.map((one) => one.text)).toEqual(values);
      expect(await confirmed(form, card), String(inside)).toMatchObject({ outcome: "failed", code: "text" });
      expect(form.world.clickCalls).toEqual([]);
    }
    const unwritten = chat();
    expect(await confirmed(unwritten, await asks(unwritten), () => false)).toMatchObject({ outcome: "failed", code: "unrecorded" });
    expect([received(late), received(unwritten)]).toEqual([0, 0]);
  });

  it("returns after its one read whatever the window shows then, and says when nothing around the press changed", async () => {
    const cases: Record<string, [(world: FakeWorld) => void, boolean]> = {
      "the box emptied and someone else's line": [(world) => void ((world.fieldValue = ""), world.messages.push("네 알겠어요")), false],
      "nothing at all": [() => undefined, true],
    };
    for (const [what, [pressed, still]] of Object.entries(cases)) {
      const harness = chat({ sendMovesFocusOnly: true });
      const asked = await asks(harness);
      let after = 0;
      harness.world.change = () => void (harness.world.clickCalls.length > 0 && (after += 1));
      Object.defineProperty(harness.world, "focus", { get: () => "field", set: () => pressed(harness.world) });
      const outcome = await confirmed(harness, asked);
      expect([outcome.outcome, outcome.still ?? false, harness.world.clickCalls.length, after], what).toEqual(["done", still, 1, 1]);
    }
  });

  it("presses once though its answer is lost or it shows nothing, and never by a second way", async () => {
    for (const [over, platform, outcome] of [[{ clickMode: "silent_noop" }, "darwin", "done"], [{ clickMode: "silent_noop", postMode: "took" }, "win32", "done"], [{ clickMode: "unverified_but_applied" }, "win32", "unconfirmed"]] as const) {
      const harness = chat(over, platform);
      expect(await confirmed(harness, await asks(harness)), outcome).toMatchObject({ outcome });
      expect([harness.world.clickCalls.length, harness.world.posted.length]).toEqual([1, 0]);
    }
  });

  it("hands the last press to the person where only the real mouse would reach it, and goes by the window's own event where its kind takes one", async () => {
    const mac = chat({ clickMode: "unsupported" });
    expect(await confirmed(mac, await asks(mac))).toMatchObject({ outcome: "failed", code: "by_hand" });
    const none = chat({ clickMode: "unsupported", postMode: "kind" }, "win32");
    expect(await confirmed(none, await asks(none))).toMatchObject({ outcome: "failed", code: "by_hand" });
    const posted = chat({ clickMode: "unsupported", postMode: "silent" }, "win32");
    let starts = 0;
    expect(await confirmed(posted, await asks(posted), () => ((starts += 1), true))).toMatchObject({ outcome: "done", still: true });
    expect([posted.world.posted.length, starts]).toEqual([1, 1]);
    // What an allowed step taught of the app is counted as any other's, once; one that worked or was dropped is not.
    const counted = (harness: Harness) => harness.learned.map(tryOf).filter((one) => one !== null);
    expect([counted(mac), counted(posted)]).toEqual([[{ action: "click", kind: "button", byHand: true }], [{ action: "click", kind: "button", byHand: false }]]);
    const went = chat();
    expect(await confirmed(went, await asks(went))).toMatchObject({ outcome: "done" });
    const gone = chat();
    const asked = await asks(gone);
    gone.world.fieldValue = "다른 글";
    expect(await confirmed(gone, asked)).toMatchObject({ outcome: "failed", code: "text" });
    expect([counted(went), counted(gone)]).toEqual([[], []]);
  });

  it("goes by the window's title of each moment: a room that changed with its title alone gets no second way", async () => {
    const other = [{ ...WINDOW_SLACK, title: "다른 사람" }, WINDOW_CALENDAR];
    const refusedFirst = chat({ clickMode: "unsupported", postMode: "took" }, "win32");
    const asked = await asks(refusedFirst);
    refusedFirst.world.change = () => void (refusedFirst.world.clickCalls.length > 0 && (refusedFirst.world.windows = other));
    expect(await confirmed(refusedFirst, asked)).toMatchObject({ outcome: "failed", code: "room" });
    expect(refusedFirst.world.posted).toEqual([]);
    // The second way holds the words in the very turn it goes, after the arrow was drawn.
    const edited = chat({ clickMode: "unsupported", postMode: "took" }, "win32");
    const draft = await asks(edited);
    let reads = 0;
    edited.world.change = () => void (edited.world.clickCalls.length > 0 && (reads += 1) > 1 && (edited.world.fieldValue = "그 사이 고친 글"));
    expect(await confirmed(edited, draft)).toMatchObject({ outcome: "failed", code: "text" });
    expect(edited.world.posted).toEqual([]);
    const moved = chat();
    const card = await asks(moved);
    moved.world.change = () => void (moved.world.clickCalls.length > 0 && (moved.world.windows = other));
    expect(await confirmed(moved, card)).toMatchObject({ outcome: "done" });
    expect(received(moved)).toBe(1);
  });

  it("keeps nothing of a conversation whose words were sent", async () => {
    const harness = chat({ fieldValue: "" });
    for (let n = 0; n < 3; n += 1) {
      harness.world.mine = `글 ${n}`;
      const by = { conversationId: `thread:${n + 10}`, turn: 1 };
      const { read } = ok(await harness.act({ ...by, action: { kind: "read" } }));
      ok(await harness.act({ ...by, action: { kind: "fill", ref: refOf(read, "Message"), text: `글 ${n}` } }));
      const now = ok(await harness.act({ ...by, action: { kind: "read" } })).read;
      const result = await harness.act({ ...by, action: { kind: "click", ref: refOf(now, "전송") } });
      if (result.status !== "needs_confirm") throw new Error(result.status);
      expect(await harness.host.exclusive(() => harness.host.confirmed(result.confirm, by.conversationId, () => true))).toMatchObject({ outcome: "done" });
    }
    expect((harness.host as unknown as { locks: Map<string, unknown> }).locks.size).toBe(0);
  });

  it("never has Windows press an allowed row with the real mouse: the window's own event goes, checked and counted once, or the person", async () => {
    const run = async (role: string, postMode: FakeWorld["postMode"]) => {
      const harness: Harness = makeHarness({ focus: "none", clickMode: "silent_noop", postMode, change: (snapshot) => void (snapshot.tree.children = [{ ref_id: "@x:row", role, name: "대화 삭제", available_actions: ["Click"], bounds: { x: 20, y: 100, width: 400, height: 30 } }]) }, "win32");
      let starts = 0;
      const ended = await confirmed(harness, await asks(harness, () => ({ kind: "click", ref: "@x:row" })), () => ((starts += 1), true));
      return [ended.outcome, ended.code, harness.world.clickCalls.length, harness.world.posted.length, starts];
    };
    for (const role of ["option", "row", "cell", "treeitem"]) {
      expect(await run(role, "silent"), role).toEqual(["done", undefined, 0, 1, 1]);
      expect(await run(role, "kind"), role).toEqual(["failed", "by_hand", 0, 1, 1]);
    }
    expect(await run("button", "took")).toEqual(["done", undefined, 1, 0, 1]);
  });

  // Review round 4: what a click by place would land on, and the way a press may go, are told by the last read alone.
  it("posts no click on a row whose inner button is another by then, and gives the reader no entry Windows would press with the mouse by then", async () => {
    const row = (name: string, more: Partial<AdNode>): AdNode => ({ ref_id: "@x:row", role: "option", name, available_actions: ["Click"], bounds: { x: 20, y: 100, width: 400, height: 30 }, ...more });
    const memo = (value: string): AdNode => ({ ref_id: "@x:memo", role: "textfield", name: "메모", value, available_actions: ["SetValue", "TypeText"], bounds: { x: 20, y: 20, width: 400, height: 30 } });
    const inner = (name: string): AdNode => ({ ref_id: "@x:in", role: "button", name, available_actions: ["Click"], bounds: { x: 20, y: 100, width: 400, height: 30 } });
    const run = async (draft: string, first: AdNode, then: AdNode, from: number) => {
      let reads = 0;
      const harness: Harness = makeHarness({ focus: "none", clickMode: "silent_noop", postMode: "silent", change: (snapshot) => {
        reads += 1;
        // Two reads before the operator is asked; then the one right before the press, and the one in its own turn.
        snapshot.tree.children = structuredClone([memo(draft), reads > 2 + from ? then : first]);
      } }, "win32");
      const asked = await asks(harness, () => ({ kind: "click", ref: "@x:row" }));
      expect([asked.label, asked.texts.map((one) => one.text)]).toEqual([first.name, [draft]]);
      const ended = await confirmed(harness, asked);
      return [ended.outcome, ended.code, harness.world.clickCalls.length, harness.world.posted.length];
    };
    const result = (children: AdNode[]) => row("결과 줄", { children });
    expect(await run("알림", result([inner("확인")]), result([inner("확인")]), 0)).toEqual(["done", undefined, 0, 1]);
    for (const then of [result([inner("취소")]), result([]), result([{ ...inner("확인"), bounds: { x: 20, y: 100, width: 80, height: 30 } }])]) {
      for (const from of [0, 1, 2]) expect(await run("알림", result([inner("확인")]), then, from), String(from)).toEqual(["failed", "control", 0, 0]);
    }
    for (const role of ["option", "treeitem"]) {
      const offers = (...available_actions: string[]) => row("보내기", { role, available_actions });
      expect(await run("내일 봐요", offers("Click", "Select"), offers("Click", "Select"), 0), role).toEqual(["done", undefined, 1, 0]);
      for (const from of [0, 1]) expect(await run("내일 봐요", offers("Click", "Select"), offers("Click"), from), `${role} ${from}`).toEqual(["done", undefined, 0, 1]);
    }
  });

  describe("when the app asks something of its own first", () => {
    const at = (y: number, x = 20, width = 500): AdRect => ({ x, y, width, height: 30 });
    type Asking = { says?: string[]; buttons?: string[]; change?: (dialog: AdNode, reads: number) => void; late?: true };
    const deleting = ({ says = ["정말 사진 2를 삭제할까요?"], buttons = ["확인", "취소"], change, late }: Asking = {}) => {
      let shown = 0;
      const harness: Harness = makeHarness({
        focus: "none",
        change: (snapshot) => {
          const { clickCalls } = harness.world;
          const gone = clickCalls.includes("@x:yes0");
          const row = (name: string, n: number): AdNode => ({ role: "row", bounds: at(40 + n * 40), children: [{ role: "statictext", value: name, bounds: at(40 + n * 40) }, { ref_id: `@x:del${n}`, role: "button", name: "삭제", available_actions: ["Click"], bounds: at(40 + n * 40, 540, 60) }] });
          snapshot.tree.children = [{ role: "table", name: "사진", bounds: { x: 0, y: 0, width: 640, height: 190 }, children: (gone ? ["사진 1", "사진 3"] : ["사진 1", "사진 2", "사진 3"]).map(row) }];
          if (clickCalls.length === 0 || gone) return;
          // One that draws a moment after the press: there only once the host waited after it.
          if (late && harness.world.naps.length === 0) return;
          shown += 1;
          const dialog: AdNode = { role: "sheet", bounds: { x: 200, y: 200, width: 300, height: 200 }, children: [...says.map((value, n) => ({ role: "statictext", value, bounds: at(210 + n * 30, 210, 200) })), ...buttons.map((name, n) => ({ ref_id: `@x:yes${n}`, role: "button", name, available_actions: ["Click"], bounds: at(330, 210 + n * 100, 80) }))] };
          change?.(dialog, shown);
          snapshot.tree.children.push(dialog);
        },
      });
      return harness;
    };
    const run = async (asking?: Asking) => {
      const harness = deleting(asking);
      const card = await asks(harness, () => ({ kind: "click", ref: "@x:del1" }));
      expect(card).toMatchObject({ kind: "delete", about: "사진 2", whole: true, texts: [] });
      harness.world.naps = [];
      return { harness, card, outcome: await confirmed(harness, card) };
    };

    it("answers it once as part of the same step, then reads once and returns", async () => {
      for (const says of [["정말 사진 2를 삭제할까요?"], ["‘사진 2’를 삭제할까요?", "되돌릴 수 없어요."], ["Are you sure you want to delete “사진 2”?", "This can’t be undone."]]) {
        const { harness, outcome } = await run({ says });
        expect(outcome, says[0]).toMatchObject({ outcome: "done", did: expect.stringContaining("the app's own question answered once") });
        expect(harness.world.clickCalls).toEqual(["@x:del1", "@x:yes0"]);
      }
    });

    it("answers one that draws a moment after the press, since the window is read once it settled", async () => {
      const { harness, outcome } = await run({ late: true });
      expect(outcome).toMatchObject({ outcome: "done", did: expect.stringContaining("the app's own question answered once") });
      expect(harness.world.clickCalls).toEqual(["@x:del1", "@x:yes0"]);
    });

    it("never goes on with a payment: the amount may be another, so its yes is a step of its own", async () => {
      for (const says of ["10,000원을 결제할까요?", "결제할까요?", "20,000원을 결제할까요?", "총 20,000원입니다. 계속할까요?"]) {
        const harness: Harness = makeHarness({
          focus: "none",
          change: (snapshot) => {
            snapshot.tree.children = [{ role: "statictext", value: "정가 20,000원", bounds: at(10) }, { ref_id: "@x:pay", role: "button", name: "10,000원 결제", available_actions: ["Click"], bounds: at(60, 20, 120) }];
            if (harness.world.clickCalls.length !== 1) return;
            snapshot.tree.children.push({ role: "sheet", bounds: { x: 200, y: 200, width: 300, height: 200 }, children: [{ role: "statictext", value: says, bounds: at(210, 210, 200) }, ...["확인", "취소"].map((name, n) => ({ ref_id: `@x:yes${n}`, role: "button", name, available_actions: ["Click"], bounds: at(330, 210 + n * 100, 80) }))] });
          },
        });
        expect(await confirmed(harness, await asks(harness, () => ({ kind: "click", ref: "@x:pay" }))), says).toMatchObject({ outcome: "unconfirmed", code: "opened" });
        expect(harness.world.clickCalls, says).toEqual(["@x:pay"]);
        ok(await harness.act({ ...conversation, action: { kind: "read" } }));
        expect(await harness.act({ ...conversation, action: { kind: "click", ref: "@x:yes0" } }), says).toMatchObject({ status: "needs_confirm", confirm: { kind: "pay" } });
      }
    });

    it("stays stopped once it was told to, though the switch is on again by then", async () => {
      const early = chat();
      const asked = await asks(early);
      let stopped = false;
      early.world.change = () => void (stopped = true);
      expect(await early.host.exclusive(() => early.host.confirmed(asked, conversation.conversationId, () => true, () => stopped))).toMatchObject({ outcome: "failed", code: "off" });
      const late: Harness = deleting({ change: () => void (stopped = true) });
      const card = await asks(late, () => ({ kind: "click", ref: "@x:del1" }));
      stopped = false;
      expect(await late.host.exclusive(() => late.host.confirmed(card, conversation.conversationId, () => true, () => stopped))).toMatchObject({ outcome: "unconfirmed" });
      expect([received(early), late.world.clickCalls]).toEqual([0, ["@x:del1"]]);
    });

    it("answers none once Ask with a hotkey is off, and presses nothing that was allowed before it", async () => {
      const harness: Harness = deleting({ change: () => void (harness.world.on = false) });
      expect(await confirmed(harness, await asks(harness, () => ({ kind: "click", ref: "@x:del1" })))).toMatchObject({ outcome: "unconfirmed" });
      expect(harness.world.clickCalls).toEqual(["@x:del1"]);
      const early = chat();
      const asked = await asks(early);
      early.world.change = () => void (early.world.on = false);
      expect(await confirmed(early, asked)).toMatchObject({ outcome: "failed", code: "off" });
      expect(received(early)).toBe(0);
    });

    it("answers none that names another item, has no one yes, asks about something else, or is not the same by the time of the press", async () => {
      const others: Record<string, Asking> = {
        "nothing of what": { says: ["정말 삭제할까요?"] },
        "the one and another": { says: ["사진 2와 사진 3을 삭제할까요?"] },
        "another item of the list": { says: ["사진 3을 삭제할까요?"] },
        "a name that stands nowhere else": { says: ["‘가족 앨범’을 삭제할까요?"] },
        "two that say yes": { buttons: ["확인", "계속"] },
        "no yes": { buttons: ["도움말", "취소"] },
        "something else": { says: ["12,000원을 결제할까요?"] },
        "everything": { says: ["모든 사진을 삭제할까요?"] },
        "more than the one": { says: ["사진 12장을 삭제할까요?"] },
        "an item that was not in the list": { says: ["사진 4를 삭제할까요?"] },
        "an item whose name holds the one's": { says: ["사진 22를 삭제할까요?"] },
        "a person in plain words": { says: ["이하나 대화를 삭제할까요?"] },
        // Review round 3: the one that was allowed named in words, and another one ticked beside it.
        "another item ticked beside it": { says: ["삭제할까요?", "사진 2"], change: (dialog) => void dialog.children!.push({ ref_id: "@x:more", role: "checkbox", name: "사진 3", states: ["checked"], available_actions: ["Click"], bounds: at(300, 210, 200) }) },
        "a setting of its own": { change: (dialog) => void dialog.children!.push({ ref_id: "@x:more", role: "checkbox", name: "휴지통도 비우기", bounds: at(300, 210, 200) }) },
        "a link": { change: (dialog) => void dialog.children!.push({ ref_id: "@x:more", role: "link", name: "사진 3", available_actions: ["Click"], bounds: at(300, 210, 200) }) },
        "an entry of a list": { change: (dialog) => void dialog.children!.push({ role: "list", bounds: at(300, 210, 200), children: [{ role: "listitem", name: "사진 3", bounds: at(300, 210, 200) }] }) },
        "a box": { change: (dialog) => void dialog.children!.push({ ref_id: "@x:more", role: "textfield", name: "이유", available_actions: ["SetValue"], bounds: at(300, 210, 200) }) },
        "another button": { buttons: ["확인", "취소", "자세히"] },
        "other words as soon as it stands": { change: (dialog, reads) => void (reads > 1 && (dialog.children![0]!.value = "사진 2 파일을 삭제할까요?")) },
        "other words by then": { change: (dialog, reads) => void (reads > 2 && (dialog.children![0]!.value = "사진 2를 삭제할까요?")) },
      };
      for (const [what, asking] of Object.entries(others)) {
        const { harness, outcome } = await run(asking);
        expect(outcome, what).toMatchObject({ outcome: "unconfirmed", code: "opened" });
        expect(harness.world.clickCalls, what).toEqual(["@x:del1"]);
        // A press on its yes later is a step of its own, asked anew.
        if (what === "another item of the list") {
          ok(await harness.act({ ...conversation, action: { kind: "read" } }));
          expect(await harness.act({ ...conversation, action: { kind: "click", ref: "@x:yes0" } })).toMatchObject({ status: "needs_confirm", confirm: { about: expect.stringContaining("사진 3") } });
        }
      }
    });
  });
});

describe("what an act tells of its app", () => {
  const conversation = { conversationId: "thread:1", turn: 1 };

  it("says the app, the kind of control and that the mouse was needed, for an element named or one Hide found", async () => {
    const harness = makeHarness({ clickMode: "unsupported", typeMode: "unsupported", setValueMode: "unsupported" });
    const view = ok(await harness.act({ ...conversation, action: { kind: "read" } })).read;
    const button = view.elements.find((element) => element.role === "button" && element.name !== "Send")!;
    expect((await harness.act({ ...conversation, action: { kind: "click", ref: button.ref } })).status).toBe("needs_physical");
    expect((await harness.act({ ...conversation, action: { kind: "type", text: "hello" } })).status).toBe("needs_physical");
    expect(harness.learned.map((one) => [one.app, tryOf(one)])).toEqual([
      ["Slack", null],
      ["Slack", { action: "click", kind: "button", byHand: true }],
      ["Slack", { action: "type", kind: "field", byHand: true }],
    ]);
  });

  it("counts nothing for a key that went into a password box, though it is never read back", async () => {
    const harness = makeHarness({ focus: "field", pressMode: "silent_noop", change: (snapshot) => void Object.assign(snapshot.tree.children!.find((node) => node.name === "Composer")!.children![0]!, { value: "", states: ["focused", "secure"] }) });
    ok(await harness.act({ ...conversation, action: { kind: "press", key: "ctrl+v" } }));
    expect(tryOf(harness.learned.at(-1)!)).toBeNull();
  });

  it("keeps a line for the app of the conversation's window, or of the one named, and reads no window for it", async () => {
    const harness = makeHarness();
    expect(await harness.act({ ...conversation, action: { kind: "note", text: "the + button opens a box" } })).toEqual({ status: "noted", changed: false, app: "Slack" });
    expect(await harness.act({ ...conversation, target: { app: "calendar" }, action: { kind: "note", text: "press tab after the title" } })).toMatchObject({ app: "Calendar" });
    expect(await harness.act({ ...conversation, picked: null, action: { kind: "note", text: "a line" } })).toMatchObject({ status: "refused", code: "no_target" });
    expect(harness.noted).toEqual([["Slack", "the + button opens a box"], ["Calendar", "press tab after the title"]]);
    expect(harness.host.getLatestReadId()).toBeNull();
    // What the line says is not in the log.
    expect(JSON.stringify(harness.events)).not.toContain("button opens");
  });

  it("takes no window of another app than the one named with it, for a line or a read", async () => {
    const harness = makeHarness();
    for (const action of [{ kind: "note", text: "a line" }, { kind: "read" }]) {
      expect(await harness.act({ ...conversation, target: { app: "Slack", windowId: "w-200" }, action })).toMatchObject({ status: "refused", code: "window_not_found" });
      expect((await harness.act({ ...conversation, target: { app: " calendar", windowId: "w-200" }, action })).status).not.toBe("refused");
    }
    expect(harness.noted).toEqual([["Calendar", "a line"]]);
  });

  it("tells the agent when a line could not be saved, and keeps none while Ask with a hotkey is off", async () => {
    const harness = makeHarness();
    harness.noting.saved = false;
    expect(await harness.act({ ...conversation, action: { kind: "note", text: "a line" } })).toMatchObject({ status: "refused", code: "host_unavailable", message: expect.stringContaining("notes file") });
    const off = makeHarness({ on: false });
    expect(await off.act({ ...conversation, action: { kind: "note", text: "a line" } })).toMatchObject({ status: "refused", code: "host_unavailable" });
    expect(off.noted).toEqual([]);
  });
});
