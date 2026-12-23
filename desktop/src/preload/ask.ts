// The small window's whole view of the host (Ask with a hotkey,
// `web/src/hostAsk.ts`): the pick's state in, that a press is drawn, the end of the pick, `앱 붙이기`, the close, the
// fold into the desk Hide, Hide's own window, macOS's Accessibility settings, where its card stands, the height that needs,
// a press on its handle or an edge, whether its conversation works or asks out, and a path its conversation names, probed
// or opened by the system; and the Hide & Peek conversation the main window asked it to continue. No Node API, no other channel; the
// main process hears these only from that window's top frame on the daemon
// origin (`ask/askHost.ts`).

import { contextBridge, ipcRenderer, type IpcRendererEvent } from "electron";
import { ASK_ACTIVITY_CHANNEL, ASK_CARD_CHANNEL, ASK_CLOSE_CHANNEL, ASK_CONTINUE_CHANNEL, ASK_DRAWN_CHANNEL, ASK_END_PICKING_CHANNEL, ASK_FOLD_CHANNEL, ASK_GET_CHANNEL, ASK_HEIGHT_CHANNEL, ASK_LIVE_SPEECH_CHANNELS, ASK_MOVE_CHANNEL, ASK_OPEN_HIDE_CHANNEL, ASK_OPEN_PATH_CHANNEL, ASK_OPEN_SETTINGS_CHANNEL, ASK_PICK_CHANNEL, ASK_PROBE_PATHS_CHANNEL, ASK_RESIZE_CHANNEL, ASK_UPDATE_CHANNEL } from "../channel";
import { createLiveSpeechBridge } from "./liveSpeech";
import { readAskUpdate, type AskActivity, type AskEdge, type AskUpdate, type CardBox, type HideAskBridge } from "../../../web/src/hostAsk";
import type { ProbedPath } from "../../../web/src/host";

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
  onContinue(listener: (thread: number) => void): () => void {
    const handler = (_event: IpcRendererEvent, value: unknown) => {
      if (Number.isSafeInteger(value) && (value as number) > 0) listener(value as number);
    };
    ipcRenderer.on(ASK_CONTINUE_CHANNEL, handler);
    return () => ipcRenderer.removeListener(ASK_CONTINUE_CHANNEL, handler);
  },
  drawn(session: string): void {
    ipcRenderer.send(ASK_DRAWN_CHANNEL, session);
  },
  endPicking(): void {
    ipcRenderer.send(ASK_END_PICKING_CHANNEL);
  },
  pick(): void {
    ipcRenderer.send(ASK_PICK_CHANNEL);
  },
  close(): void {
    ipcRenderer.send(ASK_CLOSE_CHANNEL);
  },
  fold(): void {
    ipcRenderer.send(ASK_FOLD_CHANNEL);
  },
  openHide(): void {
    ipcRenderer.send(ASK_OPEN_HIDE_CHANNEL);
  },
  openSettings(): void {
    ipcRenderer.send(ASK_OPEN_SETTINGS_CHANNEL);
  },
  card(box: CardBox): void {
    ipcRenderer.send(ASK_CARD_CHANNEL, box);
  },
  setHeight(height: number): void {
    if (Number.isFinite(height)) ipcRenderer.send(ASK_HEIGHT_CHANNEL, height);
  },
  move(phase: "start" | "end"): void {
    ipcRenderer.send(ASK_MOVE_CHANNEL, phase);
  },
  resize(phase: "start" | "end", edge: AskEdge): void {
    ipcRenderer.send(ASK_RESIZE_CHANNEL, phase, edge);
  },
  activity(activity: AskActivity): void {
    ipcRenderer.send(ASK_ACTIVITY_CHANNEL, activity);
  },
  probePaths(paths: string[]): Promise<ProbedPath[]> {
    return ipcRenderer.invoke(ASK_PROBE_PATHS_CHANNEL, paths) as Promise<ProbedPath[]>;
  },
  openPath(path: string): void {
    ipcRenderer.send(ASK_OPEN_PATH_CHANNEL, path);
  },
  ...(process.platform === "darwin" ? { liveSpeech: createLiveSpeechBridge(ASK_LIVE_SPEECH_CHANNELS) } : {}),
};

contextBridge.exposeInMainWorld("hideAsk", bridge);
