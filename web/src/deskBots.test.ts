import { describe, expect, it } from "vitest";

import { botDraft, botEditOf, botTiles, handingCard, roomProjects, roomRows, rowProjectNames } from "./deskBots";
import type { Notice, Notices } from "./notices";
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
    expect(open).toMatchObject({ bot: "b1", thread: 4, left: null });
    expect(openBot({ ...open, keyboard: null }, "b1"), "the same room, its box taking the cursor").toEqual(open);
    expect(openBot(open, "hide")).toMatchObject({ bot: "hide", thread: null, left: null });
    // A side an older Hide kept with a session comes back on its thread, else on 개요: a session never stands at the
    // right (operator decision 2026-12-09, thread #66).
    expect(openBot(open, "hide", { thread: 2, session: "w1:p9" })).toMatchObject({ bot: "hide", thread: 2, left: null });
    expect(openBot(open, "hide", { session: "w1:p9" })).toMatchObject({ bot: "hide", thread: null, left: null });
    expect(openSession(open, "w1:p3")).toMatchObject({ bot: "b1", thread: 4, left: { session: { pane: "w1:p3" } } });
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
  it("is named by the session's card, and by nothing else", () => {
    expect(handingCard("p1", jobs([card("p1", "b1")]))?.bot).toBe("b1");
    // A session no card names was handed by no bot this window can name.
    expect(handingCard("p3", jobs([card("p1", "b1")]))).toBeNull();
    expect(handingCard(null, jobs([card("p1", "b1")]))).toBeNull();
  });

  it("past every cap and outside its thread, is the open session's card when the core names the thread that started it, never an ordinary session's", () => {
    // The core reads the thread from its line for the open conversation's session, past the cards and the thread rows.
    expect(handingCard("p4", jobs([card("p1", "b1")], [card("p4", "b4", 9)]))?.bot).toBe("b4");
    // A thread of Hide's own bot names no bot id: the default bot's.
    expect(handingCard("p4", jobs([], [card("p4", null, 9)]))).toEqual(expect.objectContaining({ bot: null, thread: 9 }));
    // An ordinary session's card names no thread: no bot, never Hide's by default.
    expect(handingCard("p5", jobs([], [card("p5", null)]))).toBeNull();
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

// PR 3553 review round 3, 3; mission-134 decision 2: 개요's projects are the core's parts of the bot as they come
// (`desk_threads.bots[].parts`), one row each, then a project only a mission or a file lies in, then 프로젝트 없음.
describe("개요's projects", () => {
  const part = (project: DeskThreadProject | null, start: boolean, threads: number): DeskBotPart => ({ project, start, threads, recent: [] });
  const drawn = (rows: ReturnType<typeof roomProjects>) => rows.map((one) => [one.project?.label ?? "없음", one.start, one.count]);

  it("keeps the core's parts, order and counts, then a project only a mission or a file lies in by name, then 프로젝트 없음", () => {
    const parts = [part({ id: "w-start", label: "start", gone: false }, true, 12), part({ id: "w-old", label: "old", gone: true }, false, 3), part(null, false, 2)];
    const rows = roomProjects(parts, [{ id: "w-start", label: "start" }, { id: "w-zed", label: "zed" }, null, { id: "w-api", label: "api" }]);
    expect(drawn(rows)).toEqual([["start", true, 12], ["old", false, 3], ["api", false, 0], ["zed", false, 0], ["없음", false, 2]]);
    expect(rows.find((one) => one.project?.id === "w-old")!.project!.gone).toBe(true);
    expect(rows.find((one) => one.project?.id === "w-api")!.project!.gone).toBe(false);
  });

  it("stands 프로젝트 없음 only when something lies in none", () => {
    expect(drawn(roomProjects([part({ id: "w", label: "w", gone: false }, false, 1)], [])).map((one) => one[0])).toEqual(["w"]);
    expect(drawn(roomProjects([], [null])).map((one) => one[0])).toEqual(["없음"]);
  });
});

// Operator 2026-12-04: a tile's working dot is a thread that thinks or has a session at work, never a wait for a
// seat, which the bot's `counts.active` counts too; the core's notice list says which (mission-135), and the tile
// draws only that.
describe("a bot's tile", () => {
  const bots = ["hide", "b1", "b2"].map((id) => ({ id }) as unknown as DeskBot);
  const entry = (bot: string, turn = false) => ({ bot, unread: false, turn, counts: { asking: 0, reads: 0, active: 1 }, more: false });
  const working = (bot: string, thread: number): Notice => ({ kind: "bot_thread_working", place: { kind: "bot", device: "local", bot, thread }, group: "working", alerts: { dot: true, count: false, push: false } });

  it("works only while the notice list says a thread of it works, and its turn is the section's", () => {
    const section = { bots: [entry("hide"), entry("b1", true), entry("b2")] };
    const notices: Notices = { items: [working("hide", 3), working("b2", 1)], tiles: [] };
    expect(botTiles(bots, section, notices).map((tile) => [tile.bot.id, tile.turn, tile.working])).toEqual([["hide", false, true], ["b1", true, false], ["b2", false, true]]);
    expect(botTiles(bots, null, { items: [], tiles: [] }).map((tile) => [tile.unread, tile.turn, tile.working])).toEqual([[false, false, false], [false, false, false], [false, false, false]]);
  });
});
