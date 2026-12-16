// Ask with a hotkey's switch as the desktop app holds it, for Settings › Labs:
// one subscription to the bridge for the page's life, as the app's updates
// have (`updates.ts`). A browser tab, the phone, another machine's screen and
// an app without the feature have no status, so they read null and have no
// Labs page.

import { useSyncExternalStore } from "react";
import { hostBridge, type AskHotkeyStatus } from "./host";
import type { Chord } from "./shortcuts";

let current: AskHotkeyStatus | null = null;
let subscribed = false;
const listeners = new Set<() => void>();

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  const bridge = hostBridge()?.askHotkey;
  if (!subscribed && bridge) {
    subscribed = true;
    bridge.onStatus((status) => {
      current = status;
      for (const notify of listeners) notify();
    });
  }
  return () => {
    listeners.delete(listener);
  };
}

/** The switch, or null where this page's app has no Ask with a hotkey. */
export function useAskHotkey(): AskHotkeyStatus | null {
  return useSyncExternalStore(subscribe, () => current, () => null);
}

export function setAskHotkey(on: boolean): void {
  hostBridge()?.askHotkey?.set(on);
}

/** The operator's chord, already checked on this page, or null for the default; the app answers with the status. */
export function chooseAskHotkey(chord: Chord | null): void {
  hostBridge()?.askHotkey?.choose(chord);
}

/** While Settings records a chord: the app lets its own chord go, and takes it back when the recording ends. */
export function pauseAskHotkey(paused: boolean): void {
  hostBridge()?.askHotkey?.pause(paused);
}
