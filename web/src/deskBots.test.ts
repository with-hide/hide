import { describe, expect, it } from "vitest";

import { botDraft, botEditOf, botTiles, handingCard, roomGroups, roomRows, rowProjectNames } from "./deskBots";
import { openBot, openSession, openThread, DESK_ROOM_CLOSED } from "./deskRoom";
import type { DeskBot, DeskBotPart, DeskJob, DeskThreadProject, DeskThreadRow } from "./snapshot";

const row = (number: number, bot: string | undefined, projects: { id: string; label: string }[] = []) => ({ number, bot, projects }) as unknown as DeskThreadRow;
const ROWS = [row(1, undefined), row(2, "b1", [{ id: "ws-app", label: "app" }]), row(3, "b1"), row(4, "b1", [{ id: "ws-app", label: "app" }, { id: "ws-api", label: "api" }]), row(5, "hide", [{ id: "ws-api", label: "api" }])];

describe("a bot's room", () => {
  it("lists its own threads alone, a row from an older core being the default bot's, filtered by where they went", () => {
    expect(roomRows(ROWS, "hide", null).map((one) => one.number)).toEqual([1, 5]);
    expect(roomRows(ROWS, "b1", null).map((one) => one.number)).toEqual([2, 3, 4]);
    expect(roomRows(ROWS, "b1", { kind: "project", id: "ws-app" }).map((one) => one.number)).toEqual([2, 4]);
    expect(roomRows(ROWS, "b1", { kind: "no_project" }).map((one) => one.number)).toEqual([3]);
    expect(roomRows(ROWS, "b9", null)).toEqual([]);
  });

  it("comes forward on its tile with the right side kept for it, 개요 where none is, and a thread or a session of another bot brings that bot's room", () => {
    const open = openThread(DESK_ROOM_CLOSED, 4, "b1");
    expect(open).toMatchObject({ bot: "b1", thread: 4, session: null });
    expect(openBot(open, "b1")).toBe(open);
    expect(openBot(open, "hide")).toMatchObject({ bot: "hide", thread: null, session: null });
    expect(openBot(open, "hide", { thread: 2, session: "w1:p9" })).toMatchObject({ bot: "hide", thread: 2, session: "w1:p9", from: null, desk: false });
    expect(openSession(open, "w1:p2", { thread: 5, bot: "hide" })).toMatchObject({ bot: "hide", thread: 5, session: "w1:p2" });
    expect(openSession(open, "w1:p3")).toMatchObject({ bot: "b1", thread: null, session: "w1:p3" });
  });
});

const BOT: DeskBot = {
  id: "b2", name: "배포 점검", default: false, look: { animal: "penguin", color: "teal" }, look_picked: true, photo: { name: "me.png", bytes: 9, path: "/sent/me.png" },
  agent: "claude", model: "opus", effort: "high", selection: { agent: "claude", model: "opus", effort: "high" }, project: { id: "ws-app", name: "app", gone: false },
  words: "세 줄로", memory: true, threads: 3, running: 1,
};

describe("a bot's settings as a save sends them", () => {
  it("sends every field of a new bot, its face only when one was picked", () => {
    const draft = { ...botDraft(null, { agent: "codex", model: null, effort: null }), name: "  리뷰  " };
    expect(botEditOf(null, draft, null)).toEqual({ name: "리뷰", agent: "codex", model: null, effort: null, profile: null, project: null, words: "", memory: true });
    const picked = { ...draft, look: { animal: "fox", color: "sage" } as const };
    expect(botEditOf(null, picked, null)).toMatchObject({ look: { animal: "fox", color: "sage" } });
    expect(botEditOf(null, { ...draft, photo: { kind: "new", url: "blob:x" } }, "stage-0")).toMatchObject({ photo: "stage-0" });
  });

  it("sends only what an edit changed, so another window's change to a field left alone stays", () => {
    const draft = botDraft(BOT, { agent: null, model: null, effort: null });
    expect(botEditOf(BOT, draft, null)).toEqual({});
    expect(botEditOf(BOT, { ...draft, words: "두 줄로", project: null }, null)).toEqual({ words: "두 줄로", project: null });
    // mission-132: a profile picked for the bot goes as its model does.
    expect(botEditOf(BOT, { ...draft, profile: "p-work" }, null)).toEqual({ profile: "p-work" });
  });

  it("takes the picture away with a picked look or the name's, and keeps it while only the name changes", () => {
    const draft = botDraft(BOT, { agent: null, model: null, effort: null });
    expect(botEditOf(BOT, { ...draft, name: "배포" }, null)).toEqual({ name: "배포" });
    expect(botEditOf(BOT, { ...draft, look: { animal: "cat", color: "teal" }, photo: { kind: "none" } }, null)).toEqual({ look: { animal: "cat", color: "teal" } });
    expect(botEditOf(BOT, { ...draft, look: null, photo: { kind: "none" } }, null)).toEqual({ look: null });
  });
});

describe("the bot that handed a session its task", () => {
  const card = (pane: string, bot: string | null, thread: number | null = null) => ({ id: `job-${pane}`, pane_id: pane, bot, thread }) as unknown as DeskJob;
  const jobs = (one: DeskJob[], named: DeskJob[] = []) => ({ jobs: one, named });
  it("is named by the session's card, the snapshot's before its thread page's, else by its thread's row, and by nothing else", () => {
    const thread = { cards: [card("p1", "b2"), card("p2", "b3")], row: row(9, "b4") };
    expect(handingCard("p1", jobs([card("p1", "b1")]), thread)?.bot).toBe("b1");
    // Past the snapshot's newest cards, the thread page still carries it; an ended session's tab reads its thread's row.
    expect(handingCard("p2", jobs([]), thread)?.bot).toBe("b3");
    expect(handingCard("p3", jobs([]), thread)?.bot).toBe("b4");
    // Outside any thread, a session no card names was handed by no bot this window can name.
    expect(handingCard("p3", jobs([card("p1", "b1")]), null)).toBeNull();
    expect(handingCard(null, jobs([card("p1", "b1")]), thread)).toBeNull();
  });

  it("past every cap and outside its thread, is the open session's card when the core names the thread that started it, never an ordinary session's", () => {
    // The core reads the thread from its line for the open conversation's session, past the cards and the thread rows.
    expect(handingCard("p4", jobs([card("p1", "b1")], [card("p4", "b4", 9)]), null)?.bot).toBe("b4");
    // A thread of Hide's own bot names no bot id: the default bot's.
    expect(handingCard("p4", jobs([], [card("p4", null, 9)]), null)).toEqual(expect.objectContaining({ bot: null, thread: 9 }));
    // An ordinary session's card names no thread: no bot, never Hide's by default.
    expect(handingCard("p5", jobs([], [card("p5", null)]), null)).toBeNull();
  });
});

// Drawing ⑫ (operator decision 2026-12-04): a thread's projects are the core's record (`DeskThreadRow.projects`), each
// named and judged gone by the core; its row names those other than its bot's working project, `+` when it also worked
// there.
describe("a bot's projects, case by case", () => {
  const CREATOR: DeskThreadProject = { id: "ws-creator", label: "creator", gone: false };
  const APP: DeskThreadProject = { id: "ws-hide-app", label: "hide-app", gone: false };
  const names = (projects: DeskThreadProject[], working: string | null) => {
    const named = rowProjectNames(row(0, "b1", projects), working);
    return `${named.add ? "+ " : ""}${named.projects.map((one) => (one.gone ? `(${one.label})` : one.label)).join(", ")}`;
  };

  it("1: working in creator, a row names hide-app alone with +", () => {
    expect([[CREATOR], [CREATOR], [CREATOR, APP], [CREATOR]].map((went) => names(went, CREATOR.id))).toEqual(["", "", "+ hide-app", ""]);
  });

  it("2: with no working project, a row names every project it worked in, none for one that worked nowhere", () => {
    expect([[APP], [CREATOR], []].map((went) => names(went, null))).toEqual(["hide-app", "creator", ""]);
  });

  it("3: moved from creator to hide-app, old threads keep creator and name it, + only where they also worked in hide-app", () => {
    expect([[APP], [CREATOR], [CREATOR, APP], [CREATOR]].map((went) => names(went, APP.id))).toEqual(["", "creator", "+ creator", "creator"]);
  });

  it("4: a project the core says is gone is named dimmed under the name the core gives, never one it does not", () => {
    const gone = { ...CREATOR, gone: true };
    expect(names([gone], CREATOR.id), "its own working project, gone or not, is never named").toBe("");
    expect(names([gone], APP.id)).toBe("(creator)");
    // A device's project, its device away, is listed by no catalog here and still not gone: the core says so.
    expect(names([{ id: "remote:mini:project:p", label: "p", gone: false }], null)).toBe("p");
  });
});

// PR 3553 review round 3, 3: 개요 is the core's parts of the bot as they come (`desk_threads.bots[].parts`), then a
// project only a session, a mission or a file lies in, then 프로젝트 없음.
describe("개요's groups", () => {
  const part = (project: DeskThreadProject | null, start: boolean, threads: number, recent: number[] = []): DeskBotPart => ({
    project, start, threads, recent: recent.map((number) => ({ number, title: `#${number}`, replies: 0, last_at_unix_ms: number })),
  });
  const card = (workspace: string | null, label = "") => ({ project: { workspace_id: workspace, label } });
  const drawn = (groups: ReturnType<typeof roomGroups<ReturnType<typeof card>, string>>) =>
    groups.map((one) => [one.project?.label ?? "없음", one.start, one.count, one.threads.map((thread) => thread.number), one.sessions.length, one.files.length]);

  it("keeps the core's parts, order and counts, and places each session and file in its project", () => {
    const parts = [part({ id: "w-start", label: "start", gone: false }, true, 12, [9, 8]), part({ id: "w-old", label: "old", gone: true }, false, 3, [5]), part(null, false, 2, [4])];
    const groups = roomGroups(parts, { sessions: [card("w-start", "start"), card("w-zed", "zed"), card(null)], missions: [card("w-api", "api")], files: ["f-start", "f-api"] }, (file) => (file === "f-start" ? { id: "w-start", label: "start" } : { id: "w-api", label: "api" }));
    expect(drawn(groups)).toEqual([
      ["start", true, 12, [9, 8], 1, 1],
      ["old", false, 3, [5], 0, 0],
      // A project only a session, a mission or a file lies in follows by name, listed and never gone.
      ["api", false, 0, [], 0, 1],
      ["zed", false, 0, [], 1, 0],
      ["없음", false, 2, [4], 1, 0],
    ]);
    expect(groups.find((one) => one.project?.id === "w-old")!.project!.gone).toBe(true);
    expect(groups.find((one) => one.project?.id === "w-api")!.project!.gone).toBe(false);
  });

  it("stands 프로젝트 없음 only when something lies in none", () => {
    expect(drawn(roomGroups([part({ id: "w", label: "w", gone: false }, false, 1, [1])], { sessions: [], missions: [], files: [] }, () => null)).map((one) => one[0])).toEqual(["w"]);
    expect(drawn(roomGroups([], { sessions: [card(null)], missions: [], files: [] }, () => null)).map((one) => one[0])).toEqual(["없음"]);
  });
});

// Operator 2026-12-04: a tile's working dot is a thread that thinks or has a session at work, never a wait for a
// seat, which the bot's `counts.active` counts too.
describe("a bot's tile", () => {
  const bots = ["hide", "b1", "b2"].map((id) => ({ id }) as unknown as DeskBot);
  const thread = (number: number, bot: string | undefined, state: DeskThreadRow["state"]) => ({ number, bot, state }) as unknown as DeskThreadRow;
  const entry = (bot: string) => ({ bot, unread: false, turn: false, counts: { asking: 0, active: 1 }, more: false });

  it("works only while a thread of it thinks or has a session at work, one older than the listed rows too", () => {
    const section = { bots: bots.map((bot) => entry(bot.id)), rows: [thread(3, undefined, "thinking"), thread(4, "b1", "waiting"), thread(5, "b2", "done")], live_rows: [thread(1, "b2", "working")] };
    expect(botTiles(bots, section).map((tile) => [tile.bot.id, tile.working])).toEqual([["hide", true], ["b1", false], ["b2", true]]);
    expect(botTiles(bots, null).map((tile) => [tile.unread, tile.turn, tile.working])).toEqual([[false, false, false], [false, false, false], [false, false, false]]);
  });
});
