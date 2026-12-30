import { expect, it } from "vitest";
import { ACK_AT, Acks, CHUNK_DATA, envelopes } from "./acks";

/** hided's window: the envelopes it has out unconfirmed at most (`hided/src/mobile/pace.rs`, `WINDOW`), and its largest message's. */
const WINDOW = 7;
const LARGEST = 5;

it("counts a message's envelopes by its bytes, not its characters", () => {
  expect(["", "{}", "a".repeat(CHUNK_DATA), "a".repeat(CHUNK_DATA + 1), "가".repeat(CHUNK_DATA / 3 + 1)].map(envelopes)).toEqual([1, 1, 1, 2, 2]);
});

// with-hide/hide#4670: messages far apart in a stall were still confirmed one by one, and all those `ack`s came to the relay at once.
it("has two acks on their way at most through a stall of any length, and never leaves the computer without room for its largest message", () => {
  const sizes = [1, 1, 2, 1, 5, 1, 1, 1, 3, 1, 1, 4, 1, 1, 1, 1, 5, 2, 1, 1];
  const acks = new Acks();
  acks.hello({ acks: true });
  let received = 0;
  let known = 0;
  const unread: number[] = [];
  const said = [0];
  let most = 0;
  for (const size of [...sizes, ...sizes]) {
    // The computer has read none of the acks until it has no room for its next message, and then reads the oldest.
    while (received - known + size > WINDOW) {
      const next = unread.shift();
      if (next === undefined) throw new Error(`stuck with ${received - known} envelopes unconfirmed`);
      known = said[next]!;
    }
    received += size;
    said.push(received);
    acks.take("a".repeat((size - 1) * CHUNK_DATA + 1), () => undefined, (text) => { unread.push((JSON.parse(text) as { received: number }).received); });
    most = Math.max(most, unread.length);
  }
  expect(most).toBe(2);
  expect(ACK_AT - 1 + LARGEST).toBeLessThanOrEqual(WINDOW);
});

it("confirms nothing to a computer that does not ask, and a refusal at once to any", () => {
  const sent: string[] = [];
  const acks = new Acks();
  for (let at = 0; at < 9; at += 1) acks.take("{}", () => undefined, (text) => sent.push(text));
  expect(sent).toEqual([]);
  acks.take("{}", () => acks.refused(), (text) => sent.push(text));
  expect(sent).toEqual([JSON.stringify({ type: "ack", received: 10 })]);
});
