import { expect, it } from "vitest";
import { letGivenBackGo, takeGivenBack } from "./givenBack";
import type { AgentGroup, PhoneDevice } from "./protocol";

// Mission-115 stop-restore review R3: a giving the phone took is never taken again while it is still published,
// however many agents gave words back since; only a whole list from the agent's connected device lets it go.
const agent = (index: number, at: number | null, device = "mini") => ({ kind: "agent", device_id: device, pane_id: `w1:p${index}`, turn: at === null ? undefined : { given_back: { words: "다시", at_unix_ms: at } } });
const groupsOf = (rows: unknown[]) => [{ group: "seen", count: rows.length, rows }] as unknown as AgentGroup[];
const mini = (connected: boolean) => [{ device_id: "mini", label: "mini", connected, needs_you: 0, working: 0 }] as PhoneDevice[];

it("takes each still-published giving once after visiting more agents than any count", () => {
  const rows = Array.from({ length: 40 }, (_, index) => agent(index, 10));
  for (let index = 0; index < 40; index += 1) expect(takeGivenBack(`mini|w1:p${index}`, "mini", 10)).toBe(true);
  letGivenBackGo(groupsOf(rows), 0, mini(true));
  expect(takeGivenBack("mini|w1:p0", "mini", 10)).toBe(false);
});

it("keeps a giving through a disconnected device and a list with agents left out, and lets it go on the whole list's word", () => {
  expect(takeGivenBack("mini|w1:p100", "mini", 10)).toBe(true);
  letGivenBackGo(groupsOf([]), 0, mini(false));
  letGivenBackGo(groupsOf([]), 3, mini(true));
  expect(takeGivenBack("mini|w1:p100", "mini", 10)).toBe(false);
  // The agent listed again with a later turn that gave nothing back: the giving is over.
  letGivenBackGo(groupsOf([agent(100, null)]), 0, mini(true));
  expect(takeGivenBack("mini|w1:p100", "mini", 10)).toBe(true);
  // Its device, connected and whole, no longer lists it.
  letGivenBackGo(groupsOf([]), 0, mini(true));
  expect(takeGivenBack("mini|w1:p100", "mini", 10)).toBe(true);
});
