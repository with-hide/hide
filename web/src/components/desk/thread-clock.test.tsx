// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { clientI18n } from "../../i18n/translator";
import { AgoWords } from "./thread-clock";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
// A fixed moment, so the hover title's words come out the same on every machine's clock and zone.
const NOW = Date.UTC(2026, 11, 6, 9, 0, 0);

let root: Root;
let savedLanguage: string;
beforeEach(async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.useFakeTimers();
  vi.setSystemTime(NOW);
  savedLanguage = clientI18n.language;
  const container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => { root.unmount(); });
  await clientI18n.changeLanguage(savedLanguage);
  vi.useRealTimers();
  vi.unstubAllGlobals();
  document.body.replaceChildren();
});

async function show(at: number, language: string) {
  await act(async () => { await clientI18n.changeLanguage(language); });
  await act(async () => root.render(<AgoWords at={at} />));
  return document.querySelector("time")!;
}

it("says how long ago a reply came in the words a phone's last seen uses, in each band", async () => {
  const words = async (ago: number, language: string) => (await show(NOW - ago, language)).textContent;
  expect(await words(20_000, "ko")).toBe("방금");
  expect(await words(12 * MINUTE, "ko")).toBe("12분 전");
  expect(await words(3 * HOUR, "ko")).toBe("3시간 전");
  expect(await words(3 * DAY, "ko")).toBe("3일 전");
  expect(await words(20_000, "en")).toBe("Just now");
  expect(await words(12 * MINUTE, "en")).toBe("12 min. ago");
  // A reply stamped a moment ahead of this window's clock reads as just now, not as a time to come.
  expect(await words(-30_000, "ko")).toBe("방금");
});

it("moves on by itself as time passes", async () => {
  const time = await show(NOW - 30_000, "ko");
  expect(time.textContent).toBe("방금");
  await act(async () => { await vi.advanceTimersByTimeAsync(MINUTE); });
  expect(time.textContent).toBe("1분 전");
  await act(async () => { await vi.advanceTimersByTimeAsync(HOUR); });
  expect(time.textContent).toBe("1시간 전");
});

it("keeps the exact moment in its datetime and its hover title", async () => {
  const at = NOW - 3 * DAY;
  const time = await show(at, "en");
  expect(time.getAttribute("datetime")).toBe(new Date(at).toISOString());
  expect(time.title).toBe(new Intl.DateTimeFormat("en", { dateStyle: "medium", timeStyle: "short" }).format(at));
  expect(time.title).toContain("2026");
});
