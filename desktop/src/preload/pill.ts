// The pill's whole view of the host (`desktop/static/pill.html`): what it says in, where it stands, its press and its `×` out.
// No Node API, no other channel.

import { contextBridge, ipcRenderer, type IpcRendererEvent } from "electron";
import { PILL_CARD_CHANNEL, PILL_CLOSE_CHANNEL, PILL_PRESS_CHANNEL, PILL_STATE_CHANNEL } from "../channel";

contextBridge.exposeInMainWorld("hidePill", {
  onState(listener: (state: unknown) => void): void {
    ipcRenderer.on(PILL_STATE_CHANNEL, (_event: IpcRendererEvent, state: unknown) => listener(state));
  },
  card(box: unknown): void {
    ipcRenderer.send(PILL_CARD_CHANNEL, box);
  },
  press(phase: unknown): void {
    ipcRenderer.send(PILL_PRESS_CHANNEL, phase);
  },
  close(): void {
    ipcRenderer.send(PILL_CLOSE_CHANNEL);
  },
});
