// Shared preload bridge for on-device live speech (`web/src/host.ts`,
// `desktop/src/main/liveSpeech.ts`), bound to one surface's own channel prefix
// (`hide`, `hide-ask`, or `hide-remote`). Validates every event coming back from
// the main process before calling page listeners.

import { ipcRenderer, type IpcRendererEvent } from "electron";
import type { LiveSpeechBridge, LiveSpeechEvent, LiveSpeechUnavailableReason } from "../../../web/src/host";
import type { LiveSpeechChannels } from "../channel";

const REASONS: ReadonlySet<string> = new Set([
  "permission_denied",
  "permission_not_determined",
  "no_on_device_model",
  "busy",
  "unsupported",
  "failed",
]);

function readEvent(value: unknown): LiveSpeechEvent | null {
  if (typeof value !== "object" || value === null) return null;
  const record = value as Record<string, unknown>;
  if (typeof record.session !== "string" || record.session.length === 0) return null;
  if (record.kind === "ready" && typeof record.locale === "string") {
    return { kind: "ready", session: record.session, locale: record.locale };
  }
  if (record.kind === "partial" && typeof record.text === "string") {
    const epoch = typeof record.epoch === "number" && Number.isInteger(record.epoch) && record.epoch >= 0 ? record.epoch : 0;
    return { kind: "partial", session: record.session, text: record.text, epoch };
  }
  if (record.kind === "unavailable" && typeof record.reason === "string" && REASONS.has(record.reason)) {
    return { kind: "unavailable", session: record.session, reason: record.reason as LiveSpeechUnavailableReason };
  }
  return null;
}

export function createLiveSpeechBridge(channels: LiveSpeechChannels): LiveSpeechBridge {
  return {
    prewarm(language: string): void {
      ipcRenderer.send(channels.prewarm, language);
    },
    start(session: string, language: string): void {
      ipcRenderer.send(channels.start, session, language);
    },
    audio(session: string, pcm16: Uint8Array): void {
      ipcRenderer.send(channels.audio, session, pcm16);
    },
    confirm(session: string, endMs?: number, epoch?: number): void {
      ipcRenderer.send(channels.confirm, session, endMs, epoch);
    },
    reset(session: string, epoch?: number): void {
      ipcRenderer.send(channels.reset, session, epoch);
    },
    stop(session: string): void {
      ipcRenderer.send(channels.stop, session);
    },
    onEvent(listener: (event: LiveSpeechEvent) => void): () => void {
      const handler = (_event: IpcRendererEvent, value: unknown) => {
        const parsed = readEvent(value);
        if (parsed) listener(parsed);
      };
      ipcRenderer.on(channels.event, handler);
      return () => ipcRenderer.removeListener(channels.event, handler);
    },
  };
}
