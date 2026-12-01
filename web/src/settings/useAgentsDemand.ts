import { useEffect } from "react";
import type { Actions } from "../actions";
import { useShellStore } from "../store";

// The page's demand is one value on its connection, while several parts can
// read the probe at once (a settings tab, the settings copy's result over
// it, the first-run wizard): the page declares it while any of them is
// mounted and visible, and takes it back only when the last one goes.
const holders = new Set<symbol>();
let declared = false;

function declare(actions: Actions): void {
  const observing = holders.size > 0 && document.visibilityState === "visible";
  if (observing === declared) return;
  declared = observing;
  actions.observeAgents(observing);
}

/**
 * The provider probe and the hook diagnosis run only while a page shows a part
 * that reads them (B8). A hidden browser tab is not looking either; the
 * daemon releases this page's demand if the socket drops. A reconnect is a
 * new connection whose demand starts empty, so the demand is declared again
 * each time the page is live. `kit` also reads this machine's kit once.
 */
export function useAgentsDemand(actions: Actions, kit: boolean) {
  const live = useShellStore((s) => s.connection === "live");
  useEffect(() => {
    if (!live) return;
    const holder = Symbol("agents demand");
    const report = () => declare(actions);
    holders.add(holder);
    report();
    if (kit) actions.checkKit();
    document.addEventListener("visibilitychange", report);
    return () => {
      document.removeEventListener("visibilitychange", report);
      holders.delete(holder);
      report();
    };
  }, [actions, live, kit]);
}
