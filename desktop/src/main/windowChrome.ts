// The main window's frame (PRD sidebar-titlebar-refresh D-15, D-17). On
// macOS the title bar is hidden and the traffic lights stay, drawn over the
// left end of the shell's own top row, which reserves room for them; on
// Windows and Linux the system's frame stays and the shell draws the same
// row without that room. Fullscreen takes the traffic lights away, so the
// shell is told when the window enters and leaves it. Another computer's
// screen is a view of this window placed after its rail, whose page draws
// its own top row: the window tells that page how much of the view's left
// end the traffic lights cover, since the page cannot know.

import type { BrowserWindowConstructorOptions } from "electron";
import tokens from "../../../design/tokens.json";
import type { WindowChrome } from "../../../web/src/host";

/** The shell's top row (`--size-tab-strip`); the traffic lights are centered in it. */
export const TOP_ROW_HEIGHT = 32;
/** The traffic lights' own height on macOS, so their top sits half the spare height down. */
const TRAFFIC_LIGHTS_HEIGHT = 14;
/** Their left margin; the shell reserves `--size-traffic-light-inset` for the three of them. */
const TRAFFIC_LIGHTS_X = 12;
/** What the shell's top row leaves at its left end for the traffic lights, read from the design tokens. */
const TRAFFIC_LIGHTS_INSET = tokens.tokens["--size-traffic-light-inset"].value;

/** Whether this system's main window hides its title bar and draws the shell's row under the traffic lights. */
export function hidesTitleBar(platform: NodeJS.Platform): boolean {
  return platform === "darwin";
}

/** The frame options of the main window on this system; browser popups keep their own frame. */
export function frameOptions(platform: NodeJS.Platform): Pick<BrowserWindowConstructorOptions, "titleBarStyle" | "trafficLightPosition"> {
  if (!hidesTitleBar(platform)) return {};
  return { titleBarStyle: "hidden", trafficLightPosition: { x: TRAFFIC_LIGHTS_X, y: Math.round((TOP_ROW_HEIGHT - TRAFFIC_LIGHTS_HEIGHT) / 2) } };
}

/** What the frame takes of the shell's top row now. */
export function windowChrome(platform: NodeJS.Platform, fullscreen: boolean): WindowChrome {
  return { trafficLights: hidesTitleBar(platform), fullscreen };
}

/**
 * How much of the left end of a view placed `viewLeft` points into the
 * window the traffic lights cover, as the shell's own row reserves for
 * them: none past them, in fullscreen, or on a system without them.
 */
export function buttonsCover(chrome: WindowChrome, viewLeft: number): number {
  return chrome.trafficLights && !chrome.fullscreen ? Math.max(0, TRAFFIC_LIGHTS_INSET - viewLeft) : 0;
}
