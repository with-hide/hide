// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ListScreen } from "./ListScreen";
import { TabBar } from "./TabBar";
import { forgetReadHosts, type ConnectableHost, type Watch } from "./Gathered";
import { HOSTS_KEY } from "./hosts";
import { overLast, type Presence } from "./presence";
import type { AgentGroup, PhoneAgent, PhoneAutomation, PhoneBot, PhoneMission } from "./protocol";
import { applyFrame, patch, usePhone } from "./store";
import { notice } from "../../test/notices";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
// What a row of another computer opens is its start-page address; how this page opens it (in place, or through the start page)
// is `openAddress`'s, proved in hostSwitch.test.tsx.
const openAddress = vi.hoisted(() => vi.fn());
vi.mock("./connection", async (actual) => ({ ...await actual<typeof import("./connection")>(), openAddress }));

const MAC = { room: "a".repeat(43), name: "MacBook" };
const MINI = { room: "b".repeat(43), name: "맥미니" };
const PC = { room: "c".repeat(43), name: "Windows PC" };
const BOX = { room: "d".repeat(43), name: "build-box" };

const initial = usePhone.getState();
let container: HTMLDivElement;
let root: Root;

/** The saved pairings exactly as a phone before the gathered view stored them (`hide.phone.hosts.v1`), which the new app reads as its computers (D-57). */
function pair(...hosts: { room: string; name: string }[]): void {
  localStorage.setItem(HOSTS_KEY, JSON.stringify(hosts.map((host) => ({ ...host, noiseKey: "k".repeat(43), credential: `credential-${host.name}`, protocol: 5, lastSeen: null }))));
}

/**
 * Another computer's automations that stopped for a person, as its automations frame carries their words and its core's notice list
 * stands them in 내 차례; none, once every one is turned on again.
 */
function stopped(...asks: { id: string; name: string; once: boolean }[]): Pick<Presence, "frames" | "notices"> {
  const automations: PhoneAutomation[] = asks.map(({ id, name, once }) => ({
    id, name, schedule: once ? { kind: "once", date: "2026-11-19", time: "07:56" } : { kind: "daily", time: "07:56" }, next_run_at_unix_ms: null, unseen: 0, running: false, records: [],
    paused: { reason: "login_expired", at_unix_ms: 1 },
  }) as PhoneAutomation);
  return {
    frames: { missions: null, automations, bots: null },
    notices: {
      items: asks.map(({ id }) => notice("automation_paused", { kind: "automation", device: "local", id }, "needs_you")),
      omitted: 0,
      needs_you: asks.length,
    },
  };
}

function agent(device: string, pane: string, changed: number, over: Partial<PhoneAgent> = {}): { kind: "agent" } & PhoneAgent {
  return { kind: "agent", device_id: device, pane_id: pane, root_pane_id: pane, group: "needs_you", mark: "turn", wait: null, descendants_working: 0, agent_kind: "claude", title: pane, place: "shop-api", device_label: null, changed_at_unix_ms: changed, line: null, status_code: "waiting", demand: "none", emphasized: true, holds_notification: true, ...over };
}

/** A stand-in watcher the test drives: which computers are watched now, and a way to say what each one did. */
function watcher() {
  const watched = new Map<string, (presence: Presence) => void>();
  const opened: string[] = [];
  const watch: Watch = (host: ConnectableHost, changed) => {
    opened.push(host.name);
    watched.set(host.room, changed);
    return () => { watched.delete(host.room); };
  };
  const tell = async (room: string, presence: Presence) => { await act(async () => watched.get(room)!(presence)); };
  return { watch, watched, opened, tell };
}

/** The 에이전트 tab's one list, 내 차례 · 읽을 것 · 다시 볼 것 · 작업 중 · 쉬는 중 (mission-135). */
async function render(watch: Watch): Promise<void> {
  await act(async () => root.render(<ListScreen hosted gathered={{ room: MAC.room, watch }} />));
  // The saved computers are read from storage after the first paint.
  await act(async () => { await Promise.resolve(); });
}

/** Opens the device sheet from the title, where 모든 기기 and each computer is chosen; it stands outside the list. */
async function openSheet(): Promise<void> {
  if (sheet()) return;
  await act(async () => container.querySelector<HTMLElement>("[data-phone-host-picker]")!.click());
  // The saved computers are read once it opens.
  await act(async () => { await Promise.resolve(); });
}
const sheet = () => document.querySelector<HTMLElement>('[data-phone-device-sheet][data-state="open"]');
const choice = (room: string) => sheet()!.querySelector<HTMLElement>(`[data-phone-computer-choice="${room}"]`);
const choices = () => [...sheet()!.querySelectorAll<HTMLElement>("[data-phone-computer-choice]")];
/** What the title says is shown. */
const scope = () => container.querySelector("[data-phone-host-picker]")!.getAttribute("data-phone-host-picker");

const choiceName = (item: Element) => item.querySelector("[data-phone-computer-name]")?.textContent ?? item.textContent;

const assign = vi.fn();
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("location", { ...window.location, pathname: "/p/5/", search: `?host=${MAC.room}`, hash: "", assign });
  container = document.createElement("div");
  root = createRoot(container);
  const groups: AgentGroup[] = [
    { group: "needs_you", count: 1, rows: [agent("mac", "mac-ask", 100)] },
    { group: "working", count: 1, rows: [agent("mac", "mac-work", 300, { group: "working", mark: "quiet" })] },
  ];
  // The core's notice list counts the one agent that asks.
  patch({ screen: "app", connected: true, groups, devices: [], listScope: "all", deviceConnect: true, notices: { items: [], omitted: 0, needs_you: 1 } });
});
afterEach(async () => {
  await act(async () => root.unmount());
  usePhone.setState(initial, true);
  forgetReadHosts();
  localStorage.clear();
  assign.mockReset();
  openAddress.mockReset();
  vi.unstubAllGlobals();
});

const rows = () => [...container.querySelectorAll<HTMLElement>("[data-phone-gathered]")];
const chip = (row: HTMLElement) => row.querySelector("[data-phone-computer]")?.getAttribute("data-phone-computer");
const line = (room: string) => container.querySelector(`[data-phone-host-room="${room}"]`);

// PRD device-connect-iroh B55, B62, D-69.
it("gathers every computer's 내 차례 with its mark, and gives each other computer its own line", async () => {
  pair(MAC, MINI, PC, BOX);
  const { watch, tell } = watcher();
  await render(watch);
  await openSheet();
  expect(choices().map(choiceName)).toEqual(["All devices", "MacBook", "맥미니", "Windows PC", "build-box"]);
  expect(choices().map((one) => one.getAttribute("aria-pressed"))).toEqual(["true", "false", "false", "false", "false"]);
  expect(container.querySelector("h1")!.textContent).toBe("All devices");
  // Before any other computer answers, this computer's rows are there and each other one is connecting: nobody waits for all.
  // One computer's rows name no computer (operator decision 2026-12-04): its 내 차례 and its 작업 중, one list.
  expect(rows().map(chip)).toEqual([undefined, undefined]);
  expect(line(MINI.room)!.getAttribute("data-phone-host-line")).toBe("connecting");

  await tell(MINI.room, {
    online: true,
    lastSeen: 1,
    gathered: [
      { group: "needs_you", count: 1, rows: [agent("mini", "mini-ask", 200)] },
      { group: "done", count: 1, rows: [agent("mini", "mini-done", 50, { group: "done", mark: "done" })] },
      { group: "working", count: 1, rows: [agent("mini", "mini-work", 400, { group: "working", mark: "quiet" })] },
    ],
  });
  await tell(BOX.room, { online: false, lastSeen: null });
  await tell(PC.room, { online: false, lastSeen: null, protocolMismatch: 6 });

  const needs = container.querySelector('[data-phone-group="needs_you"]')!;
  expect(needs.querySelector("[data-phone-group-count]")!.textContent).toBe("2");
  expect([...needs.querySelectorAll<HTMLElement>("[data-phone-gathered]")].map((row) => [row.querySelector("[data-phone-agent]")!.getAttribute("data-phone-agent"), chip(row)]))
    .toEqual([["mini|mini-ask", "맥미니"], ["mac|mac-ask", "MacBook"]]);
  expect(container.querySelector('[data-phone-group="done"] [data-phone-agent="mini|mini-done"]')).not.toBeNull();
  // 작업 중 is gathered too, in the same list under 내 차례 and 읽을 것.
  const working = container.querySelector('[data-phone-group="working"]')!;
  expect(working.querySelector("[data-phone-group-count]")!.textContent).toBe("2");
  expect([...working.querySelectorAll<HTMLElement>("[data-phone-gathered]")].map((row) => [row.querySelector("[data-phone-agent]")!.getAttribute("data-phone-agent"), chip(row)]))
    .toEqual([["mini|mini-work", "맥미니"], ["mac|mac-work", "MacBook"]]);
  expect(line(MINI.room)).toBeNull();
  expect(line(BOX.room)!.getAttribute("data-phone-host-line")).toBe("offline");
  expect(line(PC.room)!.getAttribute("data-phone-host-line")).toBe("update");
  expect(line(PC.room)!.textContent).toContain("Windows PC");

  // Another computer's row opens that computer on that agent, as its notification would.
  await act(async () => container.querySelector<HTMLElement>('[data-phone-agent="mini|mini-ask"]')!.click());
  expect(openAddress).toHaveBeenCalledWith(`/?host=${MINI.room}&open=${encodeURIComponent("mini|mini-ask")}`);

  // A short loss moves nothing (mission-177); one that lasts dims its rows and names it.
  const mine = () => rows().filter((row) => row.getAttribute("data-phone-gathered")!.startsWith(MINI.room));
  const dimmed = () => mine().map((row) => row.className.includes("opacity"));
  await tell(MINI.room, { online: false, away: "retrying", lastSeen: 2 });
  expect(dimmed()).toEqual([false, false, false]);
  expect(line(MINI.room)).toBeNull();
  expect(container.querySelector("header [data-phone-link-dot]")).not.toBeNull();
  await tell(MINI.room, { online: true, lastSeen: 2 });
  expect(mine(), "greeted again, its new list still on the way").toHaveLength(3);
  await tell(MINI.room, { online: false, away: "reconnecting", lastSeen: 2 });
  expect(dimmed()).toEqual([true, true, true]);
  expect(line(MINI.room)!.getAttribute("data-phone-host-line")).toBe("connecting");
  // A computer that goes away takes its rows with it (D-50) and says so, and the one computer left is named no more.
  await tell(MINI.room, { online: false, away: "unreachable", lastSeen: 2 });
  expect(rows().map(chip)).toEqual([undefined, undefined]);
  expect(line(MINI.room)!.getAttribute("data-phone-host-line")).toBe("offline");
});

// Operator decision 2026-12-07: every computer's own lines stand among the gathered rows by the desktop's rule (`groupLines`).
it("stands each computer's own line among 모든 기기's rows by when it began to wait, as the desktop's 태스크 list does", async () => {
  pair(MAC, MINI);
  const ask = (device: string, pane: string, since: number) => agent(device, pane, since, { request_since_unix_ms: since });
  const mine = stopped({ id: "mac-auto", name: "아침 리포트", once: false });
  const macAuto = { ...mine.frames!.automations![0]!, paused: { reason: "login_expired", at_unix_ms: 200 } } as PhoneAutomation;
  patch({ groups: [{ group: "needs_you", count: 1, rows: [ask("mac", "mac-ask", 100)] }], automations: [macAuto], notices: { ...mine.notices!, needs_you: 2 } });
  const { watch, tell } = watcher();
  await render(watch);
  // The other computer's automation stopped at 1, before every row.
  await tell(MINI.room, { online: true, lastSeen: 1, gathered: [{ group: "needs_you", count: 1, rows: [ask("mini", "mini-ask", 300)] }], ...stopped({ id: "mini-auto", name: "빌드 확인", once: false }) });
  const needs = container.querySelector('[data-phone-group="needs_you"]')!;
  const order = [...needs.querySelectorAll<HTMLElement>("[data-phone-agent], [data-phone-automation-ask], [data-phone-gathered-ask]")]
    .map((row) => row.getAttribute("data-phone-agent") ?? row.getAttribute("data-phone-automation-ask") ?? row.getAttribute("data-phone-gathered-ask"));
  expect(order).toEqual(["mini|mini-ask", "mac-auto", "mac|mac-ask", `${MINI.room}|mini-auto`]);
  expect(needs.querySelector("[data-phone-group-count]")!.textContent).toBe("4");
});

it("shows working and seen agents in 모두 even when no computer has 내 차례 or 읽을 것", async () => {
  pair(MAC, MINI);
  patch({ groups: [{ group: "working", count: 1, rows: [agent("mac", "mac-work", 300, { group: "working", mark: "quiet" })] }] });
  const { watch, tell } = watcher();
  await render(watch);
  await tell(MINI.room, { online: true, lastSeen: 1, gathered: [{ group: "seen", count: 1, rows: [agent("mini", "mini-seen", 100, { group: "seen", mark: "quiet" })] }] });
  expect(container.querySelector("[data-phone-gathered-empty]")).toBeNull();
  expect(container.querySelector('[data-phone-group="working"] [data-phone-agent="mac|mac-work"]')).not.toBeNull();
  expect(container.querySelector('[data-phone-group="seen"] [data-phone-agent="mini|mini-seen"]')).not.toBeNull();
});

// B62: other computers are attached only while the gathered view is on screen.
it("watches the other computers only while 모두 is on screen and the page is visible", async () => {
  pair(MAC, MINI);
  const { watch, watched, opened } = watcher();
  await render(watch);
  expect([...watched.keys()]).toEqual([MINI.room]);
  expect(opened).toEqual(["맥미니"]);

  // This computer's choice shows its own list and lets the other one go.
  await openSheet();
  await act(async () => choice(MAC.room)!.click());
  expect(usePhone.getState().listScope).toBe("one");
  expect(watched.size).toBe(0);
  expect(container.querySelector('[data-phone-agent="mac|mac-ask"]')).not.toBeNull();

  await openSheet();
  await act(async () => choice("all")!.click());
  expect([...watched.keys()]).toEqual([MINI.room]);

  // A hidden page holds no connection to another computer, and one comes back with the page.
  Object.defineProperty(document, "hidden", { configurable: true, get: () => true });
  await act(async () => document.dispatchEvent(new Event("visibilitychange")));
  expect(watched.size).toBe(0);
  Object.defineProperty(document, "hidden", { configurable: true, get: () => false });
  await act(async () => document.dispatchEvent(new Event("visibilitychange")));
  expect([...watched.keys()]).toEqual([MINI.room]);

  // Another computer's choice opens that computer's own list.
  await openSheet();
  await act(async () => choice(MINI.room)!.click());
  expect(openAddress).toHaveBeenCalledWith(`/?host=${MINI.room}&one=1`);
});

// Switching in place keeps this view on screen: each other computer is asked again, its last list standing until it answers.
it("keeps the other computers' last lists when another one is opened, and watches each again once", async () => {
  pair(MAC, MINI, PC);
  const { watch, opened, tell } = watcher();
  await render(watch);
  await tell(MINI.room, { online: true, lastSeen: 1, gathered: [{ group: "needs_you", count: 1, rows: [agent("mini", "mini-ask", 200)] }] });
  expect(rows().map(chip)).toContain("맥미니");
  opened.length = 0;
  await act(async () => { patch({ room: PC.room }); root.render(<ListScreen hosted gathered={{ room: PC.room, watch }} />); });
  await act(async () => { await Promise.resolve(); });
  expect(rows().map(chip)).toContain("맥미니");
  expect(line(MINI.room)).toBeNull();
  await tell(MINI.room, { online: true, lastSeen: 2, gathered: [] });
  expect(rows().map(chip)).not.toContain("맥미니");
  expect([...opened].sort()).toEqual(["MacBook", "맥미니"].sort());
});

// A computer from before connections between two Hides (its hello carries no `device_connect`) keeps today's list, however many
// computers the phone keeps.
it("offers no gathered view on a computer whose build offers no connections between Hides", async () => {
  pair(MAC, MINI);
  patch({ deviceConnect: false });
  const { watch, opened } = watcher();
  await render(watch);
  expect(scope()).toBe("one");
  expect(container.querySelector('[data-phone-agent="mac|mac-ask"]')).not.toBeNull();
  expect(opened).toEqual([]);
});

// Operator 2026-12-22: a computer that let the phone go is not one that is switched off: it stands among the devices, not in the list.
it("keeps a computer that let this phone go in the device sheet alone, with the press that pairs it again", async () => {
  pair(MAC, MINI, PC);
  const { watch, tell } = watcher();
  await render(watch);
  await tell(MINI.room, { online: false, lastSeen: 1, revoked: true });
  await tell(PC.room, { online: false, lastSeen: 1 });
  expect(line(PC.room)!.getAttribute("data-phone-host-line")).toBe("offline");
  expect(line(MINI.room)).toBeNull();
  // Its credential is gone from the phone, so nothing dials it again.
  expect(JSON.parse(localStorage.getItem(HOSTS_KEY)!).find((host: { room: string }) => host.room === MINI.room).credential).toBeNull();
  await openSheet();
  expect(choices().map((one) => one.getAttribute("data-phone-computer-choice"))).toEqual(["all", MAC.room, PC.room]);
  const gone = sheet()!.querySelector<HTMLElement>(`[data-phone-host-revoked="${MINI.room}"]`)!;
  expect(gone.textContent).toContain("맥미니Disconnected");
  await act(async () => gone.querySelector<HTMLElement>("button")!.click());
  expect(assign).toHaveBeenCalledWith("/?add=1");
});

// B56, D-57: a phone paired with one computer opens as it did, with no computer row and no other connection.
it("keeps a phone paired with one computer on that computer's own list", async () => {
  pair(MAC);
  const { watch, opened } = watcher();
  await render(watch);
  expect(scope()).toBe("one");
  expect(container.querySelector('[data-phone-agent="mac|mac-ask"]')).not.toBeNull();
  expect(opened).toEqual([]);
});

// Operator decisions 2026-12-04 and 2026-12-05 (mission-131): a row names its computer only while the list mixes computers, another
// computer's own lines included, and then by the device rail's letters at the head of its third line, just left of the project.
it("names each row's computer by its letters before the project, only while the list mixes computers", async () => {
  pair(MAC, MINI);
  const { watch, tell } = watcher();
  await render(watch);
  expect(container.querySelectorAll("[data-phone-computer]")).toHaveLength(0);
  // The other computer lists no agent, only an automation that stopped for a person: the list mixes two computers now.
  await tell(MINI.room, { online: true, lastSeen: 1, gathered: [], ...stopped({ id: "nightly", name: "야간 빌드", once: false }) });
  expect(rows().map(chip)).toEqual(["MacBook", "MacBook"]);
  expect(chip(container.querySelector<HTMLElement>(`[data-phone-gathered-ask="${MINI.room}|nightly"]`)!)).toBe("맥미니");
  const row = container.querySelector<HTMLElement>(`[data-phone-gathered="${MAC.room}|mac|mac-ask"]`)!;
  const tag = row.querySelector("[data-phone-computer]")!;
  const place = row.querySelector("[data-phone-place]")!;
  // The letters the desktop's device rail draws for it (`MacBook` → `MB`), first on the line the project is on, the name in the row's label.
  expect(tag.textContent).toBe("MB");
  expect(tag.parentElement).toBe(place.parentElement);
  expect(tag.parentElement!.firstElementChild).toBe(tag);
  expect(row.querySelector("[data-phone-agent]")!.getAttribute("aria-label")).toContain("MacBook");
  // Its asks done, the other computer has no line left here, and the rows name no computer again.
  await tell(MINI.room, { online: true, lastSeen: 2, gathered: [], ...stopped() });
  expect(container.querySelectorAll("[data-phone-computer]")).toHaveLength(0);
});

// mission-131 verify F1: every row keeps its mission chip in 모든 기기 as on its computer's own list, from that computer's missions:
// a row's pane ids are its computer's, so two computers' rows with the same ids each take their own computer's mission only.
it("keeps each computer's mission chip on its rows in 모든 기기, from that computer's own missions", async () => {
  pair(MAC, MINI);
  const conducted = (id: string, title: string): PhoneMission => ({
    id, title, device_id: "local", device_label: null, status: "running", decision: null, question: null, answer: null, answer_failed: null,
    landing_order: [], created_at_unix_ms: 1_000, started_at_unix_ms: 1_000, closed_at_unix_ms: null, stale: false,
    conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: { device_id: "mac", pane_id: "mac-ask" } }, nodes: [],
  });
  patch({ missions: [conducted("mission-one", "Checkout cleanup")] });
  const { watch, tell } = watcher();
  await render(watch);
  await tell(MINI.room, { online: true, lastSeen: 1, gathered: [{ group: "needs_you", count: 1, rows: [agent("mac", "mac-ask", 200)] }], frames: { missions: [conducted("mission-mini", "Driver upgrade")], automations: null, bots: null } });
  const own = container.querySelector<HTMLElement>(`[data-phone-gathered="${MAC.room}|mac|mac-ask"]`)!;
  const other = container.querySelector<HTMLElement>(`[data-phone-gathered="${MINI.room}|mac|mac-ask"]`)!;
  expect([...own.querySelectorAll("[data-session-row-head] [data-phone-row-mission]")].map((chip) => chip.getAttribute("data-phone-row-mission"))).toEqual(["mission-one"]);
  expect(own.querySelector("[data-phone-agent]")!.getAttribute("aria-label")).toContain("Checkout cleanup");
  expect([...other.querySelectorAll("[data-session-row-head] [data-phone-row-mission]")].map((chip) => chip.getAttribute("data-phone-row-mission"))).toEqual(["mission-mini"]);
  expect(other.querySelector("[data-phone-agent]")!.getAttribute("aria-label")).toContain("Driver upgrade");
});

// The open computer's sleeping conversation is a row of the list like any other: named only while the list mixes computers.
it("names the open computer's sleeping conversation at its foot only while the list mixes computers", async () => {
  pair(MAC, MINI);
  patch({ groups: [{ group: "seen", count: 1, rows: [{ kind: "sleeping", sleep_id: "mac|nap", device_id: "mac", agent_kind: "claude", title: "잠든 대화", group: "seen", phase: "sleeping", since_unix_ms: 100, wake_available: true, checking: false, attention: false }] }] });
  const { watch, tell } = watcher();
  await render(watch);
  const sleeping = () => container.querySelector<HTMLElement>('[data-phone-sleeping="mac|nap"]')!;
  expect(chip(sleeping())).toBeUndefined();
  await tell(MINI.room, { online: true, lastSeen: 1, gathered: [{ group: "needs_you", count: 1, rows: [agent("mini", "mini-ask", 200)] }] });
  expect(chip(sleeping())).toBe("MacBook");
  // The letters stand on its third line, as on any row, and its wake stays at its right.
  expect(sleeping().querySelector("[data-session-row-foot] [data-phone-computer]")).not.toBeNull();
  expect(sleeping().querySelector("[data-phone-sleep-action]")).not.toBeNull();
});

// A computer's own hello names it (`mac_name`): one that now calls itself otherwise shows that name and is kept by it, with no new scan.
it("shows and keeps the name another computer's hello gives it", async () => {
  pair(MAC, { ...MINI, name: "mini.local" });
  const { watch, tell } = watcher();
  await render(watch);
  await tell(MINI.room, { online: true, lastSeen: 1, name: "맥미니", gathered: [{ group: "needs_you", count: 1, rows: [agent("mini", "mini-ask", 200)] }] });
  const saved = () => (JSON.parse(localStorage.getItem(HOSTS_KEY) ?? "[]") as { room: string; name: string }[]).find((host) => host.room === MINI.room)?.name;
  await vi.waitFor(() => expect(saved()).toBe("맥미니"));
  // The list on screen reads the saved name: the row's chip and the computer row above.
  await act(async () => { await Promise.resolve(); });
  expect(chip(container.querySelector<HTMLElement>('[data-phone-gathered="' + MINI.room + '|mini|mini-ask"]')!)).toBe("맥미니");
  await openSheet();
  expect(choiceName(choice(MINI.room)!)).toBe("맥미니");
});

// B62, D-69: a page opened on a computer that is off from the start still gathers the others, on that computer's saved answer
// to whether it offers connections between two Hides; its own line says it is out of reach.
it("gathers the other computers on a page opened while its own computer is off", async () => {
  localStorage.setItem(HOSTS_KEY, JSON.stringify([MAC, MINI].map((host) => ({ ...host, noiseKey: "k".repeat(43), credential: `credential-${host.name}`, protocol: 5, lastSeen: 1, deviceConnect: true }))));
  patch({ connected: false, away: "unreachable", groups: null, deviceConnect: null });
  const { watch, watched, tell } = watcher();
  await render(watch);
  expect([...watched.keys()]).toEqual([MINI.room]);
  expect(line(MAC.room)!.getAttribute("data-phone-host-line")).toBe("offline");
  await tell(MINI.room, { online: true, lastSeen: 2, gathered: [{ group: "needs_you", count: 1, rows: [agent("mini", "mini-ask", 200)] }] });
  expect(rows().map(chip)).toEqual([undefined]);
  expect(line(MINI.room)).toBeNull();
  // Before it is out of reach, this computer is still connecting.
  await act(async () => patch({ away: "retrying" }));
  expect(line(MAC.room)!.getAttribute("data-phone-host-line")).toBe("connecting");
  // Its hello on this page is the answer from then on.
  await act(async () => patch({ deviceConnect: false }));
  expect(scope()).toBe("one");
});

// A computer whose saved record has no answer, as one paired before the gathered view, waits for its hello.
it("waits for the open computer's hello when its saved record has no answer", async () => {
  pair(MAC, MINI);
  patch({ connected: false, away: "unreachable", groups: null, deviceConnect: null });
  const { watch, opened } = watcher();
  await render(watch);
  expect(scope()).toBe("one");
  expect(opened).toEqual([]);
});

// B55: an automation that stopped for a person on another computer is 내 차례 here too, with its computer's mark, and opens on it.
it("gathers another computer's automations that stopped for a person", async () => {
  pair(MAC, MINI);
  const { watch, tell } = watcher();
  await render(watch);
  await tell(MINI.room, { online: true, lastSeen: 1, gathered: [], ...stopped({ id: "nightly", name: "Nightly build", once: true }) });
  const needs = container.querySelector('[data-phone-group="needs_you"]')!;
  expect(needs.querySelector("[data-phone-group-count]")!.textContent).toBe("2");
  const ask = container.querySelector<HTMLElement>(`[data-phone-gathered-ask="${MINI.room}|nightly"]`)!;
  expect(ask.textContent).toContain("Nightly build");
  expect([ask.querySelector("[data-mark]")?.getAttribute("data-mark"), ask.querySelector("[data-automation-mark]") !== null]).toEqual(["turn", true]);
  expect(chip(ask)).toBe("맥미니");
  await act(async () => ask.querySelector<HTMLElement>("button")!.click());
  expect(openAddress).toHaveBeenCalledWith(`/?host=${MINI.room}&automation=nightly`);
});

// mission-131 (operator decision 2026-12-06): the 에이전트 tab's bot section gathers every computer's bots, each tile with its
// computer's letters while the section mixes computers, another computer's opening its room there; one computer chosen, its own.
it("gathers every computer's bots in the 에이전트 tab's one bot section, with their computers' letters while they mix", async () => {
  pair(MAC, MINI);
  const hide = (over: Partial<PhoneBot> = {}): PhoneBot => ({ id: "hide", name: "Hide", default: true, look: null, agent: "claude", model: null, effort: null, unread: false, turn: false, counts: { asking: 0, active: 0 }, more: false, ...over });
  patch({ bots: { bots: [hide(), hide({ id: "review", name: "Review", default: false, unread: true })], rows: [], omitted: 0, asks: [], unreadable: false } });
  const { watch, tell } = watcher();
  await render(watch);
  const tiles = () => [...container.querySelectorAll<HTMLElement>("[data-phone-bot-section] [data-phone-bot]")].map((tile) => [tile.getAttribute("data-phone-bot"), tile.querySelector("[data-phone-computer]")?.textContent ?? null]);
  // Only this computer's bots so far: no letters.
  expect(tiles()).toEqual([["hide", null], ["review", null]]);
  await tell(MINI.room, { online: true, lastSeen: 1, gathered: [], bots: [{ id: "hide", name: "Hide", default: true, look: null, unread: false, turn: true }] });
  expect(tiles()).toEqual([["hide", "MB"], ["review", "MB"], ["hide", "맥"]]);
  expect(container.querySelector("[data-phone-bot-section]")!.getAttribute("data-phone-bot-section")).toBe("3");
  // Another computer's Hide opens its room on that computer.
  await act(async () => container.querySelector<HTMLElement>(`[data-phone-bot-host="${MINI.room}"] button`)!.click());
  expect(openAddress).toHaveBeenCalledWith(`/?host=${MINI.room}&bot=hide`);
  // This computer chosen alone: its own bots, no letters.
  await act(async () => usePhone.setState({ listScope: "one" }));
  expect(tiles()).toEqual([["hide", null], ["review", null]]);
});

// Operator decision 2026-12-03: another computer's once automation whose run ended is a line of 읽을 것 here, with its
// computer's mark and the finished mark, never of 내 차례, and opens on it.
it("gathers another computer's once automation results into 읽을 것", async () => {
  pair(MAC, MINI);
  const { watch, tell } = watcher();
  await render(watch);
  // Its automations frame carries the run's words, and its core's notice list stands the result in the group it names.
  const looked = (group: "done" | "needs_you"): Presence => ({
    online: true, lastSeen: 1, gathered: [],
    frames: { missions: null, bots: null, automations: [{
      id: "once", name: "Check migration", schedule: { kind: "once", date: "2026-11-19", time: "07:56" }, next_run_at_unix_ms: null, done: true, look_run: 1, unseen: 1, running: false,
      records: [{ kind: "run", number: 1, trigger: "scheduled", started_at_unix_ms: 0, ended_at_unix_ms: 60_000, state: "succeeded", attempt: 1, unseen: true }],
    } as PhoneAutomation] },
    notices: { items: [notice("automation_look", { kind: "automation", device: "local", id: "once" }, group)], omitted: 0, needs_you: group === "needs_you" ? 1 : 0 },
  });
  await tell(MINI.room, looked("done"));
  expect(container.querySelector('[data-phone-group="needs_you"] [data-phone-gathered-look]')).toBeNull();
  const done = container.querySelector('[data-phone-group="done"]')!;
  expect(done.querySelector("[data-phone-group-count]")!.textContent).toBe("1");
  const look = done.querySelector<HTMLElement>(`[data-phone-gathered-look="${MINI.room}|once"]`)!;
  expect(look.querySelector("[data-mark]")?.getAttribute("data-mark")).toBe("done");
  expect(chip(look)).toBe("맥미니");
  await act(async () => look.querySelector<HTMLElement>("button")!.click());
  expect(openAddress).toHaveBeenCalledWith(`/?host=${MINI.room}&automation=once`);
  // Each computer's lines stand where its own core's list puts them: one that stands it in 내 차례 puts it there.
  const lookIn = (group: string) => container.querySelector(`[data-phone-group="${group}"] [data-phone-gathered-look="${MINI.room}|once"]`);
  await tell(MINI.room, looked("needs_you"));
  expect([lookIn("done"), lookIn("needs_you")?.querySelector("[data-mark]")?.getAttribute("data-mark")]).toEqual([null, "turn"]);
});

// A list a computer cut to fit one relay message says so in 모두, per computer, as that computer's own list does.
it("says which computer's list left agents out", async () => {
  pair(MAC, MINI);
  patch({ agentsOmitted: 2 });
  const { watch, tell } = watcher();
  await render(watch);
  await tell(MINI.room, { online: true, lastSeen: 1, gathered: [], omitted: 3 });
  const said = [...container.querySelectorAll("[data-phone-gathered-omitted]")];
  expect(said.map((item) => item.getAttribute("data-phone-gathered-omitted"))).toEqual([MAC.room, MINI.room]);
  expect(said[1]!.textContent).toContain("맥미니");
  expect(said[1]!.textContent).toContain("3");
});

// PRD device-connect-iroh B56, D-57: a phone that kept only the Mac hears once that the 맥미니 the Mac opens, which now runs work of its
// own, can be added too; [추가] starts adding a computer and the hint never comes back, and a phone that already keeps the 맥미니
// (by the machine id its hello gave, or by name before that) is told nothing.
it("hints once at a machine the open computer opens that this phone does not keep", async () => {
  pair(MAC);
  const { watch } = watcher();
  await render(watch);
  const hint = () => container.querySelector<HTMLElement>("[data-phone-add-hint]");
  expect(hint()).toBeNull();
  await act(async () => applyFrame({ type: "meta", push_mode: "off", other_phones: 0, machines: [{ machine: "mini-node", name: "맥미니" }] }));
  expect(hint()?.getAttribute("data-phone-add-hint")).toBe("mini-node");
  expect(hint()?.textContent).toContain("You can add 맥미니 to this phone too");
  await act(async () => hint()!.querySelector<HTMLElement>("[data-phone-add-hint-add]")!.click());
  expect(assign).toHaveBeenCalledWith("/?add=1");
  expect(hint()).toBeNull();
  await act(async () => root.unmount());
  root = createRoot(container);
  await render(watch);
  await act(async () => applyFrame({ type: "meta", push_mode: "off", other_phones: 0, machines: [{ machine: "mini-node", name: "맥미니" }] }));
  expect(hint()).toBeNull();
});

it("hints at no machine this phone already keeps", async () => {
  pair(MAC, MINI);
  const saved = JSON.parse(localStorage.getItem(HOSTS_KEY)!) as object[];
  localStorage.setItem(HOSTS_KEY, JSON.stringify([saved[0], { ...saved[1], name: "mini (renamed)", machine: "mini-node" }]));
  const { watch } = watcher();
  await render(watch);
  await act(async () => applyFrame({ type: "meta", push_mode: "off", other_phones: 0, machines: [{ machine: "mini-node", name: "맥미니" }] }));
  expect(container.querySelector("[data-phone-add-hint]")).toBeNull();
  await act(async () => applyFrame({ type: "meta", push_mode: "off", other_phones: 0, machines: [{ machine: "pc-node", name: "Windows PC" }] }));
  expect(container.querySelector("[data-phone-add-hint]")?.getAttribute("data-phone-add-hint")).toBe("pc-node");
});

// mission-131, mission-135: the 에이전트 tab's number is the 내 차례 the list shows: in 모든 기기 every computer's, on one computer's list its own.
it("counts on the 에이전트 tab every computer's 내 차례 the 모든 기기 list shows, and one computer's once it is chosen", async () => {
  pair(MAC, MINI);
  const { watch, tell } = watcher();
  await act(async () => root.render(<><ListScreen hosted gathered={{ room: MAC.room, watch }} /><TabBar active="agents" /></>));
  await act(async () => { await Promise.resolve(); });
  await tell(MINI.room, { online: true, lastSeen: 1, gathered: [{ group: "needs_you", count: 1, rows: [agent("mini", "mini-ask", 200)] }], notices: { items: [], omitted: 0, needs_you: 1 } });
  const shown = () => container.querySelector('[data-phone-group="needs_you"] [data-phone-group-count]')?.textContent;
  const number = () => container.querySelector('[data-phone-tab="agents"]')?.getAttribute("data-phone-tab-count");
  expect(shown()).toBe("2");
  expect(number()).toBe("2");

  await openSheet();
  await act(async () => choice(MAC.room)!.click());
  expect(shown()).toBe("1");
  expect(number()).toBe("1");
});

it("counts in 내 차례's head every item each computer's core counts there, and says at its end how many each one's frames left out", async () => {
  pair(MAC, MINI);
  const { watch, tell } = watcher();
  await render(watch);
  await tell(MINI.room, { online: true, lastSeen: 1, gathered: [{ group: "needs_you", count: 1, rows: [agent("mini", "mini-ask", 200)] }], notices: { items: [], omitted: 3, needs_you: 4 } });
  expect(container.querySelector('[data-phone-group="needs_you"] [data-phone-group-count]')?.textContent).toBe("5");
  const beyond = [...container.querySelectorAll('[data-phone-group="needs_you"] [data-phone-turn-beyond]')].map((line) => line.textContent);
  expect(beyond).toEqual(["3 more on 맥미니"]);
});

it("counts each computer in the device sheet by its core's 내 차례, a mission that asks with no agent row included", async () => {
  pair(MAC, MINI);
  const { watch, tell } = watcher();
  await render(watch);
  await tell(MINI.room, { online: true, lastSeen: 1, gathered: [], needs: 1, working: 0, notices: { items: [notice("mission_ask", { kind: "mission", device: "local", id: "m1" }, "needs_you")], omitted: 0, needs_you: 1 } });
  await openSheet();
  expect(choice(MINI.room)!.querySelector("[data-phone-counts]")?.textContent).toBe("Needs You 1");
});

// mission-177: what another computer last said stands only until it has said everything it says at first (`whole`).
it("shows another computer's last bots and count until it said everything anew, and none it did not say again", async () => {
  pair(MAC, MINI);
  const { watch, tell } = watcher();
  await render(watch);
  const needs: Presence["gathered"] = [{ group: "needs_you", count: 1, rows: [agent("mini", "mini-ask", 200)] }];
  const bots: Presence["bots"] = [{ id: "hide", name: "Hide", default: true, look: null, unread: false, turn: true }];
  const tiles = () => container.querySelector("[data-phone-bot-section]")?.getAttribute("data-phone-bot-section") ?? null;
  await tell(MINI.room, { online: true, lastSeen: 1, gathered: needs, bots, whole: true });
  expect(tiles()).toBe("1");
  await tell(MINI.room, { online: false, away: "retrying", lastSeen: 1 });
  await tell(MINI.room, { online: true, lastSeen: 2, gathered: needs });
  expect(tiles(), "its bots may still be on the way").toBe("1");
  await tell(MINI.room, { online: true, lastSeen: 2, gathered: needs, whole: true });
  expect(tiles()).toBeNull();
});

it("keeps another computer's usage while its Hide has just started and knows none, and drops it for one from before usage", () => {
  const limits = (state: object) => ({ preferences: { pinned: [], hidden: [] }, agents: [{ agent: "claude", limits: state }] }) as unknown as Presence["usage"];
  const read = limits({ state: "reading" });
  const last: Presence = { online: true, whole: true, lastSeen: 1, gathered: [], usage: read };
  expect(overLast(last, { online: true, whole: true, lastSeen: 2, gathered: [] }).usage).toEqual(read);
  expect(overLast(last, { online: true, whole: true, lastSeen: 2, gathered: [], usage: limits({ state: "loading" }) }).usage).toEqual(read);
  expect(overLast(last, { online: true, whole: true, lastSeen: 2, gathered: [], usage: limits({ state: "unavailable" }) }).usage).toEqual(limits({ state: "unavailable" }));
  expect(overLast(last, { online: true, whole: true, lastSeen: 2, gathered: [], usage: null }).usage).toBeNull();
});

it("starts another computer's loss over from its rows alone when the app is opened again", async () => {
  pair(MAC, MINI);
  const { watch, tell, opened } = watcher();
  await render(watch);
  await tell(MINI.room, { online: true, lastSeen: 1, gathered: [{ group: "needs_you", count: 1, rows: [agent("mini", "mini-ask", 200)] }], whole: true });
  await tell(MINI.room, { online: false, away: "reconnecting", lastSeen: 1 });
  expect(line(MINI.room)!.getAttribute("data-phone-host-line")).toBe("connecting");
  let gone = true;
  const hides = vi.spyOn(document, "hidden", "get").mockImplementation(() => gone);
  opened.length = 0;
  await act(async () => { document.dispatchEvent(new Event("visibilitychange")); });
  gone = false;
  await act(async () => { document.dispatchEvent(new Event("visibilitychange")); });
  expect(opened).toEqual(["맥미니"]);
  expect(line(MINI.room)).toBeNull();
  const row = container.querySelector(`[data-phone-gathered="${MINI.room}|mini|mini-ask"]`)!;
  expect(row.className).not.toContain("opacity");
  hides.mockRestore();
});

// H6: a sign-in on any computer is done from the list that gathers them, and Done goes to the computer the row is of.
it("draws a person's turn of every computer in 모든 기기 with Copy and Done, and Done reaches the row's own computer", async () => {
  pair(MAC, MINI);
  const signIn = (device: string, pane: string, id: string) => agent(device, pane, 100, { device_label: "build-box", project: "shop-api", human_turn: { id, kind: "auth", place: "https://github.com/login/device?user_code=ABCD-1234", pane_id: pane, title: pane, since_unix_ms: 1, own: true } });
  patch({ groups: [{ group: "needs_you", count: 1, rows: [signIn("mac", "mac-ask", "agent-1.1")] }] });
  const { watch, tell } = watcher();
  await render(watch);
  const sent: unknown[] = [];
  let answer: (ok: boolean) => void = () => undefined;
  const finishTurn: Presence["finishTurn"] = (done) => { sent.push(done); return new Promise((settle) => { answer = settle; }); };
  const there: Presence = { online: true, lastSeen: 1, gathered: [{ group: "needs_you", count: 1, rows: [signIn("mini", "mini-ask", "agent-2.1")] }], finishTurn };
  await tell(MINI.room, there);
  const turn = (id: string) => container.querySelector<HTMLElement>(`[data-phone-gathered] [data-phone-human-turn="${id}"]`)!;
  for (const id of ["agent-1.1", "agent-2.1"]) {
    expect(turn(id).querySelector(`[data-human-turn-copy="${id}"]`), id).not.toBeNull();
    expect(turn(id).querySelector("[data-phone-human-place]")!.className, "one line, however long the address").toContain("truncate");
    // Its device is on the row's place line, and nowhere else.
    expect(turn(id).closest("li")!.querySelectorAll('[data-phone-device="build-box"]')).toHaveLength(1);
    expect(turn(id).textContent).not.toContain("build-box");
  }
  const done = () => turn("agent-2.1").querySelector<HTMLButtonElement>("[data-phone-human-done]")!;
  await act(async () => done().click());
  expect(sent).toEqual([{ type: "human_turn_done", request_id: expect.any(String), device_id: "mini", pane_id: "mini-ask", declaration: "agent-2.1" }]);
  expect(openAddress).not.toHaveBeenCalled();
  expect(done().disabled).toBe(true);
  await act(async () => answer(false));
  expect(turn("agent-2.1").textContent).toContain("Press it again.");
  expect(done().disabled).toBe(false);
  // Its device away, as its own computer says, or the computer itself: nothing to press.
  await tell(MINI.room, { ...there, devices: [{ device_id: "mini", label: "build-box", connected: false, needs_you: 0, working: 0 }] });
  expect(done().disabled).toBe(true);
  await tell(MINI.room, { online: false, away: "reconnecting", lastSeen: 1 });
  expect(done().disabled).toBe(true);
});

// H8: the hint comes when the computer says which machines it opens, after the list was drawn.
it("draws the late hint to add a machine under the list, so no row moves for it", async () => {
  pair(MAC);
  await render(watcher().watch);
  await act(async () => applyFrame({ type: "meta", push_mode: "off", other_phones: 0, machines: [{ machine: "mini-node", name: "맥미니" }] }));
  const hint = container.querySelector("[data-phone-add-hint]")!;
  const last = [...container.querySelectorAll("[data-phone-agent]")].at(-1)!;
  expect(last.compareDocumentPosition(hint) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

// H5: what `ListMotion` slides: a row has one name wherever it stands, and a folded 쉬는 중 names the rows it holds.
it("names every row, head and own line of the list for its slide, and what a folded 쉬는 중 holds", async () => {
  pair(MAC, MINI);
  patch({ groups: [{ group: "working", count: 1, rows: [agent("x", "same", 300, { group: "working" })] }, { group: "seen", count: 1, rows: [agent("x", "rests", 100, { group: "seen" })] }] });
  const { watch, tell } = watcher();
  await render(watch);
  await tell(MINI.room, { online: true, lastSeen: 1, gathered: [{ group: "working", count: 1, rows: [agent("x", "same", 200, { group: "working" })] }], ...stopped({ id: "nightly", name: "야간 빌드", once: false }) });
  const names = () => [...container.querySelectorAll<HTMLElement>("[data-motion-key]")].map((one) => one.dataset.motionKey!);
  expect(names()).toEqual(["head:needs_you", `automation:${MINI.room}:nightly`, "head:working", "row::x|same", `row:${MINI.room}:x|same`, "head:seen", "row::x|rests"]);
  await act(async () => container.querySelector<HTMLElement>('[data-phone-fold="resting"]')!.click());
  expect(container.querySelector<HTMLElement>('[data-motion-key="head:seen"]')!.dataset.motionHolds).toBe("row::x|rests");
  await act(async () => container.querySelector<HTMLElement>('[data-phone-fold="resting"]')!.click());
});
