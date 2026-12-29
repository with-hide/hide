import type { TFunction } from "i18next";
import type { BackgroundAi } from "./snapshot";
import type { Notice } from "./ui";

/** The corner notice that says Memory is on for every project, once on this computer. */
export const MEMORY_NOTICE_KEY = "memory_for_all";

/** The agent Hide AI reads conversations with, by its label. */
export function memoryReader(ai: BackgroundAi | null | undefined): string {
  return ai?.providers.find((row) => row.id === ai.provider)?.label ?? "Hide AI";
}

/** What the corner has to do when Hide AI's settings move: the notice while the core still waits for the answer, or taking it away once it came from anywhere. */
export function memoryNoticeChange(current: BackgroundAi | null | undefined, previous: BackgroundAi | null | undefined): "raise" | "gone" | null {
  const due = current?.memory_notice ?? false;
  if (due === (previous?.memory_notice ?? false)) return null;
  return due ? "raise" : "gone";
}

export function memoryNotice(ai: BackgroundAi, t: TFunction<"translation">): Notice {
  return { level: "important", key: MEMORY_NOTICE_KEY, text: t("hideAi.memoryNotice", { agent: memoryReader(ai) }), refreshable: false, memory: true };
}
