// Which of the phone's screens are drawn: the one on view, the ones going back from it passes, kept as they stood, and the one that is
// leaving. The phone's store alone says where the person is (`placesBack`); this follows it and holds no route of its own.

import type { StoreApi } from "zustand";
import { appHost } from "./appHost";
import { backState, outOfReach, placesBack, usePhone, type PhoneState, type StackPlace } from "./store";

/** A drawn screen. `from` is what it held as it was covered, or left; null while it draws from the live store. */
export type StackedPage = { id: number; key: string; from: StoreApi<PhoneState> | null };

/** `push`: the top came in over the one under it; `pop`: `leaving` goes from over the top; `tabs`: another of the bar's lists. */
export type StackMotion = { id: number; kind: "push" | "pop" | "tabs" };

/** `under` holds the nearest first. `motion` stands until what it moves has come to rest (`settle`). */
export type Stack = { top: StackedPage; under: readonly StackedPage[]; leaving: StackedPage | null; motion: StackMotion | null };

/**
 * How many screens are kept under the one on view: a list, a mission and an agent opened from it are the usual walk, and each back's
 * swipe shows the next one as it was left. A kept screen runs and draws nothing; what it costs is the memory of its page.
 */
export const KEPT_UNDER = 3;

/** The notification's own screen is on its way and nothing of this computer was drawn yet: neither its list nor its guidance shows first. */
export const WAITING = "waiting";

export function placeKey(place: StackPlace): string {
  switch (place.kind) {
    case "settings": return "settings";
    case "list": return `list:${place.tab}`;
    case "agent": return `agent:${place.key.device_id}|${place.key.pane_id}`;
    case "mission": case "automation": case "bot": return `${place.kind}:${place.id}`;
    case "pr": return `pr:${place.key}`;
    case "thread": return `thread:${place.bot}:${place.thread}`;
    case "start": return `start:${place.bot}:${place.item}`;
    case "threads": return `threads:${place.bot}`;
  }
}

/** The screens from the one on view back, by key; one alone where the app is not on a computer's screens. */
function keysOf(state: PhoneState, drawn: boolean): string[] {
  if (state.screen !== "app") return [`screen:${state.screen}`];
  // An offline or refused connection still shows its own recovery controls rather than a steady surface forever. Once a computer's
  // screen was drawn, another one switched to on an agent keeps its head and tabs while the agent waits for the new list.
  if (!drawn && appHost() && state.pendingOpen !== null && !state.detail && !outOfReach(state) && !state.relayError) return [WAITING];
  return placesBack(state).map(placeKey);
}

/** What moves a screen: a frame that changes none of these is no matter of the stack's. */
const ROUTE = ["screen", "room", "settingsOpen", "tab", "missionOpen", "prOpen", "automationOpen", "botOpen", "threadOpen", "startOpen", "threadsOpen", "backTrail", "pendingOpen", "connected", "away", "relayError", "unpressed"] as const satisfies readonly (keyof PhoneState)[];
const sameRoute = (one: PhoneState, other: PhoneState): boolean =>
  one.detail?.key.pane_id === other.detail?.key.pane_id && one.detail?.key.device_id === other.detail?.key.device_id && ROUTE.every((field) => one[field] === other[field]);

const stands = (state: PhoneState): StoreApi<PhoneState> => ({ getState: () => state, getInitialState: () => state, setState: () => undefined, subscribe: () => () => undefined });

/** Follows `store` as `Stack`s. `commit` says a stack was drawn, `settle` that its motion ended. */
export function followStack(store: StoreApi<PhoneState> = usePhone) {
  let ids = 0;
  let seen = store.getState();
  /** A computer's own screen was drawn, so a late notification finds the page in use. */
  let drawn = false;
  /** How many screens had opened without a press (`unpressed`) as the last stack was drawn: one opened since stands at once. */
  let counted = seen.unpressed;
  const fresh = (key: string, from: StackedPage["from"] = null): StackedPage => ({ id: ++ids, key, from });

  /** The kept screens going back still passes, in its order, and always the one it goes to first. */
  const keep = (pages: readonly StackedPage[], keys: readonly string[], state: PhoneState): readonly StackedPage[] => {
    const kept: StackedPage[] = [];
    let at = 1;
    for (const page of pages) {
      const found = keys.indexOf(page.key, at);
      if (found < 0) continue;
      kept.push(page);
      at = found + 1;
    }
    if (keys.length > 1 && kept[0]?.key !== keys[1]) kept.unshift(fresh(keys[1]!, stands(backState(state))));
    return kept.length === pages.length && kept.length <= KEPT_UNDER && kept.every((page, index) => page === pages[index]) ? pages : kept.slice(0, KEPT_UNDER);
  };

  const step = (stack: Stack, before: PhoneState, after: PhoneState): Stack => {
    if (sameRoute(before, after)) return stack;
    const keys = keysOf(after, drawn);
    const key = keys[0]!;
    const { top } = stack;
    if (before.room !== after.room) {
      // Another computer: nothing drawn of the last one stays under its screens.
      return { top: key === top.key ? top : fresh(key), under: keep([], keys, after), leaving: null, motion: null };
    }
    if (key === top.key) {
      const under = keep(stack.under, keys, after);
      return under === stack.under && after.unpressed === counted ? stack : { ...stack, under };
    }
    const motion = (kind: StackMotion["kind"]): StackMotion | null => (after.unpressed === counted ? { id: ++ids, kind } : null);
    const covered: StackedPage = { ...top, from: stands(before) };
    if (keys.includes(top.key, 1)) return { top: fresh(key), under: keep([covered, ...stack.under], keys, after), leaving: null, motion: motion("push") };
    const at = stack.under.findIndex((page) => page.key === key);
    if (at >= 0 || keysOf(before, drawn).includes(key, 1)) {
      const back = motion("pop");
      return { top: at < 0 ? fresh(key) : { ...stack.under[at]!, from: null }, under: keep(at < 0 ? stack.under : stack.under.slice(at + 1), keys, after), leaving: back && covered, motion: back };
    }
    const tabs = before.tab !== after.tab && top.key.startsWith("list:");
    return { top: fresh(key), under: keep(stack.under, keys, after), leaving: null, motion: tabs ? motion("tabs") : null };
  };

  const first = keysOf(seen, drawn);
  let stack: Stack = { top: fresh(first[0]!), under: [], leaving: null, motion: null };
  stack = { ...stack, under: keep([], first, seen) };
  const read = (): Stack => {
    const now = store.getState();
    if (now !== seen) {
      const before = seen;
      seen = now;
      stack = step(stack, before, now);
    }
    return stack;
  };
  const listeners = new Set<() => void>();
  return {
    read,
    subscribe(listener: () => void): () => void {
      // Every change is followed as it comes: a press may change the store twice before anything is drawn, and what the covered
      // screen held is read before the first of them.
      const stop = store.subscribe(() => { read(); listener(); });
      listeners.add(listener);
      return () => { stop(); listeners.delete(listener); };
    },
    commit(): void {
      if (stack.top.key !== WAITING && !stack.top.key.startsWith("screen:")) drawn = true;
      counted = seen.unpressed;
    },
    settle(motion: number): void {
      if (stack.motion?.id !== motion) return;
      stack = { ...stack, leaving: null, motion: null };
      for (const listener of listeners) listener();
    },
  };
}
