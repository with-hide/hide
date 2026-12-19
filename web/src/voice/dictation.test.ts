// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// The microphone is the window's, which a test has none of: a fake one that the test feeds and whose end it sees.
const mic = vi.hoisted(() => ({
  open: null as null | ((frame: Int16Array, level: number) => void),
  ended: null as null | ((why: string) => void),
  refuse: null as null | string,
  /** The device goes away while the microphone is still opening. */
  endEarly: false,
  finished: 0,
  closed: 0,
}));
vi.mock("./microphone", async (actual) => {
  const real = await actual<typeof import("./microphone")>();
  return {
    ...real,
    microphoneSupported: () => true,
    openMicrophone: async (onFrame: (frame: Int16Array, level: number) => void, onEnded: (why: string) => void) => {
      if (mic.refuse) throw new real.MicrophoneError(real.refusalOf(new DOMException("no", mic.refuse)), mic.refuse);
      mic.open = onFrame;
      mic.ended = onEnded;
      if (mic.endEarly) onEnded("the device went away");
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

import { useShellStore } from "../store";
import { cancelVoice, configureVoice, FINAL_WAIT_MS, loseVoiceConnection, MODEL_WAIT_MS, pressVoice, readVoiceModel, receiveVoiceFrame, releaseVoiceBox, stopVoice, useVoiceStore, type VoiceLink } from "./dictation";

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
  Object.assign(mic, { open: null, ended: null, refuse: null, endEarly: false, finished: 0, closed: 0 });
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

  it("says the microphone was refused under the box, and starts no session on the engine", async () => {
    receiveVoiceFrame(ready);
    mic.refuse = "NotAllowedError";
    pressVoice("room");
    await flush();
    // The microphone opens before the engine's session: a refusal starts nothing there.
    expect(kinds(sent)).toEqual([]);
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
    expect(kinds(sent)).toEqual([]);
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

it("asks where the model stands once the link comes, when a box asked before the window had one", () => {
  configureVoice(null);
  useVoiceStore.setState({ model: null });
  readVoiceModel();
  expect(sent).toEqual([]);
  configureVoice(link(sent));
  expect(kinds(sent)).toEqual(["voice_model_read"]);
});

describe("every way a dictation can stall (review round 1)", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("keeps no wait for a press whose model read the closed socket dropped, so a later connection starts nothing", async () => {
    const dropped = link(sent);
    configureVoice({ ...dropped, events: { ...dropped.events, voiceModelRead: () => false } });
    useVoiceStore.setState({ model: null });
    pressVoice("room");
    configureVoice(link(sent));
    receiveVoiceFrame(ready);
    await flush();
    expect(useVoiceStore.getState().session).toBeNull();
    expect(mic.open).toBeNull();
  });

  it("drops a press's wait when the model's state never comes", async () => {
    vi.useFakeTimers();
    useVoiceStore.setState({ model: null });
    pressVoice("room");
    vi.advanceTimersByTime(MODEL_WAIT_MS + 1);
    receiveVoiceFrame(ready);
    await vi.runAllTimersAsync();
    expect(useVoiceStore.getState().session).toBeNull();
  });

  it("opens the microphone before the engine's session, so a consent prompt holds nothing on the engine", async () => {
    receiveVoiceFrame(ready);
    pressVoice("room");
    expect(kinds(sent)).toEqual([]);
    await flush();
    expect(kinds(sent)).toEqual(["voice_start"]);
  });

  it("gives up on a final that does not come: the engine's session is cancelled and the box says so", async () => {
    receiveVoiceFrame(ready);
    pressVoice("room");
    await flush();
    vi.useFakeTimers();
    stopVoice();
    await vi.advanceTimersByTimeAsync(FINAL_WAIT_MS - 1);
    expect(useVoiceStore.getState().session?.phase).toBe("finishing");
    await vi.advanceTimersByTimeAsync(2);
    expect(kinds(sent)).toEqual(["voice_start", "audio", "voice_stop", "voice_cancel"]);
    expect(useVoiceStore.getState().session).toBeNull();
    expect(useVoiceStore.getState().line).toEqual({ box: "room", kind: "unfinished" });
  });

  it("waits again at each phrase the engine sends after the stop, and gives up only after a whole wait with none", async () => {
    receiveVoiceFrame(ready);
    pressVoice("room");
    await flush();
    const id = useVoiceStore.getState().session!.id;
    vi.useFakeTimers();
    stopVoice();
    await vi.advanceTimersByTimeAsync(FINAL_WAIT_MS - 10);
    receiveVoiceFrame({ type: "voice_phrase", payload: { session: id, index: 0, text: "밀린 말" } });
    await vi.advanceTimersByTimeAsync(FINAL_WAIT_MS - 10);
    expect(useVoiceStore.getState().session?.phase).toBe("finishing");
    await vi.advanceTimersByTimeAsync(20);
    expect(useVoiceStore.getState().line).toEqual({ box: "room", kind: "unfinished" });
  });

  it("counts the final's wait only once the model loaded for the first session", async () => {
    receiveVoiceFrame({ type: "voice_model", payload: { state: "loading", percent: null, reason: null, size_bytes: 1 } });
    pressVoice("room");
    await flush();
    vi.useFakeTimers();
    stopVoice();
    await vi.advanceTimersByTimeAsync(FINAL_WAIT_MS * 2);
    expect(useVoiceStore.getState().session?.phase).toBe("finishing");
    receiveVoiceFrame(ready);
    await vi.advanceTimersByTimeAsync(FINAL_WAIT_MS + 1);
    expect(useVoiceStore.getState().line).toEqual({ box: "room", kind: "unfinished" });
  });

  it("ends the session and says no microphone was found when the device goes away", async () => {
    receiveVoiceFrame(ready);
    pressVoice("room");
    await flush();
    mic.ended!("the device went away");
    expect(kinds(sent)).toEqual(["voice_start", "voice_cancel"]);
    expect(useVoiceStore.getState().line).toEqual({ box: "room", kind: "mic_missing" });
  });
});

it("stops a dictation when its window is hidden and fills what was heard, unsent", async () => {
  receiveVoiceFrame(ready);
  pressVoice("ask");
  await flush();
  const id = useVoiceStore.getState().session!.id;
  Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true });
  document.dispatchEvent(new Event("visibilitychange"));
  await flush();
  Object.defineProperty(document, "visibilityState", { value: "visible", configurable: true });
  // The last part frame goes out before the stop, as on any stop.
  expect(kinds(sent)).toEqual(["voice_start", "audio", "voice_stop"]);
  receiveVoiceFrame({ type: "voice_final", payload: { session: id, text: "들은 말", capped: false } });
  expect(useVoiceStore.getState().filled).toMatchObject({ box: "ask", text: "들은 말" });
});

it("says the device line for a microphone that would not open for another reason, and cancels nothing it never started", async () => {
  receiveVoiceFrame(ready);
  mic.refuse = "AbortError";
  pressVoice("room");
  await flush();
  expect(useVoiceStore.getState().line).toEqual({ box: "room", kind: "mic_missing" });
  mic.refuse = null;
  mic.endEarly = true;
  pressVoice("room");
  await flush();
  expect(kinds(sent)).toEqual([]);
  expect(useVoiceStore.getState().line).toEqual({ box: "room", kind: "mic_missing" });
});

it("logs phrase-end-to-shown and stop-to-filled latencies without logging spoken words", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  const notes: string[] = [];
  const before = useShellStore.getState().noteDiagnostic;
  useShellStore.setState({ noteDiagnostic: (message: string) => void notes.push(message) });
  try {
    vi.setSystemTime(10_000);
    receiveVoiceFrame(ready);
    pressVoice("room");
    await flush();
    const id = useVoiceStore.getState().session!.id;
    // First 100 ms frame captured at t=10_000 -> audio started at t=9_900.
    mic.open!(new Int16Array(1600), 0.2);
    // Phrase audio ended at 1_200 ms -> t=11_100; arrives at t=11_420 (320 ms lag).
    vi.setSystemTime(11_420);
    receiveVoiceFrame({ type: "voice_phrase", payload: { session: id, index: 0, text: "비밀 문장", start_ms: 0, end_ms: 1200 } });
    // User stops at t=12_000, final arrives at t=12_180 (180 ms after stop).
    vi.setSystemTime(12_000);
    stopVoice();
    await flush();
    vi.setSystemTime(12_180);
    receiveVoiceFrame({ type: "voice_final", payload: { session: id, text: "비밀 문장", capped: false } });
    expect(notes).toContain("voice: phrase 0 shown 320 ms after phrase end");
    expect(notes).toContain("voice: filled in 180 ms after stop");
    expect(notes.join("\n")).not.toContain("비밀");
  } finally {
    useShellStore.setState({ noteDiagnostic: before });
    vi.useRealTimers();
  }
});
