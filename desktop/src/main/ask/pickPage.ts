// What the host hands the pick overlay page (`desktop/static/pick.js`) on each
// display: the theme, platform, windows front-to-back with their hit-testable
// elements converted to DIPs and pre-sorted smallest-first, and the picked
// target with its tag label. Pure, so tests pin the exact wire shape without Electron.

import type { Rectangle } from "electron";
import type { TFunction } from "i18next";
import { askElementLabel } from "../../../../web/src/hostAsk";
import type { Coords } from "./coords";
import type { PickElement, PickTargetState, PickWindow } from "./pick";


export type OverlayElement = {
  id: string;
  rect: Rectangle;
  tag: string;
};

export type OverlayWindow = {
  id: string;
  rect: Rectangle;
  app: string;
  /** True once the host has finished reading this window's elements (even if zero were exposed). */
  loaded: boolean;
  /** Sorted smallest visible area first, deepest on ties (`extractPickElements`). */
  elements: OverlayElement[];
};

export type OverlayTarget = {
  kind: "window" | "region" | "element";
  windowId: string;
  /** Present when `kind === "element"`. */
  elementId?: string;
  rect: Rectangle;
  app: string;
  /** Primary pill text shown on the picked target (Doop ①). */
  tag: string;
};

export type OverlayState = {
  session: string;
  display: Rectangle;
  dark: boolean;
  platform: NodeJS.Platform;
  windows: OverlayWindow[];
  target: OverlayTarget;
  words: { window: string; region: string; element: string };
  unit: "point" | "pixel";
};

/**
 * Hover pill text for an element (Doop ① `TstLuqYm_B.png` & I3): the label
 * when it names the element (`버튼 · 보내기`), else `<종류> · 누르면 이것만`.
 */
export function formatHoverTag(element: Pick<PickElement, "role" | "name" | "named">, t: TFunction<"translation">): string {
  const label = askElementLabel({ role: element.role, name: element.named ? element.name : "" }, t);
  return element.named && element.name ? label : `${label} · ${t("native.pick.element")}`;
}

export function buildOverlayState(input: {
  session: string;
  display: Rectangle;
  dark: boolean;
  platform: NodeJS.Platform;
  coords: Coords;
  windows: readonly PickWindow[];
  elementsByWindow: ReadonlyMap<string, readonly PickElement[]>;
  target: PickTargetState;
  t: TFunction<"translation">;
}): OverlayState {
  const { session, display, dark, platform, coords, windows, elementsByWindow, target, t } = input;
  const targetRect =
    target.kind === "region"
      ? coords.toDip(target.region)
      : target.kind === "element"
        ? coords.toDip(target.element.hitBounds)
        : coords.toDip(target.window.bounds);
  const targetTag =
    target.kind === "region"
      ? t("ask.target.region", { app: target.window.app_name })
      : target.kind === "element"
        ? t("ask.target.element", { app: target.window.app_name, element: askElementLabel({ role: target.element.role, name: target.element.named ? target.element.name : "" }, t) })
        : t("ask.target.window", { app: target.window.app_name });

  return {
    session,
    display,
    dark,
    platform,
    windows: windows.map((window) => {
      const list = elementsByWindow.get(window.id);
      return {
        id: window.id,
        rect: coords.toDip(window.bounds),
        app: window.app_name,
        loaded: list !== undefined,
        elements: (list ?? []).map((element) => ({
          id: element.id,
          rect: coords.toDip(element.hitBounds),
          tag: formatHoverTag(element, t),
        })),
      };
    }),
    target: {
      kind: target.kind,
      windowId: target.window.id,
      ...(target.kind === "element" ? { elementId: target.element.id } : {}),
      rect: targetRect,
      app: target.window.app_name,
      tag: targetTag,
    },
    words: {
      window: t("native.pick.window"),
      region: t("native.pick.region"),
      element: t("native.pick.element"),
    },
    unit: coords.unit,
  };
}
