import { useCallback, useEffect, useRef } from "react";
import type { Actions } from "../../actions";
import { useShellStore } from "../../store";
import { attachTerminal, focusTerminal, requestView, setTextScale } from "../../terminals";
import { sayViewing } from "../../terminalViewing";
import { useOutsidePressSurface } from "../ui/layer";

/**
 * The session's own terminal in the panel beside Desk (`터미널 ⌘J`): the pane's one xterm, moved here from the
 * hidden lot it is parked in while Desk is in front and parked again when the panel shows the conversation or Desk
 * leaves the front, so what is typed, selected and scrolled is the pane's own (`terminals.ts`). The window tells the
 * core it shows the pane (`pane_viewing`), which keeps it attached, shown to its node and awake though its tab is
 * not in front; the grid follows the panel's size as a tab's does, and the tab's size comes back when its tab shows.
 */
export function SessionTerminal({ paneId, actions }: { paneId: string; actions: Actions }) {
  const host = useRef<HTMLDivElement | null>(null);
  // A press on the terminal closes an open popover, though the terminal stops its `mousedown`, as in its tab.
  const outsideSurface = useOutsidePressSurface();
  const setHost = useCallback((node: HTMLDivElement | null) => {
    host.current = node;
    outsideSurface(node);
  }, [outsideSurface]);
  const scale = useShellStore((s) => s.rest?.ui_state?.pane_text_scales?.[paneId] ?? 1);
  const viewGeneration = useShellStore((s) => s.viewGeneration);
  // Said before the terminal is shown, so a pane its tab no longer keeps attached is attached again for it.
  useEffect(() => sayViewing((on) => actions.paneViewing(paneId, on)), [actions, paneId]);
  useEffect(() => {
    if (!host.current) return undefined;
    const park = attachTerminal(paneId, host.current, actions.dispatch, actions, useShellStore.getState().rest?.ui_state?.pane_text_scales?.[paneId] ?? 1);
    focusTerminal(paneId);
    return park;
  }, [paneId, actions]);
  // After a self-contained snapshot the core may have started again, so the terminal asks for a full frame, as a
  // pane in its tab does (`PaneView`); the attach already asked for the first one.
  const shownGeneration = useRef(viewGeneration);
  useEffect(() => {
    if (viewGeneration === shownGeneration.current) return;
    shownGeneration.current = viewGeneration;
    requestView(paneId);
  }, [paneId, viewGeneration]);
  useEffect(() => {
    setTextScale(paneId, scale);
  }, [paneId, scale]);
  // The terminal's element is placed against its host, as in a pane of its tab.
  return <div ref={setHost} className="relative min-h-0 min-w-0 flex-1 bg-background" data-desk-session-terminal-view={paneId} />;
}
