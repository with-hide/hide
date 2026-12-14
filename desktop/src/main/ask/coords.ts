// agent-desktop's unit and Electron's DIPs (D7, report-round3-context's 좌표
// 규칙). On macOS both are points from the main display's top left, so they
// are the same numbers. On Windows agent-desktop reads physical pixels and
// Electron places windows in DIPs, which differ by each display's scale;
// Electron's own conversion maps between them per display.

import type { Rectangle } from "electron";
import type { AdRect } from "./agentDesktop";

export type Coords = {
  unit: "point" | "pixel";
  /** A rectangle agent-desktop read, where Electron draws it. */
  toDip(rect: AdRect): Rectangle;
  /** A rectangle Electron drew (an overlay's drag, a display), in agent-desktop's unit. */
  toNative(rect: Rectangle): AdRect;
};

type Converter = { screenToDipRect(window: null, rect: Rectangle): Rectangle; dipToScreenRect(window: null, rect: Rectangle): Rectangle };

const plain = (rect: AdRect | Rectangle): Rectangle => ({ x: rect.x, y: rect.y, width: rect.width, height: rect.height });

export function coordsFor(platform: NodeJS.Platform, screen: Converter): Coords {
  if (platform !== "win32") return { unit: "point", toDip: plain, toNative: plain };
  return { unit: "pixel", toDip: (rect) => screen.screenToDipRect(null, plain(rect)), toNative: (rect) => screen.dipToScreenRect(null, plain(rect)) };
}
