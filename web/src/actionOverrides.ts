// The app's actions as one part of the screen runs them: the same actions, but for the few whose opens land somewhere else
// there (Hide Bot's room, a session's tab on a desk, a mission's map on one).

import type { Actions } from "./actions";

/** `actions` with `overrides` in place of their own. Every other action keeps the app's own object as `this`, so a method that calls another reaches the app's, never the override. */
export function withActions(actions: Actions, overrides: Partial<Actions>): Actions {
  const bound = Object.fromEntries(Object.entries(actions).map(([key, value]) => [key, typeof value === "function" ? value.bind(actions) : value])) as Actions;
  return { ...bound, ...overrides };
}
