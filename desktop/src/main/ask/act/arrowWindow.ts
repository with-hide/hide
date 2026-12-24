// The arrow's own window (`arrow.ts`): small, see-through, above other windows,
// taking no mouse and no keyboard, kept out of captures, never in the Dock or
// the taskbar, on every Space and over a full-screen app on macOS.

import { BrowserWindow } from "electron";
import { ARROW_PAGE } from "./arrow";

export { arrowFile, PressArrow } from "./arrow";

export function makeArrowWindow(): BrowserWindow {
  const window = new BrowserWindow({
    width: 28,
    height: 28,
    show: false,
    frame: false,
    transparent: true,
    hasShadow: false,
    resizable: false,
    movable: false,
    minimizable: false,
    maximizable: false,
    fullscreenable: false,
    skipTaskbar: true,
    focusable: false,
    ...(process.platform === "darwin" ? { type: "panel" as const } : {}),
    webPreferences: { sandbox: true, contextIsolation: true, nodeIntegration: false, javascript: false, spellcheck: false },
  });
  window.setIgnoreMouseEvents(true);
  window.setContentProtection(true);
  window.setAlwaysOnTop(true, "screen-saver");
  if (process.platform === "darwin") window.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true, skipTransformProcessType: true });
  window.webContents.on("will-navigate", (event) => event.preventDefault());
  void window.loadURL(`data:text/html;charset=utf-8,${encodeURIComponent(ARROW_PAGE)}`);
  return window;
}
