import type { TFunction } from "i18next";
import type { BackgroundAi } from "./snapshot";
import type { Notice } from "./ui";

/** The corner notice that says Memory is on for every project, once on this computer. */
export const MEMORY_NOTICE_KEY = "memory_for_all";

/** Every agent Hide AI may read conversations with, by its label: the one it runs on, then those that answer in its place. */
export function memoryReader(ai: BackgroundAi | null | undefined): string {
  const ids = ai?.provider ? [ai.provider, ...(ai.fallback ?? []).map((entry) => entry.provider)] : [];
  const labels = ids.flatMap((id) => ai?.providers.find((row) => row.id === id)?.label ?? []);
  return labels.length > 0 ? [...new Set(labels)].join(", ") : "Hide AI";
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
