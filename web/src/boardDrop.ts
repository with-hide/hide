// What dropping a to-do's card on a column does (docs/ui-behavior/task-board.md,
// Dragging): hands it over, ends it, or brings it back. Nothing else takes a
// drop, and each has a button at the right that does the same.

import type { TodoColumn } from "./snapshot";

export type Drop = "hand" | "end" | "reopen";

export function dropOf(from: TodoColumn, to: "todo" | "working" | "ended"): Drop | null {
  const ended = from === "ended_today" || from === "past";
  if (to === "todo") return ended ? "reopen" : null;
  if (to === "working") return from === "todo" ? "hand" : null;
  return ended ? null : "end";
}
