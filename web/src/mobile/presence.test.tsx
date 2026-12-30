// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ThreadAutos } from "../components/desk/thread-face";
import { PHONE_THREAD_AUTOS } from "./botAutomations";
import { GatheredList, usePresences, type ConnectableHost, type Watch } from "./Gathered";
import { HOSTS_KEY } from "./hosts";
import { watchHost } from "./presence";
import { type PhoneAutomation, type PhoneBot, type PhoneBotAsk, type PhoneMission, type PhoneNotices, type PhoneThreadRow, type ServerFrame } from "./protocol";
import { patch, usePhone } from "./store";
import { notice } from "../../test/notices";

/** The sockets the watcher opened, in order; each is a stand-in the test speaks for. */
const sockets = vi.hoisted(() => [] as { onopen: (() => void) | null; onmessage: ((event: { data: string }) => void) | null; sent: string[] }[]);
vi.mock("./relaySocket", () => ({
  RelaySocket: class {
    readyState = 1;
    onopen: unknown = null;
    onmessage: unknown = null;
    onclose: unknown = null;
    sent: string[] = [];
    constructor() { sockets.push(this as never); }
    send(text: string) { this.sent.push(text); }
    close() {}
  },
}));
vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

const MAC = { room: "a".repeat(43), name: "MacBook", noiseKey: "k".repeat(43), credential: "own", protocol: 5, lastSeen: null };
const MINI = { ...MAC, room: "b".repeat(43), name: "맥미니", credential: "mini" };

function mission(id: string, over: Partial<PhoneMission> = {}): PhoneMission {
  return {
    id, title: `Mission ${id}`, device_id: "local", device_label: null, status: "running", decision: null, question: null, answer: null, answer_failed: null,
    landing_order: [], created_at_unix_ms: 1_000, started_at_unix_ms: 1_000, closed_at_unix_ms: null, stale: false,
    conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: null }, nodes: [], ...over,
  };
}

const initial = usePhone.getState();
const assign = vi.fn();
let container: HTMLDivElement;
/** The list as the list screen gives it: the other computers watched while it is on screen. */
function Gathered({ hosts, activeRoom, watch }: { hosts: ConnectableHost[]; activeRoom: string; watch: Watch }) {
  const presence = usePresences(hosts, activeRoom, watch);
  return <GatheredList hosts={hosts} activeRoom={activeRoom} dim={false} presence={presence} />;
}

/** A computer's notice list frame standing these items in 내 차례, counted as its core counts them. */
function listing(items: [PhoneNotices["items"][number]["kind"], PhoneNotices["items"][number]["place"]][]): Extract<ServerFrame, { type: "notices" }> {
  return { type: "notices", items: items.map(([kind, place]) => notice(kind, place, "needs_you")), omitted: 0, needs_you: items.length };
}

let root: Root;

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("location", { ...window.location, assign });
  sockets.length = 0;
  container = document.createElement("div");
  root = createRoot(container);
  patch({ groups: [], missions: [], listScope: "all", connected: true });
});

afterEach(async () => {
  await act(async () => root.unmount());
  usePhone.setState(initial, true);
  localStorage.clear();
  assign.mockReset();
  vi.unstubAllGlobals();
});

// One number (docs/UI_BEHAVIOR.md, the phone's 모두): a mission that is its own 내 차례 item on another computer counts and stands in
// 모두's 내 차례 as that computer counts it, with its mark, and opens on that computer.
it("gathers another computer's missions that are their own 내 차례 item from its missions frame", async () => {
  await act(async () => root.render(<Gathered hosts={[MAC, MINI]} activeRoom={MAC.room} watch={watchHost} />));
  expect(sockets).toHaveLength(1);
  const send = async (frame: unknown) => act(async () => sockets[0]!.onmessage!({ data: JSON.stringify(frame) }));
  const merge = mission("m-merge", { title: "Merge permission", decision: "Merge?" });
  await send({ type: "hello" });
  // Before its list, the computer is still connecting: its missions wait for the list rather than stand alone.
  await send({ type: "missions", failed: false, items: [merge, mission("m-run")] });
  await send(listing([["mission_ask", { kind: "mission", device: "local", id: "m-merge" }]]));
  expect(container.querySelector('[data-phone-group="needs_you"]')).toBeNull();
  await send({ type: "agents", groups: [], devices: [] });

  const needs = container.querySelector('[data-phone-group="needs_you"]')!;
  expect(needs.querySelector("[data-phone-group-count]")!.textContent).toBe("1");
  const row = container.querySelector<HTMLElement>(`[data-phone-gathered-mission="${MINI.room}|m-merge"]`)!;
  expect(row.textContent).toContain("Merge permission");
  // Only that computer has rows here, so its row names no computer.
  expect(row.querySelector("[data-phone-computer]")).toBeNull();
  expect(container.querySelectorAll("[data-phone-mission]")).toHaveLength(1);
  await act(async () => row.querySelector<HTMLElement>("[data-phone-mission]")!.click());
  expect(assign).toHaveBeenCalledWith(`/?host=${MINI.room}&mission=m-merge`);

  // Resolved there, it leaves here.
  await send(listing([]));
  expect(container.querySelector('[data-phone-group="needs_you"]')).toBeNull();
});

// Operator 2026-12-22: the computer waits to hear that its refusal was read and closes the socket then; a watcher that closed it
// first could take that word with it.
it("confirms the refusal of a computer that let this phone go and leaves the closing to it", async () => {
  const changed = vi.fn();
  const stop = watchHost(MINI, changed);
  const socket = sockets[0]! as (typeof sockets)[number] & { onclose: () => void; close: () => void };
  const closed = vi.spyOn(socket, "close");
  socket.onmessage!({ data: JSON.stringify({ type: "refused", reason: "revoked" }) });
  expect(socket.sent.map((text) => JSON.parse(text))).toEqual([{ type: "ack", received: 1 }]);
  expect(closed).not.toHaveBeenCalled();
  socket.onclose();
  expect(changed).toHaveBeenLastCalledWith(expect.objectContaining({ online: false, revoked: true }));
  stop();
});

// mission-184 H6: the line that watches a computer carries a person's Done to it, and one lost on the way is said not to have landed.
it("sends Done over the line that watches the row's computer, and tells its answer and a lost line", async () => {
  await act(async () => root.render(<Gathered hosts={[MAC, MINI]} activeRoom={MAC.room} watch={watchHost} />));
  const socket = sockets[0]! as (typeof sockets)[number] & { onclose: () => void };
  const send = async (frame: unknown) => act(async () => socket.onmessage!({ data: JSON.stringify(frame) }));
  const row = { kind: "agent", device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "needs_you", mark: "turn", wait: null, descendants_working: 0, agent_kind: "claude", title: "Release", place: "shop", device_label: null, changed_at_unix_ms: 1_000, line: null, status_code: "question", demand: "question", emphasized: true, holds_notification: true, human_turn: { id: "agent-3.1", kind: "auth", place: "github.com/login", pane_id: "w1:p1", title: "Release", since_unix_ms: 1, own: true } };
  await send({ type: "hello" });
  await send({ type: "agents", groups: [{ group: "needs_you", count: 1, rows: [row] }], devices: [] });
  const done = () => container.querySelector<HTMLButtonElement>('[data-phone-human-done="agent-3.1"]')!;
  const sent = () => socket.sent.map((text) => JSON.parse(text) as Record<string, unknown>).filter((message) => message.type === "human_turn_done");
  await act(async () => done().click());
  expect(sent()).toEqual([{ type: "human_turn_done", request_id: expect.any(String), device_id: "local", pane_id: "w1:p1", declaration: "agent-3.1" }]);
  await send({ type: "human_turn_result", request_id: sent()[0]!.request_id, ok: false, reason: "unavailable" });
  expect(done().parentElement!.querySelector('[role="status"]')).not.toBeNull();
  await act(async () => done().click());
  expect(done().parentElement!.querySelector('[role="status"]')).toBeNull();
  await act(async () => socket.onclose());
  // The line is gone and is being made again: the row stays, and says the press did not land.
  expect(usePhone.getState().humanTurn).toMatchObject({ declaration: "agent-3.1", requestId: null, failed: true });
});

// mission-131: another computer's row in 모두 carries the mission chip of the mission it conducts there, read from that computer's
// own missions frame, as its own list would draw it.
it("gives another computer's row the chip of the mission it conducts there, from that computer's missions frame", async () => {
  await act(async () => root.render(<Gathered hosts={[MAC, MINI]} activeRoom={MAC.room} watch={watchHost} />));
  const send = async (frame: unknown) => act(async () => sockets[0]!.onmessage!({ data: JSON.stringify(frame) }));
  const row = { kind: "agent", device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "working", mark: "going", wait: null, descendants_working: 0, agent_kind: "claude", title: "Conductor", place: "shop", device_label: null, changed_at_unix_ms: 1_000, line: null, status_code: "working", demand: "none", emphasized: false, holds_notification: false };
  await send({ type: "hello" });
  await send({ type: "agents", groups: [{ group: "working", count: 1, rows: [row] }], devices: [] });
  const gathered = () => container.querySelector<HTMLElement>(`[data-phone-gathered="${MINI.room}|local|w1:p1"]`)!;
  expect(gathered().querySelector("[data-phone-row-mission]")).toBeNull();
  const conducted = mission("m-run", { conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: { device_id: "local", pane_id: "w1:p1" } } });
  await send({ type: "missions", failed: false, items: [conducted] });
  expect(gathered().querySelector('[data-session-row-head] [data-phone-row-mission="m-run"]')).not.toBeNull();
});

// mission-147, review rounds 1 and 2 (S5, S4): another computer's thread row in 모두 wears the chips of the missions it stands for
// from that computer's own missions frame, never the open computer's mission of the same id, and a chip opens that mission's page on
// that computer.
it("gives another computer's thread row the chips of its missions from that computer's frames, never the open computer's", async () => {
  const deploy: PhoneBot = { id: "deploy", name: "배포 점검", default: false, look: { animal: "fox", color: "teal" }, agent: "claude", model: null, effort: null, unread: false, turn: false, counts: { asking: 0, active: 1 }, more: false };
  const thread = { number: 12, bot: "deploy", at_unix_ms: 1_000, last_at_unix_ms: 1_000, last_reply_at_unix_ms: 1_000, agent: "claude", title: "다중 레포 PRD", files: 0, replies: 1, sessions: 1, state: "working", wait: null, unread: false, mark: "waiting", mark_read: false, blocked: null, rev: 1, line: null, missions: ["mission-1"] };
  // The open computer has a mission of the same id, which is not this row's.
  await act(async () => patch({ missions: [mission("mission-1", { title: "Mac's own" })] }));
  await act(async () => root.render(<Gathered hosts={[MAC, MINI]} activeRoom={MAC.room} watch={watchHost} />));
  const send = async (frame: unknown) => act(async () => sockets[0]!.onmessage!({ data: JSON.stringify(frame) }));
  await send({ type: "hello" });
  await send({ type: "bots", bots: [deploy], rows: [thread], asks: [] });
  await send({ type: "notices", items: [notice("bot_thread_working", { kind: "bot", device: "local", bot: "deploy", thread: 12 }, "working")], omitted: 0, needs_you: 0 });
  await send({ type: "agents", groups: [], devices: [] });
  const row = () => container.querySelector<HTMLElement>('[data-phone-gathered-bot-works] [data-phone-bot-work="12"]')!;
  expect(row()).not.toBeNull();
  expect(row().querySelector("[data-phone-row-mission]")).toBeNull();
  await send({ type: "missions", failed: false, items: [mission("mission-1", { title: "Mini's mission", nodes: [] })] });
  const chip = row().querySelector('[data-phone-row-mission="mission-1"]');
  expect(chip).not.toBeNull();
  await act(async () => row().querySelector<HTMLElement>('[data-phone-row-mission-open="mission-1"]')!.click());
  expect(assign).toHaveBeenCalledWith(`/?${new URLSearchParams({ host: MINI.room, mission: "mission-1" })}`);
});

// Operator 2026-12-23: a thread an automation keeps wears its mark on the bot's face. A thread's number is its own computer's, so
// in 모두 another computer's row is marked by that computer's automations, never by the open computer's of the same number.
it("marks each computer's thread rows by that computer's own automations", async () => {
  const deploy: PhoneBot = { id: "deploy", name: "배포 점검", default: false, look: { animal: "fox", color: "teal" }, agent: "claude", model: null, effort: null, unread: false, turn: false, counts: { asking: 0, active: 1 }, more: false };
  const thread: PhoneThreadRow = { number: 12, bot: "deploy", at_unix_ms: 1_000, last_at_unix_ms: 1_000, last_reply_at_unix_ms: 1_000, agent: "claude", title: "수강생 증가 알림", files: 0, replies: 1, sessions: 0, state: "thinking", wait: null, unread: false, mark: "going", mark_read: false, blocked: null, rev: 1, line: null };
  const daily = { id: "a1", name: "수강생 증가 알림", schedule: { kind: "daily", time: "09:00" }, next_run_at_unix_ms: 1, running: true, unseen: 0, records: [], bot: "deploy", thread: { number: 12, bot: "deploy", state: "working" } } as PhoneAutomation;
  const working = notice("bot_thread_working", { kind: "bot", device: "local", bot: "deploy", thread: 12 }, "working");
  await act(async () => patch({ bots: { bots: [deploy], rows: [thread], asks: [] }, notices: { items: [working], omitted: 0, needs_you: 0 }, automations: [daily] }));
  // As the app provides it: the open computer's automations for its own rows.
  await act(async () => root.render(<ThreadAutos.Provider value={PHONE_THREAD_AUTOS}><Gathered hosts={[MAC, MINI]} activeRoom={MAC.room} watch={watchHost} /></ThreadAutos.Provider>));
  const send = async (frame: unknown) => act(async () => sockets[0]!.onmessage!({ data: JSON.stringify(frame) }));
  await send({ type: "hello" });
  await send({ type: "bots", bots: [deploy], rows: [thread], asks: [] });
  await send({ type: "notices", items: [working], omitted: 0, needs_you: 0 });
  await send({ type: "agents", groups: [], devices: [] });
  const marked = () => ({
    there: container.querySelector('[data-phone-gathered-bot-works] [data-phone-bot-work="12"] [data-automation-face]') !== null,
    all: container.querySelectorAll("[data-phone-bot-work] [data-automation-face]").length,
  });
  expect(container.querySelectorAll('[data-phone-bot-work="12"]')).toHaveLength(2);
  expect(marked()).toEqual({ there: false, all: 1 });
  await send({ type: "automations", items: [daily], zone: "UTC" });
  expect(marked()).toEqual({ there: true, all: 2 });
});

// mission-147, review round 3 S1: another computer's thread line that its mission's session asks opens that session on that computer,
// by the supplied projection device and pane, whether or not that computer's list sent the session.
it.each([
  { device_id: "mini-1", pane_id: "w1:p2" },
  { device_id: "device-b", pane_id: "remote:device-b:pane:w1:p2" },
])("opens another computer's mission session on $device_id by its supplied address", async (key) => {
  const deploy: PhoneBot = { id: "deploy", name: "배포 점검", default: false, look: { animal: "fox", color: "teal" }, agent: "claude", model: null, effort: null, unread: false, turn: true, counts: { asking: 1, active: 0 }, more: false };
  const ask: PhoneBotAsk = { id: "desk:12:40", thread: 12, bot: "deploy", title: "다중 레포 PRD", since_unix_ms: 1_000, ask: { kind: "session", name: "conductor", line: "Allow git push?" }, ...key };
  await act(async () => root.render(<Gathered hosts={[MAC, MINI]} activeRoom={MAC.room} watch={watchHost} />));
  const send = async (frame: unknown) => act(async () => sockets[0]!.onmessage!({ data: JSON.stringify(frame) }));
  await send({ type: "hello" });
  await send({ type: "bots", bots: [deploy], rows: [], asks: [ask] });
  await send(listing([["bot_thread_asks", { kind: "bot", device: "local", bot: "deploy", thread: 12 }]]));
  await send({ type: "agents", groups: [], devices: [{ device_id: "mini-1", label: null, local: true, connected: true, needs_you: 0, working: 0 }] });
  const there = container.querySelector<HTMLElement>('[data-phone-gathered-bot-asks] [data-phone-bot-ask="desk:12:40"]')!;
  await act(async () => there.querySelector<HTMLElement>("button")!.click());
  expect(assign).toHaveBeenCalledWith(`/?${new URLSearchParams({ host: MINI.room, open: `${key.device_id}|${key.pane_id}` })}`);
});

// PRD Hide Bot 2 B37: a Hide Bot thread's question is one line of 내 차례 wherever it waits. In 모두, this computer's and another
// computer's stand with their computer's mark and are counted, and another computer's opens that computer at its card.
it("gathers this computer's and another computer's Hide Bot questions, and opens another computer's at its card there", async () => {
  const deploy: PhoneBot = { id: "deploy", name: "배포 점검", default: false, look: { animal: "fox", color: "teal" }, agent: "claude", model: null, effort: null, unread: false, turn: true, counts: { asking: 1, active: 0 }, more: false };
  const ask = (id: string, thread: number): PhoneBotAsk => ({ id, thread, bot: "deploy", title: "1.3.1 서명 확인해 줘", since_unix_ms: 1_000, ask: { kind: "bot", line: "서명 키를 새로 만들까요?" } });
  await act(async () => root.render(<Gathered hosts={[MAC, MINI]} activeRoom={MAC.room} watch={watchHost} />));
  const send = async (frame: unknown) => act(async () => sockets[0]!.onmessage!({ data: JSON.stringify(frame) }));
  await send({ type: "hello" });
  await send({ type: "bots", bots: [deploy], rows: [], asks: [ask("desk:12:40", 12)] });
  await send(listing([["bot_thread_asks", { kind: "bot", device: "local", bot: "deploy", thread: 12 }]]));
  await send({ type: "agents", groups: [], devices: [] });
  const needs = () => container.querySelector('[data-phone-group="needs_you"]');
  expect(needs()!.querySelector("[data-phone-group-count]")!.textContent).toBe("1");
  const there = container.querySelector<HTMLElement>('[data-phone-gathered-bot-asks] [data-phone-bot-ask="desk:12:40"]')!;
  expect(there.textContent).toContain("서명 키를 새로 만들까요?");
  expect(there.querySelector("[data-phone-computer]")).toBeNull();
  await act(async () => there.querySelector<HTMLElement>("button")!.click());
  expect(assign).toHaveBeenCalledWith(`/?${new URLSearchParams({ host: MINI.room, open: "hide:bot|desk:12:40" })}`);
  // This computer's own question stands beside it with this computer's mark.
  await act(async () => patch({ bots: { bots: [deploy], rows: [], asks: [ask("desk:3:7", 3)] }, notices: listing([["bot_thread_asks", { kind: "bot", device: "local", bot: "deploy", thread: 3 }]]) }));
  expect(needs()!.querySelector("[data-phone-group-count]")!.textContent).toBe("2");
  const here = [...container.querySelectorAll<HTMLElement>('[data-phone-bot-ask="desk:3:7"]')];
  expect(here).toHaveLength(1);
  // Two computers' questions now: each names its computer.
  expect(here[0]!.querySelector("[data-phone-computer]")?.getAttribute("data-phone-computer")).toBe("MacBook");
  expect(there.querySelector("[data-phone-computer]")?.getAttribute("data-phone-computer")).toBe("맥미니");
  // Answered there, it leaves here.
  await send({ type: "bots", bots: [deploy], rows: [], asks: [] });
  await send(listing([]));
  expect(container.querySelector('[data-phone-bot-ask="desk:12:40"]')).toBeNull();
});

// A Mac from before the computer name gives its host name in its hello, and the phone keeps it as sent; the list on screen reads
// the saved name (gathered.test.tsx).
it("keeps the name another computer's hello gives, an older Mac's host name as it is", async () => {
  patch({ groups: [{ group: "needs_you", count: 1, rows: [{ kind: "agent", device_id: "mac", pane_id: "p1", root_pane_id: "p1", group: "needs_you", mark: "turn", wait: null, descendants_working: 0, agent_kind: "claude", title: "p1", place: null, device_label: null, changed_at_unix_ms: 1, line: null, status_code: "waiting", demand: "none", emphasized: true, holds_notification: true }] }] });
  await act(async () => root.render(<Gathered hosts={[MAC, MINI]} activeRoom={MAC.room} watch={watchHost} />));
  const send = async (frame: unknown) => act(async () => sockets[0]!.onmessage!({ data: JSON.stringify(frame) }));
  await send({ type: "hello", mac_name: "old-mini.local" });
  await send({ type: "agents", groups: [{ group: "seen", count: 1, rows: [{ kind: "agent", device_id: "mini", pane_id: "p2", root_pane_id: "p2", group: "seen", mark: "quiet", wait: null, descendants_working: 0, agent_kind: "claude", title: "p2", place: null, device_label: null, changed_at_unix_ms: 2, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false }] }], devices: [] });
  const saved = () => (JSON.parse(localStorage.getItem(HOSTS_KEY) ?? "[]") as { room: string; name: string }[]).find((host) => host.room === MINI.room)?.name;
  await vi.waitFor(() => expect(saved()).toBe("old-mini.local"));
});

// A list observer is paced like the phone's own session (docs/relay-protocol/routing.md, Who paces what): it asks in its first frame
// and confirms what it receives by count to a computer whose hello paces by them; a computer whose hello does not is told nothing.
it("asks the computer it watches to pace its list and confirms them once that computer's hello says it does", async () => {
  const stops = [watchHost(MINI, () => undefined), watchHost(MAC, () => undefined)];
  const [paced, older] = sockets;
  const sent = (socket: typeof paced) => socket!.sent.map((text) => JSON.parse(text) as Record<string, unknown>);
  for (const socket of [paced, older]) socket!.onopen!();
  expect(sent(paced)[0]).toEqual({ client_kind: "phone", token: "mini", acks: true, usage: true, pdf: true });
  paced!.onmessage!({ data: JSON.stringify({ type: "hello", acks: true }) });
  paced!.onmessage!({ data: JSON.stringify({ type: "meta", push_mode: "app_closed", other_phones: 0 }) });
  older!.onmessage!({ data: JSON.stringify({ type: "hello" }) });
  older!.onmessage!({ data: JSON.stringify({ type: "meta", push_mode: "app_closed", other_phones: 0 }) });
  for (const socket of [paced, older]) socket!.onmessage!({ data: JSON.stringify({ type: "meta", push_mode: "app_closed", other_phones: 0 }) });
  expect(sent(paced).slice(1).filter((message) => message.type !== "ping")).toEqual([{ type: "ack", received: 3 }]);
  expect(sent(older).slice(1).filter((message) => message.type !== "ping")).toEqual([]);
  for (const stop of stops) stop();
});

it("says a watched computer has sent all its first lists once the ping behind its hello is answered", () => {
  const seen: Record<string, unknown>[] = [];
  const stop = watchHost(MINI, (presence) => seen.push(presence));
  const send = (frame: unknown) => sockets[0]!.onmessage!({ data: JSON.stringify(frame) });
  send({ type: "hello" });
  expect(sockets[0]!.sent.map((text) => JSON.parse(text) as object)).toContainEqual({ type: "ping", id: 0 });
  send({ type: "agents", groups: [], devices: [] });
  expect(seen.at(-1)).not.toHaveProperty("whole");
  send({ type: "pong", id: 0 });
  expect(seen.at(-1)).toMatchObject({ online: true, whole: true, gathered: [] });
  stop();
});

it("keeps the usage a watched computer sends for its place in the gathered view, and none from one that sends none", () => {
  const seen: Record<string, unknown>[] = [];
  const stop = watchHost(MINI, (presence) => seen.push(presence));
  const send = (frame: unknown) => sockets[0]!.onmessage!({ data: JSON.stringify(frame) });
  send({ type: "hello" });
  send({ type: "agents", groups: [], devices: [] });
  expect(seen.at(-1), "a computer from before it").toMatchObject({ usage: null });
  send({ type: "hello", look_code: true });
  const usage = { preferences: { pinned: [], hidden: [] }, agents: [{ agent: "codex", limits: { state: "loading" } }] };
  send({ type: "usage", ...usage });
  expect(seen.at(-1)).toMatchObject({ online: true, usage });
  stop();
});
