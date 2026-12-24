// The pick overlay's whole view of the host (`desktop/static/pick.html`):
// what it draws in, the pointer out. No Node API, no other channel.

import { contextBridge, ipcRenderer, type IpcRendererEvent } from "electron";
import { PICK_POINTER_CHANNEL, PICK_STATE_CHANNEL } from "../channel";

contextBridge.exposeInMainWorld("hidePick", {
  onState(listener: (state: unknown) => void): void {
    ipcRenderer.on(PICK_STATE_CHANNEL, (_event: IpcRendererEvent, state: unknown) => listener(state));
  },
  pointer(kind: unknown, x: unknown, y: unknown, x2?: unknown, y2?: unknown): void {
    ipcRenderer.send(PICK_POINTER_CHANNEL, kind, x, y, x2, y2);
  },
});
