// Whether the arrow keys over the phone's terminal are unfolded (with-hide/hide issue 3978): one choice for every terminal this phone
// opens, of every computer.

import { keptFold } from "./keptFold";

/** Holds `closed` once the row was folded; absent while it is unfolded. */
export const ARROW_ROW_KEY = "hide.phone.arrow-row";

export const { useFold: useArrowRow, toggle: toggleArrowRow } = keptFold(ARROW_ROW_KEY);
