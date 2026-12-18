// The desk Hide's whole view of the host (`desktop/static/desk-hide.html`): what it shows in, where its body and bubble
// stand, a press on it, its bubble's action and a right press for its menu out. No Node API, no other channel.

import { contextBridge, ipcRenderer, type IpcRendererEvent } from "electron";
import { DESK_HIDE_BUBBLE_CHANNEL, DESK_HIDE_CARD_CHANNEL, DESK_HIDE_MENU_CHANNEL, DESK_HIDE_PRESS_CHANNEL, DESK_HIDE_STATE_CHANNEL } from "../channel";

contextBridge.exposeInMainWorld("hideDesk", {
  onState(listener: (state: unknown) => void): void {
    ipcRenderer.on(DESK_HIDE_STATE_CHANNEL, (_event: IpcRendererEvent, state: unknown) => listener(state));
  },
  card(box: unknown): void {
    ipcRenderer.send(DESK_HIDE_CARD_CHANNEL, box);
  },
  press(phase: unknown): void {
    ipcRenderer.send(DESK_HIDE_PRESS_CHANNEL, phase);
  },
  bubble(): void {
    ipcRenderer.send(DESK_HIDE_BUBBLE_CHANNEL);
  },
  menu(): void {
    ipcRenderer.send(DESK_HIDE_MENU_CHANNEL);
  },
});
