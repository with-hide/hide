import { describe, expect, it } from "vitest";
import type { DeskOutput } from "./desk";
import { freshRows, leftLive, listRows, nextThread, threadRow, threadStateWord, threadToLook } from "./deskThreads";
import type { DeskThreadRow } from "./snapshot";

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

describe("threadToLook (mission-132 bot-reads, from the core's made, mission-135)", () => {
  const view = (id: string, extra: Partial<DeskOutput> = {}): DeskOutput => ({ id, kind: "doc", label: `${id}.md`, thumb: null, seen: true, pr_state: null, device_id: "mac", checkout: "/repo", path: `/repo/${id}.md`, url: null, ...extra });

  it("names the first View not looked at, its project and how many wait, never a pull request", () => {
    const made = { outputs: [{ ...view("pr", { kind: "pr" as const, seen: false }), project: "w1" }, { ...view("seen"), project: "w1" }, { ...view("plan", { seen: false }), project: "w2" }, { ...view("bot", { seen: false }), project: null }] };
    expect(threadToLook(made)).toEqual({ output: view("plan", { seen: false }), project: "w2", count: 2 });
  });

  it("names nothing while every View was looked at, or from a core that sends no made", () => {
    expect(threadToLook({ outputs: [{ ...view("seen"), project: null }] })).toBeNull();
    expect(threadToLook(undefined)).toBeNull();
  });
});
