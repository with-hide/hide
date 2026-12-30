import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ACK_WITHIN_MS, Acks } from "./acks";

beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); });

it("confirms what it read within its wait, and nothing once its socket is gone", () => {
  const sent: string[] = [];
  const acks = new Acks();
  acks.hello({ acks: true });
  acks.take(() => undefined, (text) => sent.push(text));
  vi.advanceTimersByTime(ACK_WITHIN_MS);
  expect(sent).toEqual([JSON.stringify({ type: "ack", received: 1 })]);
  acks.take(() => undefined, (text) => sent.push(text));
  acks.closed();
  expect(vi.getTimerCount()).toBe(0);
  vi.advanceTimersByTime(ACK_WITHIN_MS);
  expect(sent).toHaveLength(1);
});
