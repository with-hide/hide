// The missions a gathered list's rows wear, from the computer each row came from: another computer's missions and notice list by
// its room, from its own frames (`Presence.frames`, `Presence.notices`), so a row's mission ids, its computer's own, find that
// computer's missions and whether one waits on the operator, never the open computer's.

import { createContext } from "react";
import type { Notices } from "../notices";
import type { PhoneMission } from "./protocol";

export const OtherRowMissions = createContext<Readonly<Record<string, { missions: readonly PhoneMission[]; notices: Pick<Notices, "items"> | null }>>>({});
