// What the host hands the pick overlay page (`desktop/static/pick.js`) on each
// display: the theme, platform, where the pointer was at the press and whether
// Hide's face still stands beside it, windows front-to-back in DIPs (none
// before the press's list is in), and the picked target with its tag label,
// once one is picked. The page outlines and picks whole windows only, so no
// window's elements go to it. Pure, so tests pin the exact wire shape without Electron.

import type { Rectangle } from "electron";
import type { TFunction } from "i18next";
import type { Coords } from "./coords";
import { targetRect, type PickTargetState, type PickWindow, type Point } from "./pick";
import { holds } from "./rect";


export type OverlayWindow = {
  id: string;
  rect: Rectangle;
  app: string;
};

export type OverlayTarget = {
  kind: "window" | "region";
  /** Empty for a region over no window. */
  windowId: string;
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
  /** The pick shows: the screen dims from the press (on macOS once the screen's picture has begun), the windows outlined. */
  shown: boolean;
  windows: OverlayWindow[];
  target: OverlayTarget | null;
  /** A window's outline's words after its app (`native.pick.window`) and the face's question. */
  words: { window: string; face: string };
};

function overlayTarget(target: PickTargetState, tagBelow: boolean, coords: Coords, t: TFunction<"translation">): OverlayTarget {
  const app = target.window.app_name;
  const tag =
    target.kind === "region"
      ? app === "" ? t("ask.target.area") : t("ask.target.region", { app })
      : t("native.pick.windowPicked", { app });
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
  choosing: boolean;
  shown: boolean;
  windows: readonly PickWindow[];
  target: PickTargetState | null;
  /** Whether the small window stands above the element or region picked (`cardAbove`). */
  cardAbove: boolean;
  t: TFunction<"translation">;
}): OverlayState {
  const { session, display, dark, platform, coords, pointer, choosing, shown, windows, target, cardAbove, t } = input;
  return {
    session,
    display,
    dark,
    platform,
    pointer: holds(display, pointer) ? pointer : null,
    choosing,
    shown,
    windows: windows.map((window) => ({ id: window.id, rect: coords.toDip(window.bounds), app: window.app_name })),
    target: target && overlayTarget(target, cardAbove, coords, t),
    words: { window: t("native.pick.window"), face: t("native.pick.face") },
  };
}
