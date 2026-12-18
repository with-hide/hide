// The window's microphone for dictation: the system's input with its echo and noise taken out, turned into 16 kHz
// PCM16 frames on the audio thread (`pcm16.worklet.ts`). Whoever opens it owns it and ends it: `close` stops the
// device and the audio graph at once, `finish` first hands over the part frame the thread still holds.

import workletUrl from "./pcm16.worklet.ts?worker&url";

/** Why the microphone could not be opened, as the line under the box words it; `other` goes to the log only. */
export type MicrophoneRefusal = "denied" | "missing" | "other";

export class MicrophoneError extends Error {
  constructor(readonly refusal: MicrophoneRefusal, cause: string) {
    super(`microphone not opened: ${refusal} (${cause})`);
  }
}

export type Microphone = {
  /** Hands over the part frame the audio thread holds, then ends everything; the last frame reaches `onFrame` first. */
  finish(): Promise<void>;
  /** Ends the device and the graph now; what was not yet handed over is dropped. Safe to call again. */
  close(): void;
};

/** How long `finish` waits for the audio thread's last frame before it ends anyway. */
const FLUSH_WAIT_MS = 500;

/** Whether this page can record at all: a secure page with the media and worklet interfaces. */
export function microphoneSupported(): boolean {
  return typeof window !== "undefined" && window.isSecureContext && typeof navigator.mediaDevices?.getUserMedia === "function" && typeof AudioWorkletNode === "function";
}

/**
 * The refusal a `getUserMedia` failure stands for: the operator's or the system's no, or no input device to read.
 * Windows refuses an app its privacy settings keep out as a device it cannot read; elsewhere that is a device fault.
 */
export function refusalOf(error: unknown, windows = /win/i.test(typeof navigator === "undefined" ? "" : navigator.platform)): MicrophoneRefusal {
  const name = error instanceof DOMException || error instanceof Error ? error.name : "";
  if (name === "NotAllowedError" || name === "SecurityError") return "denied";
  if (name === "NotReadableError") return windows ? "denied" : "missing";
  if (name === "NotFoundError" || name === "OverconstrainedError") return "missing";
  return "other";
}

/**
 * Opens the microphone; each 16 kHz frame reaches `onFrame` with its loudness, and `onEnded` hears, once, a device
 * that went away (unplugged) or an audio thread that failed. Throws `MicrophoneError`.
 */
export async function openMicrophone(onFrame: (frame: Int16Array, level: number) => void, onEnded: (why: string) => void = () => undefined): Promise<Microphone> {
  let stream: MediaStream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1 } });
  } catch (error) {
    throw new MicrophoneError(refusalOf(error), error instanceof Error ? error.name : String(error));
  }
  const context = new AudioContext();
  let closed = false;
  let flushed: (() => void) | null = null;
  const close = () => {
    if (closed) return;
    closed = true;
    for (const track of stream.getTracks()) track.stop();
    void context.close().catch(() => undefined);
    flushed?.();
  };
  try {
    await context.audioWorklet.addModule(workletUrl);
    const source = context.createMediaStreamSource(stream);
    const node = new AudioWorkletNode(context, "hide-pcm16", { numberOfInputs: 1, numberOfOutputs: 1, channelCount: 1, channelCountMode: "explicit" });
    node.onprocessorerror = () => {
      if (closed) return;
      close();
      onEnded("the audio thread failed");
    };
    for (const track of stream.getAudioTracks()) {
      track.addEventListener("ended", () => {
        if (closed) return;
        close();
        onEnded("the device went away");
      });
    }
    node.port.onmessage = (event: MessageEvent<{ frame?: Int16Array; level?: number; flushed?: boolean }>) => {
      if (event.data.flushed) {
        flushed?.();
        return;
      }
      if (!closed && event.data.frame) onFrame(event.data.frame, event.data.level ?? 0);
    };
    // A node is drawn only while something pulls on it: it feeds the output through a silent gain.
    const silent = context.createGain();
    silent.gain.value = 0;
    source.connect(node);
    node.connect(silent);
    silent.connect(context.destination);
    if (context.state === "suspended") await context.resume();
    return {
      close,
      finish: () => {
        if (closed) return Promise.resolve();
        return new Promise<void>((done) => {
          const timer = window.setTimeout(() => close(), FLUSH_WAIT_MS);
          flushed = () => {
            flushed = null;
            window.clearTimeout(timer);
            close();
            done();
          };
          node.port.postMessage("flush");
        });
      },
    };
  } catch (error) {
    close();
    throw new MicrophoneError("other", error instanceof Error ? error.message : String(error));
  }
}
