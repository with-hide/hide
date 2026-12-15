import { expect, it } from "vitest";
import { deskViewOf } from "./deskDesk";
import { deskThread } from "./deskFront";
import type { DeskThreadsSection, SnapshotRest } from "./snapshot";

const rest = (thread: number | null) => ({ desk_view: { device_id: "local", path: "/state/desk", thread, layout: { display_count: 1 }, opened: 1, in_front_since: 1 } }) as unknown as SnapshotRest;
const threads = (bots: { bot: string; conversation: number | null }[]) => ({ bots: bots.map(({ bot, conversation }) => ({ bot, conversation: conversation === null ? null : { number: conversation } })) }) as unknown as DeskThreadsSection;

// Contract Q-11, review round 2 S3: the room's own desk is its bot's conversation's, by that bot's number only.
it("reads the room's desk as its own bot's conversation's, and no other bot's", () => {
  const mine = 2 ** 52;
  const other = 2 ** 52 + 1;
  const section = threads([{ bot: "hide", conversation: mine }, { bot: "b1", conversation: other }]);
  expect(deskViewOf(rest(mine), deskThread({ thread: null, bot: "hide" }, section))?.thread).toBe(mine);
  expect(deskViewOf(rest(other), deskThread({ thread: null, bot: "hide" }, section)), "another window's bot").toBeNull();
  expect(deskViewOf(rest(7), deskThread({ thread: 7, bot: "hide" }, section))?.thread).toBe(7);
  expect(deskViewOf(rest(mine), deskThread({ thread: 7, bot: "hide" }, section))).toBeNull();
  expect(deskViewOf(rest(null), deskThread({ thread: null, bot: "hide" }, threads([{ bot: "hide", conversation: null }]))), "no conversation yet").not.toBeNull();
  expect(deskViewOf(rest(null), deskThread({ thread: null, bot: "hide" }, null)), "a core before conversations").not.toBeNull();
});

it("uses the bot's desk before its first message without inventing a conversation", () => {
  const bots = [{ bot: "hide", desk: 2 ** 52 }, { bot: "b1", desk: 2 ** 52 + 1 }] as const;
  const section = { bots } as unknown as DeskThreadsSection;
  const room = { thread: null, bot: "b1" };
  expect(deskThread(room, section)).toBe(bots[1].desk);
  expect(deskViewOf(rest(bots[0].desk), deskThread(room, section))).toBeNull();
  expect(deskThread({ ...room, thread: 7 }, section)).toBe(7);
});
