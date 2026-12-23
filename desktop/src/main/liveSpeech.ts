// Desktop host side of on-device live speech (macOS, docs/ui-behavior/voice-input.md):
// manages the single `hide-live-speech` Swift helper child through `spawn.ts`,
// feeds it the window's 16 kHz PCM16 dictation frames, and forwards live partial
// words back to the owning WebContents while Whisper confirms each phrase.
//
// Runs strictly on-device on macOS: outside macOS, or when the helper is missing,
// busy with another window, exits unexpectedly, lacks permission, or has no
// on-device model for the language, it reports `unavailable` and dictation
// continues with Whisper alone. Never logs spoken words.

import fs from "node:fs";
import path from "node:path";
import { ipcMain, type IpcMainEvent, type WebContents } from "electron";
import type { LiveSpeechEvent, LiveSpeechUnavailableReason } from "../../../web/src/host";
import type { LiveSpeechChannels } from "../channel";
import type { HostLog, LogFields } from "./log";
import { startStreamChild, type StreamChildHandle, type StreamChildHandlers } from "./spawn";

export const LIVE_SPEECH_HELPER = "hide-live-speech";
/** Maximum length of a session id or language tag accepted over IPC. */
const MAX_FIELD = 64;
/** Maximum PCM16 audio chunk size accepted over IPC (matches the helper's 64 KiB cap). */
export const MAX_AUDIO_BYTES = 65_536;
/**
 * Upper bound on bytes buffered in the helper's stdin pipe before dropping
 * incoming PCM16 audio frames (~4 s of 16 kHz mono PCM16). Control commands
 * (`start`, `confirm`, `reset`, `stop`, `quit`) are never dropped.
 */
export const MAX_PENDING_AUDIO_BYTES = 131_072;

const KIND_COMMAND = 1;
const KIND_AUDIO = 2;

const REASONS: ReadonlySet<string> = new Set([
  "permission_denied",
  "permission_not_determined",
  "no_on_device_model",
  "busy",
  "unsupported",
  "failed",
]);

/** Encodes one length-prefixed stdin frame for `hide-live-speech`. */
export function encodeCommandFrame(command: Record<string, unknown>): Buffer {
  const payload = Buffer.from(JSON.stringify(command), "utf8");
  const head = Buffer.allocUnsafe(5);
  head[0] = KIND_COMMAND;
  head.writeUInt32BE(payload.length, 1);
  return Buffer.concat([head, payload]);
}

/** Encodes one length-prefixed raw PCM16LE audio frame for `hide-live-speech`. */
export function encodeAudioFrame(pcm16: Uint8Array): Buffer {
  const head = Buffer.allocUnsafe(5);
  head[0] = KIND_AUDIO;
  head.writeUInt32BE(pcm16.byteLength, 1);
  return Buffer.concat([head, Buffer.from(pcm16.buffer, pcm16.byteOffset, pcm16.byteLength)]);
}

/** Parses one JSON line emitted by `hide-live-speech` into a `LiveSpeechEvent`, or null. */
export function parseHelperLine(line: string): LiveSpeechEvent | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(line);
  } catch {
    return null;
  }
  if (typeof parsed !== "object" || parsed === null) return null;
  const record = parsed as Record<string, unknown>;
  if (typeof record.session !== "string" || record.session.length === 0) return null;
  if (record.event === "ready" && typeof record.locale === "string") {
    return { kind: "ready", session: record.session, locale: record.locale };
  }
  if (record.event === "partial" && typeof record.text === "string") {
    const epoch = typeof record.epoch === "number" && Number.isInteger(record.epoch) && record.epoch >= 0 ? record.epoch : 0;
    return { kind: "partial", session: record.session, text: record.text, epoch };
  }
  if (record.event === "unavailable" && typeof record.reason === "string" && REASONS.has(record.reason)) {
    return { kind: "unavailable", session: record.session, reason: record.reason as LiveSpeechUnavailableReason };
  }
  return null;
}

/** Where the helper executable sits: Contents/MacOS when packaged, desktop/dist when unpackaged. */
export function locateLiveSpeechHelper({ packaged, executableDir, distDir, exists = (file) => fs.existsSync(file) }: { packaged: boolean; executableDir: string; distDir: string; exists?: (file: string) => boolean }): string | null {
  const candidate = packaged ? path.join(executableDir, LIVE_SPEECH_HELPER) : path.join(distDir, LIVE_SPEECH_HELPER);
  return exists(candidate) ? candidate : null;
}

export type LiveSpeechSender = {
  /** Sends one event back to the page that owns the active session. */
  send(event: LiveSpeechEvent): void;
  /** Unique token identifying the owning WebContents, for cleanup on destroy/navigation/crash. */
  ownerKey: unknown;
};

export type LiveSpeechHostDeps = {
  platform: NodeJS.Platform;
  /** Absolute path to the helper executable, or null when missing. */
  helperPath: string | null;
  /** True under `--hide-show-inactive` (e2e): never trigger a macOS TCC permission dialog. */
  noPrompt: boolean;
  log: Pick<HostLog, "event">;
  spawn?: (file: string, args: readonly string[], handlers: StreamChildHandlers) => StreamChildHandle;
};

type ActiveSession = {
  id: string;
  sender: LiveSpeechSender;
};

export class LiveSpeechHost {
  private readonly spawnChild: (file: string, args: readonly string[], handlers: StreamChildHandlers) => StreamChildHandle;
  private child: StreamChildHandle | null = null;
  private active: ActiveSession | null = null;
  private prewarmedLanguage: string | null = null;
  private stopped = false;

  constructor(private readonly deps: LiveSpeechHostDeps) {
    this.spawnChild = deps.spawn ?? ((file, args, handlers) => startStreamChild(file, args, handlers));
  }

  /**
   * Starts the helper and warms the authorized on-device recognizer when a
   * voice-capable box takes focus on macOS (never at app start, never triggers
   * a TCC dialog, and never disturbs an active session).
   */
  prewarm(language: unknown): void {
    if (this.stopped || this.deps.platform !== "darwin" || !this.deps.helperPath || !validField(language)) return;
    if (this.active) return;
    if (this.child && this.prewarmedLanguage === language) return;
    const helper = this.ensureChild();
    if (!helper) return;
    if (helper.write(encodeCommandFrame({ op: "prewarm", language }))) {
      this.prewarmedLanguage = language;
    }
  }

  start(sender: LiveSpeechSender, session: unknown, language: unknown): void {
    if (this.stopped || !validField(session) || !validField(language)) return;
    if (this.deps.platform !== "darwin") {
      sender.send({ kind: "unavailable", session, reason: "unsupported" });
      return;
    }
    if (!this.deps.helperPath) {
      this.log("live_speech.unavailable", { reason: "helper_missing" });
      sender.send({ kind: "unavailable", session, reason: "unsupported" });
      return;
    }
    // Never let a second window hijack an active session (e.g. pressing 🎤 in Hide & Peek while the main window dictates).
    if (this.active && this.active.sender.ownerKey !== sender.ownerKey) {
      this.log("live_speech.unavailable", { reason: "busy" });
      sender.send({ kind: "unavailable", session, reason: "busy" });
      return;
    }
    this.active = { id: session, sender };
    const helper = this.ensureChild();
    if (!helper) {
      this.active = null;
      sender.send({ kind: "unavailable", session, reason: "failed" });
      return;
    }
    const ok = helper.write(encodeCommandFrame({ op: "start", session, language, noPrompt: this.deps.noPrompt }));
    if (!ok) {
      this.active = null;
      sender.send({ kind: "unavailable", session, reason: "failed" });
    }
  }

  audio(ownerKey: unknown, session: unknown, pcm16: unknown): void {
    if (!this.owns(ownerKey, session) || !this.child) return;
    if (!(pcm16 instanceof Uint8Array)) return;
    if (pcm16.byteLength === 0 || pcm16.byteLength > MAX_AUDIO_BYTES || pcm16.byteLength % 2 !== 0) return;
    if (this.child.writableLength() > MAX_PENDING_AUDIO_BYTES) return;
    this.child.write(encodeAudioFrame(pcm16));
  }

  confirm(ownerKey: unknown, session: unknown, endMs: unknown, epoch?: unknown): void {
    if (!this.owns(ownerKey, session) || !this.child) return;
    const cmd: Record<string, unknown> = { op: "confirm", session };
    if (typeof endMs === "number" && Number.isFinite(endMs) && endMs >= 0) cmd.endMs = Math.round(endMs);
    if (validEpoch(epoch)) cmd.epoch = epoch;
    this.child.write(encodeCommandFrame(cmd));
  }

  reset(ownerKey: unknown, session: unknown, epoch?: unknown): void {
    if (!this.owns(ownerKey, session) || !this.child) return;
    const cmd: Record<string, unknown> = { op: "reset", session };
    if (validEpoch(epoch)) cmd.epoch = epoch;
    this.child.write(encodeCommandFrame(cmd));
  }

  stopSession(ownerKey: unknown, session: unknown): void {
    if (!this.owns(ownerKey, session)) return;
    const id = this.active!.id;
    this.active = null;
    this.child?.write(encodeCommandFrame({ op: "stop", session: id }));
  }

  /** Called when a surface's WebContents is destroyed, navigates away, or its renderer crashes. */
  ownerGone(ownerKey: unknown): void {
    const active = this.active;
    if (!active || active.sender.ownerKey !== ownerKey) return;
    const id = active.id;
    this.active = null;
    this.child?.write(encodeCommandFrame({ op: "stop", session: id }));
  }

  /** Ends the helper process cleanly on app quit. */
  stop(): void {
    this.stopped = true;
    this.active = null;
    this.prewarmedLanguage = null;
    const current = this.child;
    this.child = null;
    if (!current) return;
    current.write(encodeCommandFrame({ op: "quit" }));
    current.end();
    current.kill();
  }

  private owns(ownerKey: unknown, session: unknown): session is string {
    return typeof session === "string" && this.active !== null && this.active.id === session && this.active.sender.ownerKey === ownerKey;
  }

  private ensureChild(): StreamChildHandle | null {
    if (this.child) return this.child;
    if (!this.deps.helperPath) return null;
    const handle = this.spawnChild(this.deps.helperPath, [], {
      onLine: (line) => this.handleLine(line),
      onStderr: (text) => {
        // Helper logs error domains/codes only (never spoken words); record trimmed first line.
        const detail = text.trim().slice(0, 200);
        if (detail) this.log("live_speech.helper_stderr", { detail });
      },
      onExit: (code, signal, spawnError) => {
        if (this.child === handle) {
          this.child = null;
          this.prewarmedLanguage = null;
        }
        if (!this.stopped) this.log("live_speech.helper_exited", { code, signal, ...(spawnError ? { detail: spawnError } : {}) });
        const stranded = this.active;
        this.active = null;
        if (stranded && !this.stopped) {
          stranded.sender.send({ kind: "unavailable", session: stranded.id, reason: "failed" });
        }
      },
    });
    this.child = handle;
    return handle;
  }

  private handleLine(line: string): void {
    const event = parseHelperLine(line);
    if (!event) return;
    const current = this.active;
    if (!current || current.id !== event.session) return;
    if (event.kind === "ready") {
      this.log("live_speech.ready", { locale: event.locale });
    } else if (event.kind === "unavailable") {
      this.log("live_speech.unavailable", { reason: event.reason });
      this.active = null;
    }
    current.sender.send(event);
  }

  private log(name: string, fields: LogFields): void {
    this.deps.log.event(name, fields);
  }
}

function validField(value: unknown): value is string {
  return typeof value === "string" && value.length > 0 && value.length <= MAX_FIELD;
}

function validEpoch(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= 0;
}

/**
 * Binds one desktop web surface's live-speech IPC channels (`hide`, `hide-ask`,
 * or `hide-remote`) to `host`, verifying every message through `accept`.
 */
export function bindLiveSpeechChannels(
  channels: LiveSpeechChannels,
  accept: (event: IpcMainEvent) => WebContents | null,
  host: LiveSpeechHost,
): void {
  const watched = new WeakSet<WebContents>();
  const watch = (contents: WebContents) => {
    if (watched.has(contents)) return;
    watched.add(contents);
    contents.once("destroyed", () => host.ownerGone(contents));
    contents.on("render-process-gone", () => host.ownerGone(contents));
    contents.on("did-start-navigation", (details) => {
      if (details.isMainFrame && !details.isSameDocument) host.ownerGone(contents);
    });
  };
  ipcMain.on(channels.prewarm, (event: IpcMainEvent, language: unknown) => {
    const contents = accept(event);
    if (contents) host.prewarm(language);
  });
  ipcMain.on(channels.start, (event: IpcMainEvent, session: unknown, language: unknown) => {
    const contents = accept(event);
    if (!contents) return;
    watch(contents);
    host.start(
      {
        ownerKey: contents,
        send: (payload) => {
          if (!contents.isDestroyed()) contents.send(channels.event, payload);
        },
      },
      session,
      language,
    );
  });
  ipcMain.on(channels.audio, (event: IpcMainEvent, session: unknown, pcm16: unknown) => {
    const contents = accept(event);
    if (contents) host.audio(contents, session, pcm16);
  });
  ipcMain.on(channels.confirm, (event: IpcMainEvent, session: unknown, endMs: unknown, epoch: unknown) => {
    const contents = accept(event);
    if (contents) host.confirm(contents, session, endMs, epoch);
  });
  ipcMain.on(channels.reset, (event: IpcMainEvent, session: unknown, epoch: unknown) => {
    const contents = accept(event);
    if (contents) host.reset(contents, session, epoch);
  });
  ipcMain.on(channels.stop, (event: IpcMainEvent, session: unknown) => {
    const contents = accept(event);
    if (contents) host.stopSession(contents, session);
  });
}
