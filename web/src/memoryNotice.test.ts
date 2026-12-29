import { expect, it } from "vitest";
import { memoryNoticeChange, memoryReader } from "./memoryNotice";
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

it("names every agent the conversations may go to, once each", () => {
  const providers = [{ id: "claude", label: "Claude Code" }, { id: "codex", label: "Codex" }];
  const named = (provider: string | null, fallback: string[]) => memoryReader({ provider, providers, fallback: fallback.map((id) => ({ provider: id })) } as unknown as BackgroundAi);
  expect(named("claude", ["codex"])).toBe("Claude Code, Codex");
  // Another profile of the same agent is the same name.
  expect(named("claude", ["claude"])).toBe("Claude Code");
  expect(named(null, [])).toBe("Hide AI");
});
