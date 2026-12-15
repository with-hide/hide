// What Close all views would close now (with-hide/hide issue 3988): the one reading
// of the strip, its focus mode fold and each document's unsaved work, which
// the menu offers the item by and the press sends, so the two never differ.

import { documentCloseCarries } from "./buffers";
import { latestDraft } from "./editor/draft";
import { drawnPair, stripDisplays } from "./pairView";
import { editorTabFor, type ViewDisplaySnapshot } from "./snapshot";
import { useShellStore } from "./store";
import { closableViews, locateDisplay, workspaceKey, type ClosableViews, type ViewFrame } from "./viewLayout";
import { workspaceViewOf } from "./workspace";

/**
 * Whether the document of `display` holds work its own close would save or
 * ask about: an edit only this page has yet counts, since the core hears of
 * it a moment later.
 */
function unsaved(display: ViewDisplaySnapshot): boolean {
  const state = useShellStore.getState();
  const tab = editorTabFor(state.editor, display.tab_id);
  if (!tab || tab.kind !== "file") return false;
  return documentCloseCarries({ draft: latestDraft(tab.id), document: state.documents[tab.id] ?? null, dirty: tab.dirty }).kind !== "clean";
}

/** The tabs Close all views takes from the strip that holds `displayId`: the ones that strip draws, never one focus mode folds away. */
export function stripToClose(frame: ViewFrame, displayId: string): ClosableViews {
  const area = locateDisplay(frame.layout.root, displayId)?.area;
  // Focus mode is the front Workspace's; Desk's own desk has the same display ids and no fold.
  const view = workspaceViewOf(useShellStore.getState().rest);
  const pair = view && workspaceKey(view) === workspaceKey(frame.workspace) ? drawnPair(view) : null;
  return closableViews(area ? stripDisplays(pair, area) : [], unsaved);
}
