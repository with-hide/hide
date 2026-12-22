// A fold this phone keeps as its operator left it: one choice for every computer this phone opens, kept in this browser and started
// unfolded, so another screen, another computer and the app opened again find it as it was. Nothing of it is sent to a computer.

import { create } from "zustand";

/** The fold kept under `key`, which holds `closed` once it was folded and is absent while it is unfolded. */
export function keptFold(key: string) {
  const keptOpen = (): boolean => {
    try { return localStorage.getItem(key) !== "closed"; } catch { return true; }
  };
  const useFold = create<{ open: boolean }>(() => ({ open: keptOpen() }));
  const toggle = (): void => {
    const open = !useFold.getState().open;
    useFold.setState({ open });
    try { if (open) localStorage.removeItem(key); else localStorage.setItem(key, "closed"); } catch { /* the choice is kept for this page only */ }
  };
  return { useFold, toggle };
}

/** 쉬는 중 on the 에이전트 tab, one computer's list and 모든 기기 alike (operator 2026-12-22). */
export const REST_FOLD_KEY = "hide.phone.resting";
export const { useFold: useRestFold, toggle: toggleRestFold } = keptFold(REST_FOLD_KEY);
