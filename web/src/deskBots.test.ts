import { describe, expect, it } from "vitest";

import { botDraft, botEditOf, botTiles, handingCard, roomProjects, roomRows, rowProjectNames } from "./deskBots";
import { openBot, openSession, openThread, DESK_ROOM_CLOSED } from "./deskRoom";
import type { DeskBot, DeskJob, DeskThreadRow } from "./snapshot";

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

  // Review round 1: a filter to a project none of the listed rows went to read `모든 프로젝트`.
  it("keeps the project the room is filtered to in 개요 by its name while no listed row went there", () => {
    const listed = new Map([["ws-app", "app"], ["ws-api", "api"], ["ws-web", "web"]]);
    expect(roomProjects(ROWS, "b1", null, listed, "ws-web").projects.at(-1)).toEqual({ id: "ws-web", label: "web", gone: false, count: 0, working: false });
    expect(roomProjects(ROWS, "b1", null, listed, "ws-app").projects).toHaveLength(2);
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
    expect(botEditOf(null, draft, null)).toEqual({ name: "리뷰", agent: "codex", model: null, effort: null, project: null, words: "", memory: true });
    const picked = { ...draft, look: { animal: "fox", color: "sage" } as const };
    expect(botEditOf(null, picked, null)).toMatchObject({ look: { animal: "fox", color: "sage" } });
    expect(botEditOf(null, { ...draft, photo: { kind: "new", url: "blob:x" } }, "stage-0")).toMatchObject({ photo: "stage-0" });
  });

  it("sends only what an edit changed, so another window's change to a field left alone stays", () => {
    const draft = botDraft(BOT, { agent: null, model: null, effort: null });
    expect(botEditOf(BOT, draft, null)).toEqual({});
    expect(botEditOf(BOT, { ...draft, words: "두 줄로", project: null }, null)).toEqual({ words: "두 줄로", project: null });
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

// Drawing ⑫ (operator decision 2026-12-04): a thread's projects are the core's record (`DeskThreadRow.projects`); its
// row names those other than its bot's working project, `+` when it also worked there, and 개요 lists the working
// project first even with no thread, the rest by how many, then the threads that worked in none.
describe("a bot's projects, case by case", () => {
  const CREATOR = { id: "ws-creator", label: "creator" };
  const APP = { id: "ws-hide-app", label: "hide-app" };
  const BOTH = new Map([[CREATOR.id, "creator"], [APP.id, "hide-app"]]);
  const names = (projects: { id: string; label: string }[], working: string | null, listed: ReadonlyMap<string, string> = BOTH) => {
    const named = rowProjectNames(row(0, "b1", projects), working, listed);
    return `${named.add ? "+ " : ""}${named.projects.map((one) => (one.gone ? `(${one.label})` : one.label)).join(", ")}`;
  };
  const overview = (rows: DeskThreadRow[], working: { id: string; name: string; gone: boolean } | null, listed: ReadonlyMap<string, string> = BOTH) => {
    const { projects, none } = roomProjects(rows, "b1", working, listed);
    return [...projects.map((one) => `${one.gone ? "(" : ""}${one.label}${one.working ? " 일하는 곳" : ""} ${one.count}${one.gone ? ")" : ""}`), ...(none > 0 ? [`없음 ${none}`] : [])];
  };

  it("1: working in creator, a row names hide-app alone with +, and 개요 lists creator first", () => {
    const rows = [row(1, "b1", [CREATOR]), row(2, "b1", [CREATOR]), row(3, "b1", [CREATOR, APP]), row(4, "b1", [CREATOR])];
    expect(rows.map((one) => names(one.projects!, CREATOR.id))).toEqual(["", "", "+ hide-app", ""]);
    expect(overview(rows, { id: CREATOR.id, name: "creator", gone: false })).toEqual(["creator 일하는 곳 4", "hide-app 1"]);
  });

  it("2: with no working project, a row names every project it worked in, none for one that worked nowhere", () => {
    const rows = [row(1, "b1", [APP]), row(2, "b1", [CREATOR]), row(3, "b1"), row(4, "b1", [APP]), row(5, "b1", [APP]), row(6, "b1")];
    expect(rows.slice(0, 3).map((one) => names(one.projects!, null))).toEqual(["hide-app", "creator", ""]);
    expect(overview(rows, null)).toEqual(["hide-app 3", "creator 1", "없음 2"]);
  });

  it("3: moved from creator to hide-app, old threads keep creator and name it, + only where they also worked in hide-app", () => {
    const rows = [row(5, "b1", [APP]), row(1, "b1", [CREATOR]), row(3, "b1", [CREATOR, APP]), row(2, "b1", [CREATOR])];
    expect(rows.map((one) => names(one.projects!, APP.id))).toEqual(["", "creator", "+ creator", "creator"]);
    expect(overview(rows, { id: APP.id, name: "hide-app", gone: false })).toEqual(["hide-app 일하는 곳 2", "creator 3"]);
    expect(overview([], { id: APP.id, name: "hide-app", gone: false }), "even with no thread").toEqual(["hide-app 일하는 곳 0"]);
  });

  it("4: creator removed from Hide stays recorded, dimmed in 개요 and on a row that names it", () => {
    const gone = new Map([[APP.id, "hide-app"]]);
    const rows = [row(6, "b1"), row(1, "b1", [CREATOR]), row(2, "b1", [CREATOR]), row(3, "b1", [CREATOR]), row(4, "b1", [CREATOR])];
    expect(names([CREATOR], CREATOR.id, gone), "its own working project, gone or not, is never named").toBe("");
    expect(names([CREATOR], APP.id, gone)).toBe("(creator)");
    expect(overview(rows, { id: CREATOR.id, name: "creator", gone: true }, gone)).toEqual(["(creator 일하는 곳 4)", "없음 1"]);
  });
});

// Operator 2026-12-04: a tile's working dot is a thread that thinks or has a session at work, never a wait for a
// seat, which the bot's `counts.active` counts too.
describe("a bot's tile", () => {
  const bots = ["hide", "b1", "b2"].map((id) => ({ id }) as unknown as DeskBot);
  const marked = (number: number, bot: string | undefined, mark: DeskThreadRow["mark"]) => ({ number, bot, mark }) as unknown as DeskThreadRow;
  const entry = (bot: string) => ({ bot, unread: false, turn: false, counts: { asking: 0, active: 1 }, more: false });

  it("works only while a thread of it wears the core's working mark, one older than the listed rows too", () => {
    const section = { bots: bots.map((bot) => entry(bot.id)), rows: [marked(3, undefined, "going"), marked(4, "b1", "waiting"), marked(5, "b2", "quiet")], live_rows: [marked(1, "b2", "going")] };
    expect(botTiles(bots, section).map((tile) => [tile.bot.id, tile.working])).toEqual([["hide", true], ["b1", false], ["b2", true]]);
    expect(botTiles(bots, null).map((tile) => [tile.unread, tile.turn, tile.working])).toEqual([[false, false, false], [false, false, false], [false, false, false]]);
  });
});
