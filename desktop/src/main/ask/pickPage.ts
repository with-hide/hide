// What the host hands the pick overlay page (`desktop/static/pick.js`) on each
// display: the theme, platform, where the pointer was at the press and whether
// the pick shows yet, windows front-to-back in DIPs (none before the press's
// list is in), what the pointer's label shows of the windows it was over
// (`looks`), and the picked target, with a tag for a region, once one is picked.
// The page labels and picks whole windows only, so no window's elements go to
// it. Pure, so tests pin the exact wire shape without Electron.

import type { Rectangle } from "electron";
import type { TFunction } from "i18next";
import type { Coords } from "./coords";
import { targetRect, type PickTargetState, type PickWindow, type Point } from "./pick";
import { holds } from "./rect";


export type OverlayWindow = {
  id: string;
  rect: Rectangle;
  app: string;
  /** One of Hide's own: it covers what stands behind it, and the pointer over it names and picks nothing. */
  own?: true;
};

/** What the pointer's label shows of one window: its picture at the press and its app's icon, as `data:` URLs, each null until it is in. */
export type OverlayLook = { picture: string | null; icon: string | null };

export type OverlayTarget = {
  kind: "window" | "region";
  /** Empty for a region over no window. */
  windowId: string;
  rect: Rectangle;
  /** A picked region's primary tag; null for a window, which the pointer's label names. */
  tag: string | null;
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
  /** The pick shows: the label stands at the pointer from the press (on macOS once the screen's picture has begun). */
  shown: boolean;
  windows: OverlayWindow[];
  /** By window id, for the windows the pointer was over this press. */
  looks: Record<string, OverlayLook>;
  target: OverlayTarget | null;
  /** The word after a picked window's app in the label (`native.pick.picked`). */
  words: { picked: string };
};

function overlayTarget(target: PickTargetState, tagBelow: boolean, coords: Coords, t: TFunction<"translation">): OverlayTarget {
  const app = target.window.app_name;
  const tag = target.kind === "region" ? (app === "" ? t("ask.target.area") : t("ask.target.region", { app })) : null;
  return { kind: target.kind, windowId: target.window.id, rect: coords.toDip(targetRect(target)), tag, tagBelow };
}

export function buildOverlayState(input: {
  session: string;
  display: Rectangle;
  dark: boolean;
  platform: NodeJS.Platform;
  coords: Coords;
  /** The pointer at the press, in screen DIPs. */
  pointer: Point;
  shown: boolean;
  windows: readonly PickWindow[];
  looks: ReadonlyMap<string, OverlayLook>;
  target: PickTargetState | null;
  /** Whether the small window stands above the element or region picked (`cardAbove`). */
  cardAbove: boolean;
  t: TFunction<"translation">;
}): OverlayState {
  const { session, display, dark, platform, coords, pointer, shown, windows, looks, target, cardAbove, t } = input;
  return {
    session,
    display,
    dark,
    platform,
    pointer: holds(display, pointer) ? pointer : null,
    shown,
    windows: windows.map((window) => ({ id: window.id, rect: coords.toDip(window.bounds), app: window.app_name, ...(window.own ? { own: true as const } : {}) })),
    looks: Object.fromEntries(looks),
    target: target && overlayTarget(target, cardAbove, coords, t),
    words: { picked: t("native.pick.picked") },
  };
}
