import { useMemo } from "react";
import { laneCards, sessionFacts, type DeskJob, type DeskRecord, type DeskSessionRef, type SessionFacts } from "./desk";
import { itemNames } from "./missions";
import type { SessionChipSource } from "./components/desk/session-chip";
import { allAgents } from "./paneAgents";
import { useShellStore } from "./store";

/**
 * The chip source of a screen that draws session names: Desk, a session
 * beside it and a tab's conversation read the same rows and the same cards,
 * Desk's own (`desk_jobs`, while Desk is on) and the open conversation's
 * (`session_cards`, Desk on or off), so a name's card on a rest is the same
 * on every screen. A listed session's card also names the model and effort
 * Hide knows it was started or switched with, as a mission's cards read them.
 * `records` adds the gone sessions a screen knows past the snapshot's caps, a
 * Hide Bot thread's page's (D-28), so their chips still read and open them.
 */
export function useSessionChipSource(onOpen: (session: DeskSessionRef) => void, open: string | null = null, records: readonly DeskRecord[] = NO_RECORDS): SessionChipSource {
  const rows = useShellStore((s) => allAgents(s.agents, s.rest?.status?.remote));
  const desk = useShellStore((s) => s.deskJobs);
  const named = useShellStore((s) => s.sessionCards);
  const launches = useShellStore((s) => s.rest?.overview_graph?.sessions);
  const devices = useShellStore((s) => s.rest?.navigator?.devices);
  const ai = useShellStore((s) => s.rest?.status?.background_ai);
  return useMemo(() => {
    const byPane = new Map(rows.map((row) => [row.pane_id, row]));
    const cards: DeskJob[] = [...laneCards(desk), ...(named?.cards ?? [])];
    const withRun = (found: SessionFacts | null): SessionFacts | null => {
      const launch = found?.listed ? launches?.find((one) => one.pane_id === found.pane_id) : undefined;
      if (!found || !launch) return found;
      const model = launch.launch_model ? itemNames(devices, ai, launch.device_id, found.agent_kind, null, { gone: "", builtIn: "" }).model(launch.launch_model) : null;
      return { ...found, run: { model, effort: launch.launch_effort } };
    };
    const gone = records.length === 0 ? desk : { moved: desk?.moved ?? [], records: [...(desk?.records ?? []), ...records] };
    return { facts: (session) => withRun(sessionFacts(byPane, cards, session, gone)), onOpen, open };
  }, [rows, desk, named, launches, devices, ai, onOpen, open, records]);
}

const NO_RECORDS: readonly DeskRecord[] = [];
