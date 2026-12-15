// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { DeskThreadRow } from "../../snapshot";
import { TooltipProvider } from "../ui/tooltip";
import { DeskThreadList, DeskThreadRowView } from "./desk-thread-list";

const read = vi.hoisted(() => vi.fn());
vi.mock("../../deskThreadCall", () => ({ callDeskThreads: read }));

let root: Root;
// What the clamped post holds past its six lines; jsdom lays nothing out, so each test says it.
let overflow = 0;
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockImplementation(() => 60 + overflow);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockImplementation(() => 60);
  const container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  document.body.replaceChildren();
});

const post = (text: string): DeskThreadRow => ({ number: 4, opener: { kind: "operator" }, at_unix_ms: 1, last_at_unix_ms: 1, agent: "claude", title: text, text, text_cut: false, files: 0, attachments: [], preview: null, summary: null, replies: 0, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1 });

async function render(row: DeskThreadRow): Promise<string[]> {
  const opened: string[] = [];
  await act(async () => root.render(<TooltipProvider><DeskThreadRowView row={row} selected={false} jobs={{}} onOpen={() => opened.push("open")} /></TooltipProvider>));
  return opened;
}
const text = () => document.querySelector<HTMLElement>("[data-desk-thread-text]")!;
const toggle = () => document.querySelector<HTMLElement>("[data-desk-thread-text-toggle]");

// Operator 2026-12-03: the row showed the post on one line only.
it("shows a post in up to six lines, and past them unfolds and folds it on the row without opening the thread", async () => {
  overflow = 40;
  const opened = await render(post("1.3.1 릴리스 전에 서명, Windows 설치, TestFlight 빌드 번호까지 한 번에 확인해 줘.\n둘째 줄\n셋째 줄\n넷째 줄"));
  expect(text().className).toContain("line-clamp-6");
  expect(text().dataset.deskThreadText).toBe("folded");
  await act(async () => toggle()!.click());
  expect(text().className).not.toContain("line-clamp-6");
  expect(toggle()!.getAttribute("aria-expanded")).toBe("true");
  await act(async () => toggle()!.click());
  expect(text().dataset.deskThreadText).toBe("folded");
  expect(opened).toEqual([]);
});

it("offers no fold for a post that fits its six lines", async () => {
  overflow = 0;
  await render(post("배포 점검해 줘"));
  expect(text().dataset.deskThreadText).toBe("short");
  expect(toggle()).toBeNull();
});

// Operator 2026-12-03: 더 보기 showed only the row's part of a long post.
it("ends a post the row holds only part of in …, and 더 보기 reads it whole from its thread", async () => {
  overflow = 0;
  const whole = "배포 점검해 줘\n둘째 줄\n…\n열째 줄까지 다";
  read.mockResolvedValue({ ok: true, value: { head: { item: 1, text: whole, mentions: [], attachments: [], at_unix_ms: 1 } } });
  const opened = await render({ ...post("배포 점검해 줘"), text_cut: true });
  expect(text().textContent).toBe("배포 점검해 줘…");
  expect(text().dataset.deskThreadText).toBe("folded");
  await act(async () => toggle()!.click());
  expect(read).toHaveBeenCalledWith({ read: { thread: 4 } });
  expect(text().textContent).toBe(whole);
  expect(text().dataset.deskThreadText).toBe("whole");
  await act(async () => toggle()!.click());
  await act(async () => toggle()!.click());
  expect(read).toHaveBeenCalledTimes(1);
  expect(opened).toEqual([]);
});

// Operator 2026-12-04: a press anywhere on a row opened its thread, so no drag could select a post's words.
it("opens a thread from its reply bar alone, a button the keyboard reaches, and from nothing else on the row", async () => {
  overflow = 40;
  const file = { name: "계약서.pdf", bytes: 10, path: "/state/desk-attachments/계약서.pdf" };
  // No reply yet: the bar is drawn all the same and is still the row's one way in.
  const opened = await render({ ...post("배포 점검해 줘"), files: 1, attachments: [file] });
  const row = document.querySelector<HTMLElement>("[data-desk-thread-row]")!;
  const outside = [row, ...row.querySelectorAll<HTMLElement>("*")].filter((one) => !one.closest("[data-desk-thread-bar]"));
  for (const one of outside) await act(async () => { one.dispatchEvent(new MouseEvent("click", { bubbles: true })); });
  expect(opened).toEqual([]);
  const open = row.querySelector<HTMLButtonElement>("[data-desk-thread-bar] button[data-desk-thread-open]")!;
  expect(open.tabIndex).toBe(0);
  expect(open.getAttribute("aria-label")).toBe("배포 점검해 줘");
  await act(async () => open.click());
  expect(opened).toEqual(["open"]);
});

// A post of files alone has no title, and its bar is still the row's one way in.
it("names the bar of a post with no title by what it does", async () => {
  overflow = 0;
  await render({ ...post(""), files: 1, attachments: [{ name: "계약서.pdf", bytes: 10, path: "/state/desk-attachments/계약서.pdf" }] });
  expect(document.querySelector("[data-desk-thread-open]")!.getAttribute("aria-label")).toBe("Open thread");
});

// Doop `가독성 (Slack처럼) 12-03` (RoomPost `cont`): my posts minutes apart read as one group, the later dropping its
// face and head, an unread post among them too; a press on a post's reply bar opens its thread.
it("groups my posts under five minutes apart, an unread one too, and opens a thread from its bar", async () => {
  overflow = 0;
  const minute = 60_000;
  const at = new Date(2026, 11, 3, 9, 0).getTime();
  const rows = [
    { ...post("one"), number: 1, at_unix_ms: at },
    { ...post("two"), number: 2, at_unix_ms: at + 2 * minute },
    { ...post("three"), number: 3, at_unix_ms: at + 3 * minute, unread: true, replies: 1 },
    { ...post("four"), number: 4, at_unix_ms: at + 20 * minute, unread: true, replies: 2 },
  ];
  const opened: number[] = [];
  await act(async () => root.render(<TooltipProvider><DeskThreadList rows={rows} more={false} open={null} jobs={{}} empty={null} onMore={() => {}} onOpen={(thread) => opened.push(thread)} onCancel={() => {}} /></TooltipProvider>));
  const grouped = [...document.querySelectorAll<HTMLElement>("[data-desk-thread-row]")].map((row) => row.dataset.deskThreadGrouped ?? "");
  expect(grouped, "two and three join one; four is past five minutes").toEqual(["", "true", "true", ""]);
  expect(document.querySelectorAll("[data-desk-thread-row='2'] [data-my-face]")).toHaveLength(0);
  expect(document.querySelectorAll("[data-desk-thread-row='1'] [data-my-face]")).toHaveLength(1);
  await act(async () => document.querySelector<HTMLElement>("[data-desk-thread-open='4']")!.click());
  expect(opened).toEqual([4]);
});

// with-hide/hide issue 3819 (operator 2026-12-09, Doop IU3tK-WzHi option 1): no `새 글 N` line; a post whose dot, the
// core's, is a finished reply not read stands on a green wash, one whose question is not read on a yellow one (operator
// 2026-12-10); none for a stopped reply to read, while the dot says its bot or session is at work, or once read, and the
// open thread's post keeps the selection's fill; the bold words stay with the core's unread.
it("washes a finished post green and an unread question yellow, not one stopped, at work, read or open, and draws no new-posts line", async () => {
  overflow = 0;
  const rows: DeskThreadRow[] = [
    { ...post("read"), number: 1 },
    { ...post("finished"), number: 2, unread: true, mark: "done" },
    { ...post("stopped"), number: 3, state: "stopped", unread: true, mark: "unread" },
    { ...post("asks"), number: 4, state: "asking", unread: true, mark: "turn" },
    { ...post("asked and read"), number: 5, state: "asking", mark: "turn", mark_read: true },
    { ...post("thinking"), number: 6, state: "thinking", unread: true, mark: "going" },
    { ...post("session works"), number: 7, state: "working", unread: true, mark: "waiting" },
    { ...post("open"), number: 8, unread: true, mark: "done" },
  ];
  await act(async () => root.render(<TooltipProvider><DeskThreadList rows={rows} more={false} open={8} jobs={{}} empty={null} onMore={() => {}} onOpen={() => {}} /></TooltipProvider>));
  const drawn = [...document.querySelectorAll<HTMLElement>("[data-desk-thread-row]")];
  const washed = drawn.filter((row) => row.dataset.deskThreadWash).map((row) => [row.dataset.deskThreadRow, row.dataset.deskThreadWash]);
  expect(washed).toEqual([["2", "wash-done"], ["4", "wash-turn"]]);
  for (const [number, wash] of washed) expect(drawn.find((row) => row.dataset.deskThreadRow === number)!.classList.contains(wash!)).toBe(true);
  expect(drawn.find((row) => row.dataset.deskThreadRow === "8")!.classList.contains("bg-selected")).toBe(true);
  expect(drawn.find((row) => row.dataset.deskThreadRow === "6")!.querySelector("[data-desk-thread-text]")!.className).toContain("font-semibold");
  expect(document.body.textContent).not.toContain("new");
});

// mission-132 `find`: a find's hit on a post of the room lights its term in the post's words, as a session's find
// lights its message, and brings that post to the middle; each step brings it again.
it("lights a find's term in the post it shows and brings that post to the middle", async () => {
  const scrolled: string[] = [];
  Element.prototype.scrollIntoView = function (this: Element) { scrolled.push(this.textContent ?? ""); };
  const rows = [{ ...post("배포 PORT 점검"), number: 1 }, { ...post("다른 글"), number: 2 }];
  const draw = (at: string) => root.render(<TooltipProvider><DeskThreadList rows={rows} more={false} open={null} jobs={{}} empty={null} found={{ thread: 1, term: "port", at }} onMore={() => {}} onOpen={() => {}} onCancel={() => {}} /></TooltipProvider>);
  await act(async () => draw("1/1:1"));
  const found = document.querySelectorAll<HTMLElement>("[data-desk-found]");
  expect([...found].map((row) => row.dataset.deskThreadRow)).toEqual(["1"]);
  expect(found[0]!.querySelector("[data-markdown-lit]")?.textContent).toBe("PORT");
  expect(scrolled).toEqual(["PORT"]);
  await act(async () => draw("1/1:1 again"));
  expect(scrolled).toEqual(["PORT", "PORT"]);
});

// mission-132 `find`: the core finds a post by its whole text; a hit past what the row holds shows the post whole, read
// back as 더 보기 reads it, with the term lit there.
it("shows a found post whole when its term stands past what the row holds, and lights it there", async () => {
  Element.prototype.scrollIntoView = () => undefined;
  const head = "x".repeat(1024);
  read.mockResolvedValue({ ok: true, value: { head: { item: 1, text: `${head} 끝에 Deploy`, mentions: [], attachments: [], at_unix_ms: 1 } } });
  const rows = [{ ...post(head), number: 1, text_cut: true }];
  await act(async () => root.render(<TooltipProvider><DeskThreadList rows={rows} more={false} open={null} jobs={{}} empty={null} found={{ thread: 1, term: "deploy", at: "1/1:1" }} onMore={() => {}} onOpen={() => {}} onCancel={() => {}} /></TooltipProvider>));
  expect(read).toHaveBeenCalledWith({ read: { thread: 1 } });
  const row = document.querySelector<HTMLElement>("[data-desk-found]")!;
  expect(row.querySelector("[data-desk-thread-text]")?.getAttribute("data-desk-thread-text")).toBe("whole");
  expect(row.querySelector("[data-markdown-lit]")?.textContent).toBe("Deploy");
});

// PRD external-connections B11, D-34: a post names who wrote it; an outside connection by the name it had, with the
// `외부 연결` chip and its letter face in the automation's face slot, and never as the operator's `나`.
it("names an outside connection's post by its name and chip, an automation's by its own, and the operator's as me", async () => {
  const names = async (opener: DeskThreadRow["opener"]) => {
    await render({ ...post("hello"), opener });
    const author = document.querySelector<HTMLElement>("[data-desk-thread-author]")!;
    return { text: author.textContent, chip: author.querySelector("[data-post-author-chip]")?.getAttribute("data-post-author-chip") ?? null, face: document.querySelector("[data-connection-face]") !== null };
  };
  expect(await names({ kind: "connection", id: "c1", name: "Hermes" })).toMatchObject({ chip: "connection", face: true });
  expect((await names({ kind: "connection", id: "c1", name: "Hermes" })).text).toContain("Hermes");
  expect(await names({ kind: "automation", id: "a1", name: "daily", day: "12-06" })).toMatchObject({ chip: "automation", face: false });
  expect(await names({ kind: "operator", from: "Muse" })).toEqual({ text: "Me · via Muse", chip: null, face: false });
  expect(await names({ kind: "operator" })).toMatchObject({ chip: null, face: false });
});

// Operator 2026-12-06: `답글 n · 1시간 전` takes the pointer for its time's hover title and opens the thread as the bar
// does, so it shows the bar's hand rather than the text cursor.
it("opens the thread from the reply words with the bar's hand", async () => {
  const opened = await render({ ...post("배포 점검해 줘"), replies: 2, last_reply_at_unix_ms: 1 } as DeskThreadRow);
  const words = document.querySelector<HTMLElement>("[data-desk-thread-replies]")!.closest<HTMLElement>("[data-slot='row-overlay-press']")!;
  expect(words.classList).toContain("cursor-pointer");
  expect(words.classList).toContain("pointer-events-auto");
  await act(async () => words.click());
  expect(opened).toEqual(["open"]);
});
