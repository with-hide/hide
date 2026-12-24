// Going back from outside the page: the Android app's system back and a finger from the left edge (`edge.ts`) both press what the page
// itself shows for it, one at a time: an open menu, then an open sheet, then the page's own back.

import { coveringLayer, useUiStore } from "../ui";
import { canTellBack, tellBack } from "./appBridge";

const BACK = "button[data-phone-back]:not(:disabled)";

/** The back control a person sees in `within`; a kept screen's is not drawn and a leaving one's is inert. */
function backIn(within: ParentNode): HTMLButtonElement | null {
  return [...within.querySelectorAll<HTMLButtonElement>(BACK)].filter((button) => button.getClientRects().length > 0 && !button.closest("[inert]")).at(-1) ?? null;
}

function openLayer(): (() => void) | null {
  return coveringLayer(useUiStore.getState().escapeLayers);
}

/** Whether the page shows a back control now. */
export const backShown = (): boolean => backIn(document) !== null;

/** Whether a menu, a sheet or a dialog is open over the page. */
export const layerOpen = (): boolean => openLayer() !== null;

/** Closes every menu, sheet and dialog now open, the innermost first. */
export function closeLayers(): void {
  let layers = useUiStore.getState().escapeLayers;
  for (let close = coveringLayer(layers); close; close = coveringLayer(layers)) {
    const closing = close;
    layers = layers.filter((layer) => layer !== closing);
    closing();
  }
}

/** Goes back one step; false when there is nothing to go back from. */
export function pressBack(): boolean {
  const close = openLayer();
  const menu = document.querySelector('[role="menu"][data-state="open"], [role="listbox"][data-state="open"]');
  const dialog = menu ? null : [...document.querySelectorAll('[role="dialog"][data-state="open"], [role="alertdialog"][data-state="open"]')].at(-1);
  // A sheet with steps of its own goes back through them first.
  const button = close ? (dialog ? backIn(dialog) : null) : backIn(document);
  if (!button && !close) return false;
  if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
  if (button) button.click();
  else close?.();
  return true;
}

/**
 * Hands the page's back to the app until the returned stop: the app presses it with `window.hidePhoneBack`, and is told whether there
 * is anything to go back from, so that on the first screen Android shows its own preview of leaving. `can` is what the page itself
 * has under it; `follow` calls back when that may have changed.
 */
export function followAppBack(can: () => boolean, follow: (changed: () => void) => () => void): () => void {
  const host = window as unknown as { hidePhoneBack?: () => boolean };
  host.hidePhoneBack = pressBack;
  let told: boolean | null = null;
  const tell = () => {
    const now = can() || layerOpen();
    if (now === told || !canTellBack()) return;
    told = now;
    void tellBack(now).catch((error: unknown) => console.warn("phone.back_untold", String(error)));
  };
  tell();
  const stops = [follow(tell), useUiStore.subscribe(tell)];
  return () => {
    stops.forEach((stop) => stop());
    delete host.hidePhoneBack;
  };
}
