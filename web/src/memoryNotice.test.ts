import { expect, it } from "vitest";
import { memoryNoticeChange } from "./memoryNotice";
import type { BackgroundAi } from "./snapshot";

const ai = (memory_notice: boolean) => ({ memory_notice }) as BackgroundAi;

it("raises the notice when the core starts waiting and takes it away when an answer came from anywhere", () => {
  expect(memoryNoticeChange(ai(true), undefined)).toBe("raise");
  expect(memoryNoticeChange(ai(true), ai(true))).toBeNull();
  expect(memoryNoticeChange(ai(false), ai(true))).toBe("gone");
  expect(memoryNoticeChange(ai(false), undefined)).toBeNull();
  // A daemon that knows no such notice raises none.
  expect(memoryNoticeChange({} as BackgroundAi, undefined)).toBeNull();
});
