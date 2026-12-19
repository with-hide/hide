import { neighbourBox, type Edge } from "./areaLayout";

/** Reads `--size-pane-gap` from the root; returns 0 only when unset (e.g. stylesheet-free jsdom). */
function readPaneGap(): number {
  const raw = getComputedStyle(document.documentElement).getPropertyValue("--size-pane-gap").trim();
  if (!raw) return 0;
  const parsed = Number.parseFloat(raw);
  if (!Number.isFinite(parsed) || parsed < 0) throw new Error(`Invalid --size-pane-gap token: ${raw}`);
  return parsed;
}

/** Effective CSS zoom factor of `element` so `--size-pane-gap` matches `getBoundingClientRect()` coordinates under `style.zoom`. */
function cssZoomOf(element: HTMLElement): number {
  const native = (element as HTMLElement & { currentCSSZoom?: number }).currentCSSZoom;
  if (typeof native === "number" && Number.isFinite(native) && native > 0) return native;
  if (element.offsetWidth > 0) {
    const ratio = element.getBoundingClientRect().width / element.offsetWidth;
    if (Number.isFinite(ratio) && ratio > 0) return ratio;
  }
  return 1;
}

/** Only the panes drawn beside this keyboard owner, in this tab and Agent area. */
export function adjacentPane(paneId: string, direction: Edge): string | null {
  const pane = document.querySelector(`[data-pane-view="${CSS.escape(paneId)}"]`);
  const canvas = pane?.closest<HTMLElement>("[data-canvas]");
  if (!canvas || canvas.dataset.zoomed === "true") return null;
  const boxes = Array.from(canvas.querySelectorAll<HTMLElement>("[data-layout-pane]"))
    .map((element) => ({ id: element.dataset.layoutPane!, rect: element.getBoundingClientRect() }))
    .filter(({ rect }) => rect.width > 0 && rect.height > 0);
  // Adjacent panes sit across `--size-pane-gap` (scaled by effective CSS zoom)
  // and CSS rounding; cross the gap plus one physical display pixel without
  // ever jumping another pane.
  const zoom = cssZoomOf(canvas);
  return neighbourBox(boxes, paneId, direction, readPaneGap() * zoom + Math.max(1, zoom) / window.devicePixelRatio);
}
