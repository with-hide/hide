import { useMemo } from "react";
import { laneCards, sessionFacts, type DeskJob, type DeskSessionRef } from "./desk";
import type { SessionChipSource } from "./components/desk/session-chip";
import { allAgents } from "./paneAgents";
import { useShellStore } from "./store";

/**
 * The chip source of a screen that draws session names: Desk, a session
 * beside it and a tab's conversation read the same rows and the same cards,
 * Desk's own (`desk_jobs`, while Desk is on) and the open conversation's
 * (`session_cards`, Desk on or off), so a name's card on a rest is the same
 * on every screen.
 */
export function useSessionChipSource(onOpen: (session: DeskSessionRef) => void, open: string | null = null): SessionChipSource {
  const rows = useShellStore((s) => allAgents(s.agents, s.rest?.status?.remote));
  const desk = useShellStore((s) => s.deskJobs);
  const named = useShellStore((s) => s.sessionCards);
  return useMemo(() => {
    const byPane = new Map(rows.map((row) => [row.pane_id, row]));
    const cards: DeskJob[] = [...laneCards(desk), ...(named?.cards ?? [])];
    return { facts: (session) => sessionFacts(byPane, cards, session, desk), onOpen, open };
  }, [rows, desk, named, onOpen, open]);
}
