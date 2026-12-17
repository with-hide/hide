// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Actions } from "../../actions";
import type { AccessConnection, AccessInvite, DeskOutsidePlace, DeskThreadRow } from "../../snapshot";
import { useShellStore } from "../../store";
import { TooltipProvider } from "../ui/tooltip";
import { OutsideTalks, outsideCount, outsideRows } from "./glance-connections";

// Contract B17, drawing 18 and inventory Q-16: the bot's talk from outside grouped by where it came from, the hotkey's
// first; a live connection's `⋯` and right-click hold 끊기, a cut one stays while it has a thread; a code stands over
// 연결하기, which only this machine's own window offers (B38).

/** The time every row is drawn at, inside a minute, so what it says does not turn with the clock the test runs on. */
const NOW = new Date(2026, 11, 15, 12, 42, 30).getTime();
const BOT = { id: "b1", face: { default: false, name: "마케팅", look: null, photo: null } };
const connection = (id: string, name: string, minutes = 3.5): AccessConnection => ({ id, name, mode: { kind: "bot", bot: "b1" }, program: null, created_ms: 0, last_used_ms: NOW - minutes * 60_000, post_count: 4, agent_count: 0, mission_count: 0 });
const invite = (id: string, name: string, left: number): AccessInvite => ({ id, name, mode: { kind: "bot", bot: "b1" }, created_ms: NOW - 600_000 + left, expires_ms: NOW + left } as AccessInvite);
const row = (number: number, title: string, minutes: number, from: Partial<DeskThreadRow>): DeskThreadRow => ({
  number, bot: "b1", opener: { kind: "operator" }, at_unix_ms: 1, last_at_unix_ms: NOW - minutes * 60_000, agent: "claude", title, text: title, text_cut: false, files: 0, attachments: [],
  preview: { kind: "text", text: `${title} 답` }, summary: null, replies: 1, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1, ...from,
});
const hotkey = row(9, "댓글에 뭐라고 답할지", 12, { source: "hotkey" });
const hermes = (number: number, title: string, minutes: number) => row(number, title, minutes, { source: "connection", opener: { kind: "connection", id: "c1", name: "Hermes" } });
const place = (name: DeskOutsidePlace["place"], extra: Partial<DeskOutsidePlace> = {}): DeskOutsidePlace => ({ place: name, threads: 1, last_at_unix_ms: 0, ...extra });

let root: Root;
const opened = vi.fn();
const menu = vi.fn();
beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: NOW });
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  opened.mockClear();
});
afterEach(async () => {
  await act(async () => root.unmount());
  document.body.innerHTML = "";
  useShellStore.setState({ deskThreads: null });
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

async function render({ outside = [], rows = [], sources = [], connections = [], invites = [], own = true, connectable = true, actions = {} }: { /** Null as a core that names no place sends none. */ outside?: DeskOutsidePlace[] | null; rows?: DeskThreadRow[]; sources?: DeskThreadRow[]; connections?: AccessConnection[]; invites?: AccessInvite[]; own?: boolean; connectable?: boolean; actions?: Partial<Actions> }) {
  useShellStore.setState({ deskThreads: { rows, live_rows: [], sources, asks: [], resting: [], sweep_rev: 0, bots: [{ bot: "b1", more: false, ...(outside ? { listed: 0, outside } : {}) }] } as never });
  await act(async () => root.render(<TooltipProvider><OutsideTalks bot={BOT} sources={sources} connections={connections} invites={invites} own={own} connectable={connectable} jobs={{}} presses={{ onOpen: opened, onMenu: menu }} actions={actions as Actions} onBack={() => undefined} onFold={() => undefined} /></TooltipProvider>));
}
const all = (selector: string) => [...document.body.querySelectorAll<HTMLElement>(selector)];
const groups = () => all("[data-desk-outside-place]").map((group) => [group.querySelector("h3")!.textContent, all(`[data-desk-outside-place][aria-label="${group.getAttribute("aria-label")}"] [data-desk-thread-row]`).map((line) => Number(line.dataset.deskThreadRow))]);
const items = () => all("[role='menuitem']").map((item) => item.textContent);

it("groups the talk by where it came from, the hotkey's first with no number, and a press opens the thread", async () => {
  const muse = row(30, "메모 정리", 500, { source: "program", opener: { kind: "operator", from: "Muse" } });
  const shell = row(31, "셸에서", 900, { source: "terminal" });
  const cut = row(32, "옛 연결", 2_000, { source: "connection", opener: { kind: "connection", id: "c0", name: "Hermes" } });
  await render({
    outside: [place("hotkey"), place("connection", { id: "c1", name: "Hermes", threads: 2 }), place("program", { name: "Muse" }), place("terminal"), place("connection", { id: "c0", name: "Hermes old" })],
    rows: [hermes(12, "이번 주 조회수 보내 줘", 60), muse, shell, cut, hermes(11, "다음 공개일 확인", 1_500), row(40, "Hide에서 연 스레드", 1, {})], sources: [hotkey], connections: [connection("c1", "Hermes")],
  });
  expect(groups()).toEqual([["Hide & Peek", [9]], ["Hermes2", [12, 11]], ["Muse1", [30]], ["Terminal1", [31]], ["Hermes old1", [32]]]);
  expect(all("[data-desk-thread-row='9'] [data-desk-thread-row-number]")).toHaveLength(0);
  expect(all("[data-desk-thread-row='12'] [data-desk-thread-row-number]")[0]!.textContent).toBe("#12");
  expect(all("[data-desk-thread-row='12'] [data-desk-thread-row-end]")[0]!.textContent).toBe("1h");
  await act(async () => all("[data-desk-thread-row='9'] [data-desk-thread-row-open]")[0]!.click());
  expect(opened).toHaveBeenCalledWith(9);
  // The connection that stands can be cut; the one cut already cannot.
  expect(all("[data-desk-outside-more]").map((one) => one.dataset.deskOutsideMore)).toEqual(["c1"]);
});

// A place past the core's cap, or any on a core that names none, is made from the threads read from it, so none is out of reach.
it("groups a thread whose place the core did not list by where it says it came from", async () => {
  const muse = row(30, "메모 정리", 100, { source: "program", opener: { kind: "operator", from: "Muse" } });
  const later = row(33, "메모 하나 더", 90, { source: "program", opener: { kind: "operator", from: "Muse" } });
  const shell = row(31, "빌드 로그 봐 줘", 200, { source: "terminal" });
  await render({ outside: [place("hotkey"), place("connection", { id: "c1", name: "Hermes", threads: 1 })], rows: [hermes(12, "이번 주 조회수 보내 줘", 60), muse, later], sources: [hotkey], connections: [connection("c1", "Hermes")] });
  expect(groups()).toEqual([["Hide & Peek", [9]], ["Hermes1", [12]], ["Muse2", [33, 30]]]);
  const rows = [hermes(12, "이번 주 조회수 보내 줘", 60), muse, shell];
  await render({ outside: null, rows, sources: [hotkey], connections: [connection("c1", "Hermes")] });
  expect(groups()).toEqual([["Hide & Peek", [9]], ["Hermes1", [12]], ["Muse1", [30]], ["Terminal1", [31]]]);
  expect(outsideCount(null, outsideRows(useShellStore.getState().deskThreads, "b1"), [connection("c1", "Hermes")])).toBe(4);
});

it("cuts a connection at once from its group's right-click", async () => {
  const revokeAccess = vi.fn();
  await render({ outside: [], connections: [connection("c1", "Hermes")], actions: { revokeAccess } });
  // It has not talked yet: it stands with when it last came by, since a press on it would open nothing.
  expect(groups()).toEqual([["Hermes3 min. ago", []]]);
  await act(async () => { all("[data-desk-outside-context='c1']")[0]!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
  expect(items()).toEqual(["Disconnect"]);
  await act(async () => all("[role='menuitem']")[0]!.click());
  expect(revokeAccess).toHaveBeenCalledWith("c1");
});

it("says what it is for with no talk yet, and offers 연결하기", async () => {
  await render({});
  expect(document.body.querySelector("[data-desk-outside]")?.textContent).toBe("OverviewOutside talksAn outside AI talks to this botConnect");
});

it("stands a code that waits, and one that ran out, over 연결하기", async () => {
  await render({ invites: [invite("i1", "slack-relay", 480_000), invite("i2", "nightly", -60_000)] });
  expect(all("[data-access-invite], [data-desk-outside-connect]").map((one) => one.dataset.accessInvite ?? "connect")).toEqual(["i1", "i2", "connect"]);
  expect(all("[data-access-invite]").map((one) => one.dataset.accessInviteExpired)).toEqual(["false", "true"]);
  expect([document.body.querySelector("[data-access-invite-copy='i1']"), document.body.querySelector("[data-access-invite-renew='i2']")].every(Boolean)).toBe(true);
});

it("shows the talk without controls in another computer's window, and no way to connect where a core keeps none", async () => {
  const talk = { outside: [place("connection", { id: "c1", name: "Hermes" })], rows: [hermes(12, "이번 주 조회수 보내 줘", 60)], connections: [connection("c1", "Hermes")], invites: [invite("i1", "slack-relay", 480_000)] };
  await render({ ...talk, own: false });
  expect([groups(), all("[data-desk-outside-more], [data-desk-outside-context], [data-access-invite], [data-desk-outside-connect]")]).toEqual([[["Hermes1", [12]]], []]);
  await render({ ...talk, connectable: false });
  expect(document.body.querySelector("[data-desk-outside-connect]")).toBeNull();
});

it("counts the places, one that has not talked yet and those past the core's cap among them", () => {
  expect(outsideCount({ outside: [place("hotkey"), place("connection", { id: "c1" })], outside_more: 2 }, [hotkey], [connection("c1", "Hermes"), connection("c2", "nightly")])).toBe(5);
  // A core before it names the places sends the hotkey's talk and the connections.
  expect(outsideCount(null, [hotkey], [connection("c1", "Hermes")])).toBe(2);
  expect(outsideCount(null, [], [])).toBe(0);
});
