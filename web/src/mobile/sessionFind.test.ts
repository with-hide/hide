import { expect, it } from "vitest";
import { reread, searched, searching, stepped, type SessionFind } from "./sessionFind";
import type { Conversation, PhoneThreadUpdate } from "./protocol";

const said = (id: number, text: string, who: "agent" | "user" = "agent", origin?: "letter"): PhoneThreadUpdate => ({ id, update: { sessionUpdate: `${who}_message_chunk`, content: { type: "text", text }, ...(origin ? { _meta: { hide: { origin } } } : {}) } }) as PhoneThreadUpdate;
const conversation = (updates: PhoneThreadUpdate[], apart = false): Conversation => ({ messages: [], updates, parts: {}, sessions: {}, before: null, ...(apart ? { apart: true } : {}) });
const place = ({ section, at }: SessionFind) => [section.index, at];

it("counts the hits it holds from the record's newest, asks for one it does not hold, and goes round from either end", () => {
  const live = conversation([said(10, "an Expiry"), said(11, "expiry", "user", "letter"), said(12, "nothing"), said(13, "the expiry", "user")]);
  let find = searched(searching("expiry", 0), live, { total: 4, truncated: false });
  expect(place(find)).toEqual([0, null]);
  const step = (by: -1 | 1, over = live) => { const next = stepped(find, over, by); find = next.find; return next.ask; };
  expect([step(1), ...place(find)]).toEqual([null, 1, 13]);
  expect([step(1), ...place(find)]).toEqual([null, 2, 10]);
  // The third is further back than the phone holds, and stays unshown until the computer brings it.
  expect([step(1), ...place(find)]).toEqual([3, 2, 10]);
  const window = conversation([said(50, "expiry in the 4th"), said(51, "expiry in the 3rd"), said(52, "after it")], true);
  find = reread(find, window, { index: 3, id: 51 });
  expect(place(find)).toEqual([3, 51]);
  expect([step(1, window), ...place(find)]).toEqual([null, 4, 50]);
  // Round to the newest, which the window does not hold.
  expect(step(1, window)).toBe(1);
  expect([step(-1, window), ...place(find)]).toEqual([null, 3, 51]);
  // The newest page again lights nothing, and the steps go on from where they were.
  find = reread(find, live, undefined);
  expect(place(find)).toEqual([3, null]);
  expect([step(-1), ...place(find)]).toEqual([null, 2, 10]);
});

it("counts no hit the agent said after the search, and none in a window searched from", () => {
  const live = conversation([said(10, "expiry")]);
  const find = searched(searching("expiry", 0), live, { total: 1, truncated: false });
  const grown = conversation([...live.updates, said(11, "expiry again")]);
  expect(place(stepped(find, grown, 1).find)).toEqual([1, 10]);
  const apart = conversation([said(10, "expiry")], true);
  expect(stepped(searched(searching("expiry", 0), apart, { total: 2, truncated: false }), apart, 1).ask).toBe(1);
});
