// What the host hands the pick overlay page (`desktop/static/pick.js`) on each
// display: the theme, platform, where the pointer was at the press and whether
// Hide's face still stands beside it, windows front-to-back with their
// hit-testable elements converted to DIPs and pre-sorted smallest-first (none
// before the press's list is in), and the picked target with its tag label,
// once one is picked. Pure, so tests pin the exact wire shape without Electron.

import type { Rectangle } from "electron";
import type { TFunction } from "i18next";
import { askElementLabel } from "../../../../web/src/hostAsk";
import type { Coords } from "./coords";
import { targetRect, type PickElement, type PickTargetState, type PickWindow, type Point } from "./pick";
import { holds } from "./rect";


export type OverlayElement = {
  id: string;
  rect: Rectangle;
  tag: string;
};

export type OverlayWindow = {
  id: string;
  rect: Rectangle;
  app: string;
  /** Sorted smallest visible area first, deepest on ties (`extractPickElements`). */
  elements: OverlayElement[];
};

export type OverlayTarget = {
  kind: "window" | "region" | "element";
  /** Empty for a region over no window. */
  windowId: string;
  /** Present when `kind === "element"`. */
  elementId?: string;
  rect: Rectangle;
  /** Primary pill text shown on the picked target (Doop ①). */
  tag: string;
  /** The small window stands above the pick, so its tag goes below, where that covers nothing of it. */
  tagBelow: boolean;
};

export type OverlayState = {
  session: string;
  display: Rectangle;
  dark: boolean;
  platform: NodeJS.Platform;
  /** Where the pointer was at the press, when that was on this display: no move tells the page of a pointer that stands still. */
  pointer: Point | null;
  /** Nothing is picked and the small window is folded: Hide's face stands beside the pointer. */
  choosing: boolean;
  windows: OverlayWindow[];
  target: OverlayTarget | null;
  /** The face's question and, after it in small words, the click that picks a whole window (`native.pick.whole`). */
  words: { window: string; face: string; whole: string };
};

/**
 * Hover pill text for an element (Doop ① `TstLuqYm_B.png` & I3): the label
 * when it names the element (`버튼 · 보내기`), else `<종류> · 누르면 이것만`.
 */
export function formatHoverTag(element: Pick<PickElement, "role" | "name" | "named">, t: TFunction<"translation">): string {
  const label = askElementLabel({ role: element.role, name: element.named ? element.name : "" }, t);
  return element.named && element.name ? label : `${label} · ${t("native.pick.element")}`;
}

function overlayTarget(target: PickTargetState, tagBelow: boolean, coords: Coords, t: TFunction<"translation">): OverlayTarget {
  const app = target.window.app_name;
  const tag =
    target.kind === "region"
      ? app === "" ? t("ask.target.area") : t("ask.target.region", { app })
      : target.kind === "element"
        ? t("ask.target.element", { app, element: askElementLabel({ role: target.element.role, name: target.element.named ? target.element.name : "" }, t) })
        : t("ask.target.window", { app });
  return { kind: target.kind, windowId: target.window.id, ...(target.kind === "element" ? { elementId: target.element.id } : {}), rect: coords.toDip(targetRect(target)), tag, tagBelow };
}

export function buildOverlayState(input: {
  session: string;
  display: Rectangle;
  dark: boolean;
  platform: NodeJS.Platform;
  coords: Coords;
  /** The pointer at the press, in screen DIPs. */
  pointer: Point;
  choosing: boolean;
  windows: readonly PickWindow[];
  elementsByWindow: ReadonlyMap<string, readonly PickElement[]>;
  target: PickTargetState | null;
  /** Whether the small window stands above the element or region picked (`cardAbove`). */
  cardAbove: boolean;
  t: TFunction<"translation">;
}): OverlayState {
  const { session, display, dark, platform, coords, pointer, choosing, windows, elementsByWindow, target, cardAbove, t } = input;
  return {
    session,
    display,
    dark,
    platform,
    pointer: holds(display, pointer) ? pointer : null,
    choosing,
    windows: windows.map((window) => ({
      id: window.id,
      rect: coords.toDip(window.bounds),
      app: window.app_name,
      elements: (elementsByWindow.get(window.id) ?? []).map((element) => ({
        id: element.id,
        rect: coords.toDip(element.hitBounds),
        tag: formatHoverTag(element, t),
      })),
    })),
    target: target && overlayTarget(target, cardAbove, coords, t),
    // ⌘ on macOS, Ctrl on Windows: the modifier `pick.js` reads for a whole window.
    words: { window: t("native.pick.window"), face: t("native.pick.face"), whole: t("native.pick.whole", { key: platform === "darwin" ? "⌘" : "Ctrl" }) },
  };
}
