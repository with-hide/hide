import { expect, it } from "vitest";
import { ENDED_ASKS_MAX, EndedAsks } from "./endedAsks";

it("tells ended requests until they are taken, and never one twice after", async () => {
  const told: (readonly string[])[] = [];
  let takes = false;
  const ended = new EndedAsks(async (ids) => (told.push(ids), takes));
  await ended.end([]);
  await ended.end(["a"]);
  takes = true;
  await ended.tell();
  await ended.tell();
  expect(told).toEqual([["a"], ["a"]]);
});

it(`keeps the newest ${ENDED_ASKS_MAX} while none are taken`, async () => {
  let last: readonly string[] = [];
  const ended = new EndedAsks(async (ids) => ((last = ids), false));
  for (let at = 0; at <= ENDED_ASKS_MAX; at += 1) await ended.end([`s-${at}`]);
  expect([last.length, last[0]]).toEqual([ENDED_ASKS_MAX, "s-1"]);
});
