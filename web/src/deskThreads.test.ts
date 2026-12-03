import { describe, expect, it } from "vitest";
import type { DeskJob, DeskOutput } from "./desk";
import { freshRows, leftLive, listRows, mentionNames, nextThread, threadRow, threadShelf, threadStateWord } from "./deskThreads";
import type { AgentRow, DeskMission, DeskThreadRow, SessionPull } from "./snapshot";

function row(number: number, title = `post ${number}`): DeskThreadRow {
  return { number, opener: { kind: "operator" }, at_unix_ms: number, last_at_unix_ms: number, agent: "claude", title, text: title, text_cut: false, files: 0, attachments: [], preview: null, summary: null, replies: 0, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1 };
}

describe("nextThread (B9)", () => {
  it("walks the asking threads oldest first and starts again past the newest", () => {
    const asking = [3, 7, 12];
    expect(nextThread(asking, null)).toBe(3);
    expect(nextThread(asking, 3)).toBe(7);
    expect(nextThread(asking, 7)).toBe(12);
    expect(nextThread(asking, 12)).toBe(3);
    // A thread open that is not in the list: the next older-to-newer one after it.
    expect(nextThread(asking, 5)).toBe(7);
  });

  it("opens nothing when no thread counts", () => {
    expect(nextThread([], 4)).toBeNull();
  });
});

describe("listRows (B46)", () => {
  it("draws the loaded older pages before the newest, with a live row as the section has it now", () => {
    const section = { rows: [row(51), row(52)], live_rows: [{ ...row(2), state: "asking" as const, rev: 9 }] };
    const drawn = listRows([row(1), row(2), row(50)], section);
    expect(drawn.map((one) => one.number)).toEqual([1, 2, 50, 51, 52]);
    expect(drawn[1]!.state).toBe("asking");
  });

  it("never draws a loaded row twice once the newest list reached it", () => {
    const drawn = listRows([row(49), row(50)], { rows: [row(50), row(51)], live_rows: [] });
    expect(drawn.map((one) => one.number)).toEqual([49, 50, 51]);
  });

  it("finds an older thread the window holds through the live rows or its loaded pages", () => {
    const section = { rows: [row(60)], live_rows: [row(8)] };
    expect(threadRow(8, section)?.number).toBe(8);
    expect(threadRow(3, section, [row(3)])?.number).toBe(3);
    expect(threadRow(4, section, [row(3)])).toBeNull();
  });
});

describe("threadStateWord (D-11, design 10)", () => {
  const t = (key: string, values?: Record<string, unknown>) => (values ? `${key} ${JSON.stringify(values)}` : key);
  it("names a waiting thread's place only when the core sent one", () => {
    expect(threadStateWord("waiting", 3, t)).toBe('desk.threadState.waiting {"place":3}');
    expect(threadStateWord("waiting", null, t)).toBe("desk.threadState.waitingUnplaced");
  });
});

describe("leftLive and freshRows (structure 4.2, review round 1 O2)", () => {
  it("reads once more only the loaded rows that left the live rows, and puts the fresh copy in their place", () => {
    const older = [row(3), row(4), row(5)];
    // 4 and 9 were live; 4 left and is loaded, 9 left but was never loaded, 5 is still live.
    expect(leftLive([4, 5, 9], [row(5)], older)).toEqual([4]);
    const ended = { ...row(4), state: "done" as const, rev: 2 };
    expect(freshRows(older, [ended, row(2)]).map((one) => [one.number, one.rev])).toEqual([[3, 1], [4, 2], [5, 1]]);
  });
});

describe("threadShelf (PRD Hide Bot 2 D-43, B47)", () => {
  const view = (id: string, extra: Partial<DeskOutput> = {}): DeskOutput => ({ id, kind: "doc", label: `${id}.md`, thumb: null, seen: true, pr_state: null, device_id: "mac", checkout: "/repo", path: `/repo/${id}.md`, url: null, ...extra });
  const pull = (number: number): SessionPull => ({ url: `https://example.test/pr/${number}`, number, title: `PR ${number}`, state: "pending", own: true, holders: [], stale: false, last_read_at_unix_ms: null });
  const mission: DeskMission = { id: "mission-126", title: "1.3.1 릴리스", status: "running", done: 1, total: 3, turn: null, delay: null };
  const card = (pane: string, extra: Partial<DeskJob>) => ({ id: `pane:${pane}`, pane_id: pane, project: { workspace_id: `w-${pane}`, label: pane }, outputs: [], mission: null, ...extra }) as DeskJob;
  // A row's pull requests are its family's, a Conductor's workers' among them.
  const rows = new Map([["c1", { pulls: { pulls: [pull(3420), pull(3421)] } }], ["p2", { pulls: { pulls: [pull(3421)] } }]] as [string, AgentRow][]);

  it("gathers each mission, View and pull request of the thread's sessions once, and the Views the bot opened in this thread", () => {
    const shared = view("shared");
    const cards = [
      card("c1", { mission, outputs: [view("plan"), shared] }),
      card("p2", { mission, outputs: [shared] }),
    ];
    const files = [{ ...view("bot-own"), pane_id: null, thread: 9 }, { ...view("other-thread"), pane_id: null, thread: 4 }];
    const shelf = threadShelf(9, cards, rows, files);
    expect(shelf.missions.map((one) => one.id)).toEqual(["mission-126"]);
    expect(shelf.outputs.map((one) => one.id)).toEqual(["plan", "shared", "bot-own"]);
    expect(shelf.pulls.map((one) => one.number)).toEqual([3420, 3421]);
    // Each opens as from the tab of the session that holds it; the bot's own View belongs to no project.
    expect(shelf.pullPane.get(pull(3421).url)).toBe("c1");
    expect(shelf.outputProject.get("mac:/repo:plan")).toBe("w-c1");
    expect(shelf.outputProject.has("mac:/repo:bot-own")).toBe(false);
  });

  // Operator 2026-12-03: report.md stood twice, once as the session's View in its checkout and once as the bot's on
  // Desk's desk.
  it("lists a file two openers each opened in a View of their own once, not looked at while either View is not", () => {
    const sessions = view("report");
    const bots = { ...view("report", { id: "desk-report", checkout: "desk", seen: false }), pane_id: null, thread: 9 };
    const shelf = threadShelf(9, [card("c1", { outputs: [sessions] })], new Map(), [bots]);
    expect(shelf.outputs.map((one) => [one.id, one.seen])).toEqual([["report", false]]);
  });

  it("gathers nothing for a thread whose sessions made nothing", () => {
    const shelf = threadShelf(9, [card("p3", {})], new Map(), []);
    expect([shelf.missions, shelf.outputs, shelf.pulls]).toEqual([[], [], []]);
  });
});

describe("mentionNames", () => {
  it("reads each session and project mention as the name its chip shows, and leaves other words as they are", () => {
    expect(mentionNames("서명은 @session(h1:p2 release-check)에서 보고 @project(~/projects/shop-app shop-app)에 올려요")).toBe("서명은 release-check에서 보고 shop-app에 올려요");
    expect(mentionNames("@session(w1:p3 Windows 설치 확인) 끝났어요 @someone")).toBe("Windows 설치 확인 끝났어요 @someone");
  });
});
