// The desktop window's frame as the shell's top row has to leave room for it
// (PRD sidebar-titlebar-refresh D-15, D-17, B21, B23): macOS's traffic lights
// over the row's left end while the window is not full screen; nothing on
// Windows, Linux or in a browser tab. Another computer's screen is a view
// of the window that shows it, which says how much of that view's left end
// its buttons cover; this page never guesses which system that window runs.

import { useEffect, useState, useSyncExternalStore } from "react";
import { hostBridge, type WindowChrome } from "./host";
import { isRemoteView, readViewer, subscribeViewer } from "./remoteView";

/** Before the host has answered, a macOS window is assumed to have its traffic lights, so no first frame draws under them. */
function firstGuess(): WindowChrome {
  return { trafficLights: hostBridge()?.platform === "darwin", fullscreen: false };
}

export function useWindowChrome(): WindowChrome {
  const [chrome, setChrome] = useState<WindowChrome>(firstGuess);
  useEffect(() => hostBridge()?.onWindowChrome(setChrome), []);
  return chrome;
}

/**
 * The width the window's buttons cover at the top row's left end, as a CSS
 * length, or null when none does: in this desktop window the traffic
 * lights' space while it is not full screen; in another computer's screen
 * what the window showing it says (`Viewer.buttons`), nothing before it
 * says or from an older desktop app; in a browser tab, nothing.
 */
export function useButtonsCover(): string | null {
  const chrome = useWindowChrome();
  const viewer = useSyncExternalStore(subscribeViewer, readViewer, () => null);
  if (isRemoteView()) return viewer?.buttons ? `${viewer.buttons}px` : null;
  return chrome.trafficLights && !chrome.fullscreen ? "var(--size-traffic-light-inset)" : null;
}
