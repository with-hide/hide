// Whether the arrow keys over the phone's terminal are unfolded (with-hide/hide issue 3978): one choice for every terminal this phone
// opens, of every computer, kept in this browser and started unfolded. Nothing of it is sent to a computer.

import { create } from "zustand";

/** Holds `closed` once the row was folded; absent while it is unfolded. */
export const ARROW_ROW_KEY = "hide.phone.arrow-row";

function keptOpen(): boolean {
  try { return localStorage.getItem(ARROW_ROW_KEY) !== "closed"; } catch { return true; }
}

export const useArrowRow = create<{ open: boolean }>(() => ({ open: keptOpen() }));

export function toggleArrowRow(): void {
  const open = !useArrowRow.getState().open;
  useArrowRow.setState({ open });
  try { if (open) localStorage.removeItem(ARROW_ROW_KEY); else localStorage.setItem(ARROW_ROW_KEY, "closed"); } catch { /* the choice is kept for this page only */ }
}
