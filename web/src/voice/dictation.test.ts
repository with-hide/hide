// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// The microphone is the window's, which a test has none of: a fake one that the test feeds and whose end it sees.
const mic = vi.hoisted(() => ({
  open: null as null | ((frame: Int16Array, level: number) => void),
  refuse: null as null | string,
  finished: 0,
  closed: 0,
}));
vi.mock("./microphone", async (actual) => {
  const real = await actual<typeof import("./microphone")>();
  return {
    ...real,
    microphoneSupported: () => true,
    openMicrophone: async (onFrame: (frame: Int16Array, level: number) => void) => {
      if (mic.refuse) throw new real.MicrophoneError(real.refusalOf(new DOMException("no", mic.refuse)), mic.refuse);
      mic.open = onFrame;
      return {
        finish: async () => {
          mic.finished += 1;
          // The audio thread's part frame reaches the page before the stop.
          onFrame(Int16Array.of(7), 0.1);
          mic.closed += 1;
        },
        close: () => {
          mic.closed += 1;
        },
      };
    },
  };
});

import { cancelVoice, configureVoice, loseVoiceConnection, pressVoice, receiveVoiceFrame, releaseVoiceBox, stopVoice, useVoiceStore, type VoiceLink } from "./dictation";

type Sent = { kind: string; session?: string } | { audio: string };

function link(sent: Sent[]): VoiceLink {
  return {
    events: {
      voiceModelRead: () => (sent.push({ kind: "voice_model_read" }), true),
      voiceModelDownload: () => (sent.push({ kind: "voice_model_download" }), true),
      voiceModelDownloadCancel: () => void sent.push({ kind: "voice_model_download_cancel" }),
      voiceStart: (session) => (sent.push({ kind: "voice_start", session }), true),
      voiceStop: (session) => void sent.push({ kind: "voice_stop", session }),
      voiceCancel: (session) => void sent.push({ kind: "voice_cancel", session }),
    },
    sendAudio: (bytes) => {
      const length = new DataView(bytes.buffer).getUint32(0, false);
      sent.push({ audio: JSON.parse(new TextDecoder().decode(bytes.subarray(4, 4 + length))).session });
    },
  };
}

const ready = { type: "voice_model", payload: { state: "ready", percent: null, reason: null, size_bytes: 574_041_195 } };
const flush = () => new Promise((done) => setTimeout(done, 0));
const kinds = (sent: Sent[]) => sent.map((one) => ("kind" in one ? one.kind : "audio"));

let sent: Sent[];

beforeEach(() => {
  sent = [];
  Object.assign(mic, { open: null, refuse: null, finished: 0, closed: 0 });
  configureVoice(link(sent));
});

afterEach(() => {
  configureVoice(null);
});

describe("dictation in a message box", () => {
  it("asks for the model first, and a press before it is there says how to get it in that box", () => {
    pressVoice("room");
    expect(kinds(sent)).toEqual(["voice_model_read"]);
    receiveVoiceFrame({ type: "voice_model", payload: { state: "missing", percent: null, reason: null, size_bytes: 574_041_195 } });
    expect(useVoiceStore.getState().line).toEqual({ box: "room", kind: "model" });
    expect(useVoiceStore.getState().session).toBeNull();
    // Its progress keeps the line; ready ends it.
    receiveVoiceFrame({ type: "voice_model", payload: { state: "downloading", percent: 42, reason: null, size_bytes: 574_041_195 } });
    expect(useVoiceStore.getState().line).toEqual({ box: "room", kind: "model" });
    receiveVoiceFrame(ready);
    expect(useVoiceStore.getState().line).toBeNull();
  });

  it("listens, shows each phrase, and on stop sends the last part, then the stop, and leaves the words for its box alone", async () => {
    receiveVoiceFrame(ready);
    pressVoice("room");
    await flush();
    const session = useVoiceStore.getState().session!;
    expect(session).toMatchObject({ box: "room", phase: "listening" });
    mic.open!(Int16Array.of(1, 2), 0.2);
    receiveVoiceFrame({ type: "voice_phrase", payload: { session: session.id, index: 0, text: "어제 머지된 PR 중에" } });
    expect(useVoiceStore.getState().session?.phrases).toEqual(["어제 머지된 PR 중에"]);
    // 🎤 again, or its chord, in any box ends it: the words still go to the box that listened.
    pressVoice("thread:4");
    await flush();
    expect(kinds(sent)).toEqual(["voice_start", "audio", "audio", "voice_stop"]);
    expect(useVoiceStore.getState().session?.phase).toBe("finishing");
    receiveVoiceFrame({ type: "voice_final", payload: { session: session.id, text: "어제 머지된 PR 중에 정리해 줘", capped: false } });
    expect(useVoiceStore.getState().filled).toMatchObject({ box: "room", text: "어제 머지된 PR 중에 정리해 줘" });
    expect(useVoiceStore.getState().session).toBeNull();
    expect(mic.finished).toBe(1);
  });

  it("cancels with nothing inserted, and drops audio that comes after", async () => {
    receiveVoiceFrame(ready);
    pressVoice("ask");
    await flush();
    const id = useVoiceStore.getState().session!.id;
    cancelVoice();
    mic.open!(Int16Array.of(3), 0);
    expect(kinds(sent)).toEqual(["voice_start", "voice_cancel"]);
    expect(sent[1]).toEqual({ kind: "voice_cancel", session: id });
    expect(mic.closed).toBe(1);
    expect(useVoiceStore.getState().filled).toBeNull();
  });

  it("says the microphone was refused under the box, and ends the session it started", async () => {
    receiveVoiceFrame(ready);
    mic.refuse = "NotAllowedError";
    pressVoice("room");
    await flush();
    expect(kinds(sent)).toEqual(["voice_start", "voice_cancel"]);
    expect(useVoiceStore.getState().line).toEqual({ box: "room", kind: "mic_denied" });
    mic.refuse = "NotFoundError";
    pressVoice("room");
    await flush();
    expect(useVoiceStore.getState().line).toEqual({ box: "room", kind: "mic_missing" });
  });

  it("words the engine's refusals the person can act on, and keeps the rest in the log", async () => {
    receiveVoiceFrame(ready);
    for (const [reason, line] of [["busy", "busy"], ["cpu_unsupported", "cpu_unsupported"], ["transcribe_failed", null]] as const) {
      pressVoice("room");
      await flush();
      const id = useVoiceStore.getState().session!.id;
      receiveVoiceFrame({ type: "voice_error", payload: { session: id, reason } });
      expect(useVoiceStore.getState().session, reason).toBeNull();
      expect(useVoiceStore.getState().line, reason).toEqual(line ? { box: "room", kind: line } : null);
    }
  });

  it("says when the two-minute cap ended it, with what was heard", async () => {
    receiveVoiceFrame(ready);
    pressVoice("room");
    await flush();
    const id = useVoiceStore.getState().session!.id;
    receiveVoiceFrame({ type: "voice_final", payload: { session: id, text: "긴 말", capped: true } });
    expect(useVoiceStore.getState().line).toEqual({ box: "room", kind: "capped" });
    expect(useVoiceStore.getState().filled?.text).toBe("긴 말");
    expect(mic.closed).toBe(1);
  });

  it("ends the microphone when its box goes or the connection is lost, and asks for the model again on the next", async () => {
    receiveVoiceFrame(ready);
    pressVoice("room");
    await flush();
    releaseVoiceBox("room");
    expect(kinds(sent)).toEqual(["voice_start", "voice_cancel"]);
    expect(mic.closed).toBe(1);
    pressVoice("room");
    await flush();
    loseVoiceConnection();
    expect(mic.closed).toBe(2);
    expect(useVoiceStore.getState().session).toBeNull();
    expect(useVoiceStore.getState().model).toBeNull();
  });

  it("a stop while the microphone is still opening cancels", async () => {
    receiveVoiceFrame(ready);
    pressVoice("room");
    stopVoice();
    await flush();
    expect(kinds(sent)).toEqual(["voice_start", "voice_cancel"]);
    // The microphone that opened after is ended at once.
    expect(mic.closed).toBe(1);
  });
});

describe("the engine's later answers (whisper round 1)", () => {
  it("starts listening while the model loads for the first session, which counts as present", async () => {
    receiveVoiceFrame({ type: "voice_model", payload: { state: "loading", percent: null, reason: null, size_bytes: 574_041_195 } });
    pressVoice("room");
    await flush();
    expect(useVoiceStore.getState().session?.phase).toBe("listening");
    expect(useVoiceStore.getState().line).toBeNull();
  });

  it("says the microphone went silent when the engine heard no sound for a while", async () => {
    receiveVoiceFrame(ready);
    pressVoice("room");
    await flush();
    const id = useVoiceStore.getState().session!.id;
    receiveVoiceFrame({ type: "voice_error", payload: { session: id, reason: "audio_stalled" } });
    expect(useVoiceStore.getState().session).toBeNull();
    expect(useVoiceStore.getState().line).toEqual({ box: "room", kind: "stalled" });
    expect(mic.closed).toBe(1);
  });

  it("puts a processor the engine refuses on the line of the box whose press asked for the model", () => {
    pressVoice("ask");
    receiveVoiceFrame({ type: "voice_error", payload: { session: null, reason: "cpu_unsupported" } });
    expect(useVoiceStore.getState().line).toEqual({ box: "ask", kind: "cpu_unsupported" });
    expect(kinds(sent)).toEqual(["voice_model_read"]);
  });
});
