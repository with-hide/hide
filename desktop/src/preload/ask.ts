// The small window's whole view of the host (Ask with a hotkey,
// `web/src/hostAsk.ts`): the pick's state in, the end of the pick, the close,
// Hide's own window, macOS's Accessibility settings, whether the pointer is over its card and the height that needs out. No Node API, no other channel; the
// main process hears these only from that window's top frame on the daemon
// origin (`ask/askHost.ts`).

import { contextBridge, ipcRenderer, type IpcRendererEvent } from "electron";
import { ASK_CLOSE_CHANNEL, ASK_END_PICKING_CHANNEL, ASK_GET_CHANNEL, ASK_HEIGHT_CHANNEL, ASK_OPEN_HIDE_CHANNEL, ASK_OPEN_SETTINGS_CHANNEL, ASK_POINTER_CHANNEL, ASK_UPDATE_CHANNEL } from "../channel";
import { readAskUpdate, type AskUpdate, type HideAskBridge } from "../../../web/src/hostAsk";

const bridge: HideAskBridge = {
  onUpdate(listener: (update: AskUpdate) => void): () => void {
    const handler = (_event: IpcRendererEvent, value: unknown) => {
      const update = readAskUpdate(value);
      if (update) listener(update);
    };
    ipcRenderer.on(ASK_UPDATE_CHANNEL, handler);
    // Registered first, then asked: an update sent while the page loaded is not lost.
    ipcRenderer.send(ASK_GET_CHANNEL);
    return () => ipcRenderer.removeListener(ASK_UPDATE_CHANNEL, handler);
  },
  endPicking(): void {
    ipcRenderer.send(ASK_END_PICKING_CHANNEL);
  },
  close(): void {
    ipcRenderer.send(ASK_CLOSE_CHANNEL);
  },
  openHide(): void {
    ipcRenderer.send(ASK_OPEN_HIDE_CHANNEL);
  },
  openSettings(): void {
    ipcRenderer.send(ASK_OPEN_SETTINGS_CHANNEL);
  },
  pointer(over: boolean): void {
    ipcRenderer.send(ASK_POINTER_CHANNEL, over);
  },
  setHeight(height: number): void {
    if (Number.isFinite(height)) ipcRenderer.send(ASK_HEIGHT_CHANNEL, height);
  },
};

contextBridge.exposeInMainWorld("hideAsk", bridge);
