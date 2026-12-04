import { describe, expect, it } from "vitest";

import { botDraft, botEditOf, filterChoices, handingCard, roomRows } from "./deskBots";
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

  it("offers each project its threads went to with how many, most first, then how many went nowhere", () => {
    expect(filterChoices(ROWS, "b1")).toEqual({ projects: [{ id: "ws-app", label: "app", count: 2 }, { id: "ws-api", label: "api", count: 1 }], none: 1, all: 3 });
  });

  // Review round 1: a filter to a project none of the listed rows went to read `모든 프로젝트`.
  it("keeps the project the room is filtered to as a choice by its name while no listed row went there", () => {
    expect(filterChoices(ROWS, "b1", { id: "ws-web", label: "web" }).projects.at(-1)).toEqual({ id: "ws-web", label: "web", count: 0 });
    expect(filterChoices(ROWS, "b1", { id: "ws-app", label: "app" }).projects).toHaveLength(2);
  });

  it("comes forward on its tile with 개요 at the right, and a thread or a session of another bot brings that bot's room", () => {
    const open = openThread(DESK_ROOM_CLOSED, 4, "b1");
    expect(open).toMatchObject({ bot: "b1", thread: 4, session: null });
    expect(openBot(open, "b1")).toBe(open);
    expect(openBot(open, "hide")).toMatchObject({ bot: "hide", thread: null, session: null });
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
  const card = (pane: string, bot: string | null) => ({ id: `job-${pane}`, pane_id: pane, bot }) as unknown as DeskJob;
  it("is named by the session's card, the snapshot's before its thread page's, else by its thread's row, and by nothing else", () => {
    const thread = { cards: [card("p1", "b2"), card("p2", "b3")], row: row(9, "b4") };
    expect(handingCard("p1", [card("p1", "b1")], thread)?.bot).toBe("b1");
    // Past the snapshot's newest cards, the thread page still carries it; an ended session's tab reads its thread's row.
    expect(handingCard("p2", [], thread)?.bot).toBe("b3");
    expect(handingCard("p3", [], thread)?.bot).toBe("b4");
    // Outside any thread, a session no card names was handed by no bot this window can name.
    expect(handingCard("p3", [card("p1", "b1")], null)).toBeNull();
    expect(handingCard(null, [card("p1", "b1")], thread)).toBeNull();
  });

  it("past the cards and outside its thread, is the thread its row says started it, and never for a session delegated below one or an ordinary one", () => {
    const threads = { rows: [row(9, "b4")], live_rows: [] };
    // A session the thread started itself is a lineage root carrying its thread (`bot_thread`).
    expect(handingCard("p4", [card("p1", "b1")], null, { bot_thread: 9, lineage_parent_pane_id: null }, threads)?.bot).toBe("b4");
    // One delegated below it was handed its task by the session above it.
    expect(handingCard("p5", [], null, { bot_thread: 9, lineage_parent_pane_id: "p4" }, threads)).toBeNull();
    // An ordinary session, and a thread this window does not list, name no bot: never Hide's by default.
    expect(handingCard("p6", [], null, { bot_thread: null, lineage_parent_pane_id: null }, threads)).toBeNull();
    expect(handingCard("p4", [], null, { bot_thread: 12, lineage_parent_pane_id: null }, threads)).toBeNull();
  });
});
