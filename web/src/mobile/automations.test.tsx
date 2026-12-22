// @vitest-environment jsdom
// An automation on the phone (docs/UI_BEHAVIOR.md, The phone app; PRD
// automations B34, B35; mission-131): no list of them, its lines of 내 차례 and
// 읽을 것, its page with the runs newest first, a press that reaches the
// computer once, and what stays when the computer cannot be reached. No button
// makes, edits or removes an automation.
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { importAppFirst } from "./appImport";
import type { PhoneAutomation, ServerFrame } from "./protocol";
import { openPairing, pairingPage } from "./pairingPage";
import { notice } from "../../test/notices";

/** The computer's notice list: its automations' items in the groups its core stands them in, 내 차례 counted as the core counts it. */
function notices(items: { id: string; kind: string; group: "needs_you" | "done" }[]): ServerFrame {
  return {
    type: "notices",
    items: items.map(({ id, kind, group }) => notice(kind, { kind: "automation", device: "mac", id }, group)),
    omitted: 0,
    needs_you: items.filter((item) => item.group === "needs_you").length,
  };
}

vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

class FakeSocket {
  static CONNECTING = 0;
  static OPEN = 1;
  static instances: FakeSocket[] = [];
  readyState = 1;
  sent: Record<string, unknown>[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  onerror: (() => void) | null = null;
  constructor() {
    FakeSocket.instances.push(this);
  }
  send(data: string) {
    this.sent.push(JSON.parse(data) as Record<string, unknown>);
  }
  close() {}
}

const ZONE = "UTC";
// 2026-11-19 08:00 UTC, a Thursday.
const NOW = Date.UTC(2026, 10, 19, 8, 0);
const HOUR = 3_600_000;

function automation(id: string, over: Partial<PhoneAutomation> = {}): PhoneAutomation {
  return {
    id,
    name: `Automation ${id}`,
    schedule: { kind: "weekdays", time: "09:00" },
    next_run_at_unix_ms: NOW + HOUR,
    running: false,
    unseen: 0,
    records: [],
    ...over,
  };
}

/** A phone paired and connected to a fake hided; `automations` is the first frame's list, or none for a Hide before automations. */
async function connect(automations: PhoneAutomation[] | null) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("WebSocket", FakeSocket);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  vi.useFakeTimers({ toFake: ["Date"], now: NOW });
  FakeSocket.instances = [];
  pairingPage();
  vi.resetModules();
  const { App } = await import("./App");
  const connection = await import("./connection");
  const { patch } = await import("./store");
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await openPairing(connection);
  // The sockets this test's app opened, read by their own handles: one a former test's app opens later is not this one's.
  const opened: FakeSocket[] = [];
  const pair = () => {
    const before = FakeSocket.instances.length;
    connection.pairNow();
    opened.push(FakeSocket.instances[before]!);
    return opened.at(-1)!;
  };
  let socket = pair();
  const serve = (frame: ServerFrame) => act(async () => socket.onmessage?.({ data: JSON.stringify(frame) }));
  const open = async () => {
    await act(async () => socket.onopen?.());
    await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off" });
    await serve({ type: "agents", groups: [], devices: [], interface_language: "en", color_theme: null });
  };
  await open();
  // The automations frame, and the notice list naming `asks` as automations stopped for a person when given.
  const list = async (items: PhoneAutomation[], asks?: string[]) => {
    await serve({ type: "automations", items, zone: ZONE });
    if (asks) await serve(notices(asks.map((id) => ({ id, kind: "automation_paused", group: "needs_you" }))));
  };
  if (automations) await list(automations);
  await act(async () => root.render(<App />));
  const q = (selector: string) => container.querySelector<HTMLElement>(selector);
  const click = (selector: string) => act(async () => q(selector)!.click());
  // Every press this phone sent, on any of its connections.
  const sent = () => opened.flatMap((one) => one.sent).filter((message) => message.type === "automation");
  const lose = () => act(async () => {
    socket.readyState = 3;
    socket.onclose?.();
  });
  /** The loss has lasted long enough to be said (`link.ts`; its timing is connection.test.ts's). */
  const lasts = () => act(async () => patch({ away: "reconnecting" }));
  /** The connection comes back, and hided sends the list as it is now. */
  const reconnect = async (items: PhoneAutomation[]) => {
    await act(async () => {
      socket = pair();
    });
    await open();
    await list(items);
  };
  /** A tapped notification of the automation, one of the ways its page opens now that the phone lists no automations (mission-131). */
  const openPage = (id: string) => act(async () => connection.openNoticed({ device_id: "hide:automation", pane_id: id }));
  return { container, connection, serve, list, q, click, sent, lose, lasts, reconnect, openPage, unmount: () => act(async () => {
    root.unmount();
    // Its retry timer would open a socket in the next test.
    connection.stop();
  }).then(() => container.remove()) };
}

importAppFirst(FakeSocket);

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("lists no automations: the 에이전트 tab has no 자동화 line and no screen lists them, while a notification still opens one's page", async () => {
  const { container, click, openPage, unmount } = await connect([automation("a"), automation("b")]);
  try {
    await click('[data-phone-tab="agents"]');
    expect([...container.querySelectorAll("[data-phone-tab]")].map((tab) => tab.getAttribute("data-phone-tab"))).toEqual(["agents", "missions", "prs"]);
    expect(container.querySelector("[data-phone-automations-line]")).toBeNull();
    expect(container.querySelector("[data-phone-automation]")).toBeNull();
    await openPage("a");
    expect(container.querySelector('[data-phone-automation-page="a"]')).not.toBeNull();
    // Its back returns to the screen it was opened over, the 에이전트 list, not to a list of automations.
    await click('[data-phone-back="automations"]');
    expect(container.querySelector('[data-phone-tabs="agents"]')).not.toBeNull();
    expect(container.querySelector("[data-phone-automation]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("opens an automation's runs newest first with their marks, tags and results, and closes the page when it leaves", async () => {
  const records: PhoneAutomation["records"] = [
    { kind: "run", number: 4, trigger: "manual", started_at_unix_ms: NOW - HOUR, state: "running", attempt: 2, unseen: false },
    { kind: "run", number: 3, trigger: "missed", started_at_unix_ms: NOW - 24 * HOUR, ended_at_unix_ms: NOW - 24 * HOUR + 12 * 60_000, state: "succeeded", attempt: 1, unseen: true, spend: { tokens: 12_340, micro_usd: 420_000, unpriced: false } },
    { kind: "skipped", at_unix_ms: NOW - 48 * HOUR, last_unix_ms: NOW - 48 * HOUR, count: 1, reason: { kind: "previous_running" } },
    { kind: "run", number: 2, trigger: "scheduled", started_at_unix_ms: NOW - 72 * HOUR, ended_at_unix_ms: NOW - 71 * HOUR, state: "failed", attempt: 3, unseen: false },
  ];
  const { container, list, openPage, unmount } = await connect([automation("a", { records, records_omitted: 30 })]);
  try {
    await openPage("a");
    const lines = [...container.querySelectorAll("[data-phone-automation-record]")].map((line) => [
      line.getAttribute("data-phone-automation-record-tone"),
      line.querySelector("[data-phone-automation-tag]")?.getAttribute("data-phone-automation-tag") ?? null,
      line.querySelector("[data-phone-automation-result]")!.textContent,
    ]);
    expect(lines).toEqual([
      ["running", "manual", "Try 2"],
      ["ok", "missed", "12m"],
      ["skipped", null, "Skipped · the last run was still going"],
      ["failed", null, "Failed · 3 tries"],
    ]);
    // B39: a run the ledger read says what it spent, in the desktop's words.
    expect([...container.querySelectorAll("[data-phone-automation-spend]")].map((line) => line.textContent)).toEqual(["12.3K tokens"]);
    expect(container.querySelector("[data-phone-automation-older]")!.getAttribute("data-phone-automation-older")).toBe("30");
    await list([]);
    expect(container.querySelector("[data-phone-automation-page]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("sends a press once under one request id, waits for hided's answer, and says why it was refused", async () => {
  const { container, serve, click, sent, openPage, unmount } = await connect([automation("a")]);
  try {
    await openPage("a");
    await click('[data-phone-automation-page] [data-phone-automation-press="run"]');
    const [first] = sent();
    expect(first).toMatchObject({ type: "automation", action: "run", id: "a" });
    // While hided has not answered, no second press goes out.
    expect((container.querySelector('[data-phone-automation-page] [data-phone-automation-press="pause"]') as HTMLButtonElement).disabled).toBe(true);
    await serve({ type: "automation_result", request_id: first!.request_id as string, action: "run", id: "a", ok: false, reason: "running" });
    // The refusal is one line under the page's buttons.
    expect(container.querySelector("[data-phone-automation-notice]")!.textContent).toBe("A run is already going.");
    // A refused press sent nothing the core kept, so the next one is a new press.
    await click('[data-phone-automation-page] [data-phone-automation-press="run"]');
    const second = sent()[1]!;
    expect(second.request_id).not.toBe(first!.request_id);
    expect(container.querySelector("[data-phone-automation-notice]")).toBeNull();
    await serve({ type: "automation_result", request_id: second.request_id as string, action: "run", id: "a", ok: true, reason: null });
    expect(container.querySelector("[data-phone-automation-notice]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("keeps the page dimmed under the unreachable line with its buttons off, and says a press in flight did not arrive", async () => {
  const { container, click, lose, lasts, openPage, unmount } = await connect([automation("a")]);
  try {
    await openPage("a");
    await click('[data-phone-automation-page] [data-phone-automation-press="pause"]');
    await lose();
    // A loss alone moves nothing; one that lasts (`link.ts`) dims the page under its line.
    expect(container.querySelector("[data-phone-unreachable], [aria-busy='true']")).toBeNull();
    await lasts();
    expect(container.querySelector("[data-phone-unreachable]")).not.toBeNull();
    expect([...container.querySelectorAll<HTMLButtonElement>("[data-phone-automation-press]")].every((button) => button.disabled)).toBe(true);
    expect(container.querySelector("[data-phone-automation-notice]")!.textContent).toBe("The computer can't be reached right now. Try again once connected.");
    expect(container.querySelector('[data-phone-automation-page="a"] [aria-busy="true"]')).not.toBeNull();
  } finally {
    await unmount();
  }
});

it("sends a press whose answer the lost connection took again under its id, and a press after the computer did it under a new one", async () => {
  const ran = (number: number): PhoneAutomation["records"][number] => ({ kind: "run", number, trigger: "manual", started_at_unix_ms: NOW - HOUR, ended_at_unix_ms: NOW - HOUR + 60_000, state: "succeeded", attempt: 1, unseen: false });
  const before = [automation("a", { records: [ran(3)] })];
  const { click, sent, lose, reconnect, serve, openPage, unmount } = await connect(before);
  try {
    await openPage("a");
    const run = '[data-phone-automation-page] [data-phone-automation-press="run"]';
    await click(run);
    await lose();
    // The computer had not taken it: the list comes back as it was, and the press again is the same press.
    await reconnect(before);
    await click(run);
    const [first, again] = sent();
    expect(again!.request_id).toBe(first!.request_id);
    await lose();
    // This time it ran: the list comes back with run 4, so the next press is a new one.
    await reconnect([automation("a", { records: [ran(4), ran(3)] })]);
    await click(run);
    const next = sent()[2]!;
    expect(next.request_id).not.toBe(first!.request_id);
    await serve({ type: "automation_result", request_id: next.request_id as string, action: "run", id: "a", ok: true, reason: null });
  } finally {
    await unmount();
  }
});

it("sends a new pause after one whose answer was lost took effect and was undone elsewhere", async () => {
  const on = [automation("a")];
  const { click, sent, lose, reconnect, list, openPage, unmount } = await connect(on);
  try {
    await openPage("a");
    await click('[data-phone-automation-page] [data-phone-automation-press="pause"]');
    await lose();
    // The pause landed, then the desktop turned it on again: the list is back where the press saw it.
    await reconnect([automation("a", { paused: { reason: "operator", at_unix_ms: NOW }, next_run_at_unix_ms: null })]);
    await list(on);
    await click('[data-phone-automation-page] [data-phone-automation-press="pause"]');
    const [first, second] = sent();
    expect(second!.request_id).not.toBe(first!.request_id);
  } finally {
    await unmount();
  }
});

it("draws an automation that stopped for a person as one line of 내 차례 with [다시 켜기], the tab's own press, counted on the 에이전트 tab", async () => {
  const signedOut = automation("signed-out", { name: "Sort issues", paused: { reason: "login_expired", at_unix_ms: NOW }, next_run_at_unix_ms: null });
  const { container, list, click, sent, unmount } = await connect(null);
  try {
    await list([automation("on"), signedOut], ["signed-out"]);
    const line = container.querySelector('[data-phone-group="needs_you"] [data-phone-automation-ask="signed-out"]')!;
    // `<name>` over `자동화 <why> · 고치고` and [다시 켜기] (Doop 01).
    expect([line.querySelector("[data-mark]")?.getAttribute("data-mark"), line.querySelector("[data-automation-mark]")?.getAttribute("data-automation-mark")]).toEqual(["turn", "repeat"]);
    expect(line.textContent).toBe("Sort issuesAutomations Signed out · fix it, thenTurn on again");
    expect(container.querySelector('[data-phone-group="needs_you"] [data-phone-group-count]')!.textContent).toBe("1");
    expect(container.querySelector('[data-phone-tab="agents"]')!.getAttribute("data-phone-tab-count")).toBe("1");
    await click('[data-phone-automation-ask="signed-out"] [data-phone-automation-press="resume"]');
    expect(sent()).toEqual([expect.objectContaining({ action: "resume", id: "signed-out" })]);
    // The line opens the automation's page.
    await click('[data-phone-automation-ask="signed-out"] [data-slot="row-overlay-button"]');
    expect(container.querySelector('[data-phone-automation-page="signed-out"]')).not.toBeNull();
    // Turned on again, the core takes the ask away and the line goes.
    await list([automation("on"), { ...signedOut, paused: undefined }], []);
    await click('[data-phone-back="automations"]');
    await click('[data-phone-tab="agents"]');
    expect(container.querySelector("[data-phone-automation-ask]")).toBeNull();
    expect(container.querySelector('[data-phone-group="needs_you"]')).toBeNull();
  } finally {
    await unmount();
  }
});

// mission-104 S-5: a once automation reads as its date with the clock mark, a
// done one comes after the rest, and the one whose run ended is a line of
// 읽을 것 until the core takes it away: a result to read, never the
// operator's turn, so 내 차례 and the agents tab do not count it (operator
// decision 2026-12-03).
// The phone places an automation's lines by the group its computer's core's notice list stands them in, a section of their own
// included, and the 에이전트 tab counts what the core counts (mission-135).
it("places a once automation's result in the group the core's notice list stands it in", async () => {
  const ended = automation("migration", {
    name: "Check migration", schedule: { kind: "once", date: "2026-11-19", time: "07:56" }, next_run_at_unix_ms: null, done: true, look_run: 1,
    records: [{ kind: "run", number: 1, trigger: "scheduled", started_at_unix_ms: NOW - 4 * 60_000, ended_at_unix_ms: NOW, state: "succeeded", attempt: 1, unseen: true }],
  });
  const { container, serve, unmount } = await connect(null);
  try {
    const placed = () => [...container.querySelectorAll("[data-phone-group]")].map((group) => [group.getAttribute("data-phone-group"), group.querySelector("[data-phone-automation-look]") ? group.querySelector("[data-mark]")?.getAttribute("data-mark") : null]);
    const count = () => container.querySelector('[data-phone-tab="agents"]')!.getAttribute("data-phone-tab-count");
    await serve({ type: "automations", items: [ended], zone: ZONE });
    await serve(notices([{ id: "migration", kind: "automation_look", group: "needs_you" }]));
    expect(placed()).toEqual([["needs_you", "turn"]]);
    expect(count()).toBe("1");
    await serve(notices([{ id: "migration", kind: "automation_look", group: "done" }]));
    expect(placed()).toEqual([["done", "done"]]);
    expect(count()).toBeNull();
    // No later frame, of the missions, the bots or the automations again, moves it: where it stands is the list's.
    await serve({ type: "missions", items: [], failed: false });
    await serve({ type: "bots", bots: [], rows: [] });
    await serve({ type: "automations", items: [ended], zone: ZONE });
    expect(placed()).toEqual([["done", "done"]]);
    expect(count()).toBeNull();
  } finally {
    await unmount();
  }
});

// PRD bot-automation D-18, B14: the computer's core names no look for a run that wrote its post, and the phone makes no line or dot of its own from the run.
it("makes no 읽을 것 line, count or unseen dot of a bot automation's run that wrote its post", async () => {
  const posted = automation("report", {
    name: "Report", bot: "hide", schedule: { kind: "once", date: "2026-11-19", time: "07:56" }, next_run_at_unix_ms: null, done: true,
    records: [{ kind: "run", number: 1, trigger: "scheduled", started_at_unix_ms: NOW - 60_000, ended_at_unix_ms: NOW, state: "succeeded", attempt: 1, unseen: false, thread: { number: 23, bot: "hide", state: "done" } }],
  });
  const { container, serve, openPage, unmount } = await connect(null);
  try {
    await serve({ type: "automations", items: [posted], zone: ZONE });
    await serve(notices([]));
    expect(container.querySelector("[data-phone-automation-look]")).toBeNull();
    expect(container.querySelector('[data-phone-group="done"]')).toBeNull();
    // The bar's one number is 알림's (mission-131).
    expect(container.querySelector('[data-phone-tab="agents"]')!.getAttribute("data-phone-tab-count")).toBeNull();
    await openPage("report");
    expect(container.querySelector('[data-phone-automation-page="report"]')).not.toBeNull();
    expect(container.querySelector('[data-phone-automation-page="report"] [aria-label="New runs"]')).toBeNull();
  } finally {
    await unmount();
  }
});

it("reads a once automation by its date on its page, and the one whose run ended as a line of 읽을 것", async () => {
  const once = { kind: "once" as const, date: "2026-11-26", time: "09:00" };
  const waiting = automation("week", { name: "Check webhooks", schedule: once, next_run_at_unix_ms: NOW + 7 * 24 * HOUR });
  const ended = automation("migration", {
    name: "Check migration", schedule: { ...once, date: "2026-11-19", time: "07:56" }, next_run_at_unix_ms: null, done: true, look_run: 1,
    records: [{ kind: "run", number: 1, trigger: "scheduled", started_at_unix_ms: NOW - 4 * 60_000, ended_at_unix_ms: NOW, state: "succeeded", attempt: 1, unseen: true }],
  });
  const { container, serve, click, sent, openPage, unmount } = await connect(null);
  try {
    await serve({ type: "automations", items: [ended, automation("daily"), waiting], zone: ZONE });
    await serve(notices([{ id: "migration", kind: "automation_look", group: "done" }]));
    expect(container.querySelector('[data-phone-group="needs_you"]')).toBeNull();
    const look = container.querySelector('[data-phone-group="done"] [data-phone-automation-look="migration"]')!;
    expect(look.querySelector('[data-automation-mark="once"]')).not.toBeNull();
    expect(look.querySelector('[data-mark="done"]')).not.toBeNull();
    expect(container.querySelector('[data-phone-group="done"] [data-phone-group-count]')!.getAttribute("data-phone-group-count")).toBe("1");
    const line = look.querySelector('[data-automation-look-line="ok"]')!;
    expect(line.textContent).toBe("Automation · once · Done · 4m");
    expect(line.querySelector("svg.text-success")).not.toBeNull();
    expect(container.querySelector('[data-phone-tab="agents"]')!.getAttribute("data-phone-tab-count")).toBeNull();
    // Opening the line looks at its run: the core is told once, with the run, and the automation's page opens.
    await click('[data-phone-automation-look="migration"] [data-slot="row-overlay-button"]');
    expect(sent()).toEqual([expect.objectContaining({ type: "automation", action: "look_seen", id: "migration", run: 1 })]);
    expect(container.querySelector('[data-phone-automation-page="migration"]')).not.toBeNull();
    // Back goes where the page was opened from, the 알림 list (mission-131).
    await click('[data-phone-back="automations"]');
    expect(container.querySelector('[data-phone-tab="agents"]')!.getAttribute("aria-current")).toBe("page");
    // A once automation still waiting reads its date with the clock on its page.
    await openPage("week");
    expect(container.querySelector('[data-phone-automation-page="week"] [data-phone-automation-once="true"]')!.textContent).toBe("Thu 11-26 09:00 · once");

    // Opened on the computer, the core takes the look away and the line and its count go.
    await serve(notices([]));
    await click('[data-phone-back="automations"]');
    await click('[data-phone-tab="agents"]');
    expect(container.querySelector("[data-phone-automation-look]")).toBeNull();
    expect(container.querySelector('[data-phone-tab="agents"]')!.getAttribute("data-phone-tab-count")).toBeNull();
  } finally {
    await unmount();
  }
});

it("names the bot a bot automation writes to on its page, and opens a run's thread in that bot's room (PRD bot-automation B13, B20)", async () => {
  const bot = { id: "b1", name: "Morning", default: false, look: { animal: "fox", color: "teal" }, agent: "claude", model: null, effort: null, unread: false, turn: false, counts: { asking: 0, active: 0 }, more: false } as const;
  const records: PhoneAutomation["records"] = [
    { kind: "run", number: 2, trigger: "scheduled", started_at_unix_ms: NOW - HOUR, ended_at_unix_ms: NOW - HOUR + 1000, state: "succeeded", attempt: 1, unseen: false, thread: { number: 57, bot: "b1", state: "done" } },
  ];
  const { container, serve, click, openPage, unmount } = await connect([automation("a", { bot: "b1", records }), automation("g", { bot: "gone" })]);
  try {
    await serve({ type: "bots", bots: [bot], rows: [] });
    // A bot the phone lists leads the page's line with its face and name; a deleted one adds nothing.
    await openPage("g");
    expect(container.querySelector('[data-phone-automation-page="g"] [data-phone-automation-bot]')).toBeNull();
    await openPage("a");
    expect(container.querySelector('[data-phone-automation-page="a"] [data-phone-automation-bot="b1"]')?.textContent).toContain("Morning");
    await click('[data-phone-automation-record] [data-slot="row-overlay-button"]');
    expect(container.querySelector('[data-phone-bot-thread="57"]')).not.toBeNull();
  } finally {
    await unmount();
  }
});

// round-3 (mission-169 S18; review round 1): a draft card registered on the phone is one `add` naming the card, its 끝
// `계속` sent as `until: null` so the core does not keep the draft's own end; hided's answer settles it, and a call the
// connection lost on the way is refused, never left waiting.
it("registers a draft card in one request carrying its end, settled by hided's answer or refused when the connection drops", async () => {
  const { connection, serve, sent, lose, unmount } = await connect([]);
  try {
    let answered: boolean | null = null;
    void connection.phoneAutomationCall({ action: "add", card: { thread: 7, item: 3, draft: 0 }, schedule: { kind: "daily", time: "09:00" }, notify: "found", until: null, run_now: true }).then((ok) => { answered = ok; });
    const [add] = sent();
    expect(add).toMatchObject({ type: "automation", action: "add", card: { thread: 7, item: 3, draft: 0 }, until: null, run_now: true });
    expect("until" in add!).toBe(true);
    await serve({ type: "automation_result", request_id: add!.request_id as string, action: "add", id: "a9", ok: true, reason: null });
    expect(answered).toBe(true);
    let lost: boolean | null = null;
    void connection.phoneAutomationCall({ action: "edit", id: "a9", notify: "call" }).then((ok) => { lost = ok; });
    await lose();
    expect(lost).toBe(false);
  } finally {
    await unmount();
  }
});
