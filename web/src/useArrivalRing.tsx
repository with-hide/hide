import { useEffect, useState, type ReactNode } from "react";
import { PaneArriveRing } from "./components/focus-veil";
import { useUiStore } from "./ui";

/**
 * The ring the surface `at` (a pane's id, or a bot thread's `threadBox`) draws once when the operator arrives at it
 * (`arrival` in `ui.ts`), taken as soon as the surface is `ready` to wear it; null at rest. The surface is `relative`.
 */
export function useArrivalRing(at: string, ready = true): ReactNode {
  const arrived = useUiStore((s) => (s.arrival?.at === at ? s.arrival.revision : null));
  const [ring, setRing] = useState<number | null>(null);
  useEffect(() => {
    if (!ready || arrived === null) return;
    setRing(arrived);
    useUiStore.getState().setArrival(null);
  }, [ready, arrived]);
  return ring === null ? null : <PaneArriveRing press={ring} onEnd={() => setRing(null)} />;
}
