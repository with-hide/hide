import { expect, it } from "vitest";
import type { LookRow, PhoneItem } from "./protocol";
import { looksByReply } from "./talkLooks";

const row = (id: string, opened?: number): LookRow => ({ id, kind: "doc", name: id, unseen: false, at: 99, ...(opened === undefined ? {} : { opened }) });
const user = (id: number, at_ms: number): PhoneItem => ({ kind: "user", id, text: "", at_ms, mentions: [], files: [] });
const reply = (id: number, at_ms: number): PhoneItem => ({ kind: "reply", id, agent: "claude", text: "", at_ms, state: "done", sessions: [], missions: [] });
const ids = (under: Map<number, LookRow[]>) => Object.fromEntries([...under].map(([item, rows]) => [item, rows.map((one) => one.id)]));

it("stands each View under the reply whose turn opened it, oldest first, and none under a reply before it", () => {
  const items = [user(1, 100), reply(2, 200), user(3, 300), reply(4, 400)];
  expect(ids(looksByReply(items, [row("late", 390), row("first", 150), row("early", 310)], false))).toEqual({ 2: ["first"], 4: ["early", "late"] });
});

it("leaves out one no reply has followed yet, one of an older page, and one whose time an older computer does not say", () => {
  const items = [user(1, 100), reply(2, 200)];
  const rows = [row("running", 250), row("older", 50), row("unsaid")];
  expect(ids(looksByReply(items, rows, true))).toEqual({});
  // With no older page the first reply is the thread's first, so what came before its message is its turn's.
  expect(ids(looksByReply(items, rows, false))).toEqual({ 2: ["older"] });
});
