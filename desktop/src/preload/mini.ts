// The screen mini's whole view of the host (`web/src/ask/hostMini.ts`, mission-156
// takeover): what it shows in, the operator's answer, 멈추기, the expand
// arrow, `작은 창에서 보기` and where its card stands out. No Node API, no other channel; the main process hears these only
// from the mini's own top frame on the daemon origin (`ask/mini/miniWindow.ts`).

import { contextBridge, ipcRenderer, type IpcRendererEvent } from "electron";
import { MINI_CARD_CHANNEL, MINI_EXPAND_CHANNEL, MINI_GET_CHANNEL, MINI_SETTLE_CHANNEL, MINI_SHOWN_CHANNEL, MINI_SMALL_CHANNEL, MINI_STOP_CHANNEL, MINI_VIEW_CHANNEL } from "../channel";
import type { CardBox } from "../../../web/src/hostAsk";
import { readMiniView, type HideMiniBridge, type MiniView } from "../../../web/src/ask/hostMini";

const bridge: HideMiniBridge = {
  onView(listener: (view: MiniView) => void): () => void {
    const handler = (_event: IpcRendererEvent, value: unknown) => {
      const view = readMiniView(value);
      if (view) listener(view);
    };
    ipcRenderer.on(MINI_VIEW_CHANNEL, handler);
    // Registered first, then asked: a view sent while the page loaded is not lost.
    ipcRenderer.send(MINI_GET_CHANNEL);
    return () => ipcRenderer.removeListener(MINI_VIEW_CHANNEL, handler);
  },
  settle(id: string, allow: boolean): void {
    ipcRenderer.send(MINI_SETTLE_CHANNEL, id, allow);
  },
  stop(): void {
    ipcRenderer.send(MINI_STOP_CHANNEL);
  },
  expand(): void {
    ipcRenderer.send(MINI_EXPAND_CHANNEL);
  },
  small(): void {
    ipcRenderer.send(MINI_SMALL_CHANNEL);
  },
  card(box: CardBox): void {
    ipcRenderer.send(MINI_CARD_CHANNEL, box);
  },
  shown(id: string, kind: MiniView["kind"]): void {
    ipcRenderer.send(MINI_SHOWN_CHANNEL, id, kind);
  },
};

contextBridge.exposeInMainWorld("hideMini", bridge);
