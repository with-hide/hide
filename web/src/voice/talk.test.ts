// @vitest-environment jsdom
// Talk mode's controller (docs/ui-behavior/voice-input.md, Talk mode) over dictation's one session: a fake microphone,
// the window's events written down, and a stand-in system voice the test reads through, so a whole talk runs here.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mic = vi.hoisted(() => ({ opened: 0, closed: 0 }));
vi.mock("./microphone", async (actual) => {
  const real = await actual<typeof import("./microphone")>();
  return {
    ...real,
    microphoneSupported: () => true,
    openMicrophone: async () => {
      mic.opened += 1;
      return { finish: async () => undefined, close: () => void (mic.closed += 1) };
    },
  };
});

import { configureVoice, loseVoiceConnection, pressVoice, receiveVoiceFrame, releaseVoiceBox, useVoiceStore, type VoiceLink } from "./dictation";
import { configureSpeech, type SpeechHost } from "./speech";
import { endTalk, openTalkPort, startTalk, talkAnswered, talkPhase, useTalkStore } from "./talk";

type Sent = { kind: string; session?: string };
let sent: Sent[];
let posted: string[];
let taken: boolean;
let closePort: () => void;

function link(): VoiceLink {
  return {
    events: {
      voiceModelRead: () => (sent.push({ kind: "voice_model_read" }), true),
      voiceModelDownload: () => true,
      voiceModelDownloadCancel: () => undefined,
      voiceStart: (session) => (sent.push({ kind: "voice_start", session }), true),
      voiceStop: (session) => void sent.push({ kind: "voice_stop", session }),
      voiceCancel: (session) => void sent.push({ kind: "voice_cancel", session }),
    },
    sendAudio: () => undefined,
  };
}

/** A system voice the test reads through one sentence at a time. */
const voice = vi.hoisted(() => ({ queue: [] as SpeechSynthesisUtterance[], spoken: [] as string[], cancelled: 0, voices: [{ lang: "ko-KR", name: "Yuna" }] as SpeechSynthesisVoice[] }));
const host: SpeechHost = {
  speak: (one) => void voice.queue.push(one),
  cancel: () => {
    voice.cancelled += 1;
    const gone = voice.queue;
    voice.queue = [];
    for (const one of gone) one.onerror?.({ error: "interrupted" } as SpeechSynthesisErrorEvent);
  },
  getVoices: () => voice.voices,
  addEventListener: () => undefined,
  removeEventListener: () => undefined,
};
/** The voice starts the next sentence; `through` reads it to its end. */
function readOn(through = true): string | undefined {
  const one = through ? voice.queue.shift() : voice.queue[0];
  if (!one) return undefined;
  one.onstart?.({} as SpeechSynthesisEvent);
  voice.spoken.push(one.text);
  if (through) one.onend?.({} as SpeechSynthesisEvent);
  return one.text;
}

const ready = { type: "voice_model", payload: { state: "ready", percent: null, reason: null, size_bytes: 574_041_195 } };
const flush = () => new Promise((done) => setTimeout(done, 0));
const kinds = () => sent.map((one) => one.kind);
const session = () => useVoiceStore.getState().session;
const phase = () => {
  const talk = useTalkStore.getState().talk;
  return talk ? talkPhase(talk, session()) : null;
};
const phrase = (index: number, text: string) => receiveVoiceFrame({ type: "voice_phrase", payload: { session: session()!.id, index, text } });
const pause = () => receiveVoiceFrame({ type: "voice_utterance_end", payload: { session: session()!.id } });
const final = (capped = false) => receiveVoiceFrame({ type: "voice_final", payload: { session: session()!.id, text: "engine's own join", capped } });

/** Talk in the room's box, listening, its voices known. */
async function talking() {
  receiveVoiceFrame(ready);
  startTalk("room");
  await flush();
  await flush();
}

beforeEach(() => {
  sent = [];
  posted = [];
  taken = true;
  Object.assign(mic, { opened: 0, closed: 0 });
  Object.assign(voice, { queue: [], spoken: [], cancelled: 0, voices: [{ lang: "ko-KR", name: "Yuna" }] });
  configureVoice(link());
  configureSpeech({ host, utterance: (text) => ({ text, lang: "", voice: null }) as unknown as SpeechSynthesisUtterance });
  closePort = openTalkPort("room", async (text) => {
    posted.push(text);
    return taken;
  });
});

afterEach(() => {
  endTalk();
  closePort();
  configureVoice(null);
  configureSpeech({ host: null });
});

describe("talk mode", () => {
  it("listens, sends the words as the person stops, reads the answer and listens again", async () => {
    await talking();
    expect(kinds()).toEqual(["voice_start"]);
    expect(phase()).toBe("listening");
    phrase(0, "오늘 미션 어디까지 왔어");
    pause();
    expect(kinds()).toEqual(["voice_start", "voice_stop"]);
    expect(phase()).toBe("converting");
    final();
    // The person's words as heard, not the engine's join; the next turn listens on the same microphone.
    expect(posted).toEqual(["오늘 미션 어디까지 왔어"]);
    expect(kinds()).toEqual(["voice_start", "voice_stop", "voice_start"]);
    expect(sent[2]!.session).not.toBe(sent[0]!.session);
    expect(mic.opened).toBe(1);
    expect(phase()).toBe("answering");
    talkAnswered("room", { id: 9, text: "일곱 단계 중 일곱 단계 끝났어요. 설치까지 됐어요." });
    expect(phase()).toBe("reading");
    expect(useTalkStore.getState().talk?.reading).toBe(9);
    readOn();
    readOn();
    expect(voice.spoken).toEqual(["일곱 단계 중 일곱 단계 끝났어요.", "설치까지 됐어요."]);
    expect(phase()).toBe("listening");
  });

  it("drops the reading heard back and stops reading when the person speaks, keeping their words for the next turn", async () => {
    await talking();
    phrase(0, "PR 몇 개야");
    pause();
    final();
    talkAnswered("room", { id: 9, text: "세 개예요. 4130번이 제일 오래됐어요. 리뷰를 기다리고 있어요." });
    readOn(false);
    const before = voice.cancelled;
    // The voice heard back, as the engine writes it: dropped, the reading goes on.
    phrase(0, "세 개예요");
    expect(session()!.phrases).toEqual([]);
    expect(phase()).toBe("reading");
    expect(voice.cancelled).toBe(before);
    // The person: the reading stops and listening holds their words.
    phrase(1, "잠깐 그거 말고 미션 보여 줘");
    expect(voice.cancelled).toBe(before + 1);
    expect(phase()).toBe("listening");
    expect(session()!.phrases.filter(Boolean)).toEqual(["잠깐 그거 말고 미션 보여 줘"]);
    pause();
    final();
    expect(posted).toEqual(["PR 몇 개야", "잠깐 그거 말고 미션 보여 줘"]);
  });

  it("sends a turn spoken while the bot answers, and does not read an answer over the person speaking", async () => {
    await talking();
    phrase(0, "첫 질문");
    pause();
    final();
    expect(phase()).toBe("answering");
    // Spoken while the bot answers: it goes as the next message, as typed words would, and waits in the line there.
    phrase(0, "그리고 하나 더");
    expect(phase()).toBe("listening");
    // The first answer lands while they speak: shown, not read.
    talkAnswered("room", { id: 9, text: "첫 답이에요." });
    expect(voice.queue).toEqual([]);
    pause();
    final();
    expect(posted).toEqual(["첫 질문", "그리고 하나 더"]);
    expect(phase()).toBe("answering");
    talkAnswered("room", { id: 11, text: "둘째 답이에요." });
    expect(readOn()).toBe("둘째 답이에요.");
  });

  it("sends what was heard when the engine's two-minute cap ends a turn mid-utterance, then listens again", async () => {
    await talking();
    phrase(0, "아주 긴 이야기");
    final(true);
    expect(posted).toEqual(["아주 긴 이야기"]);
    expect(kinds()).toEqual(["voice_start", "voice_start"]);
    expect(phase()).toBe("answering");
  });

  it("goes back to listening when the core refuses a turn, and sends nothing for a pause with no words", async () => {
    await talking();
    taken = false;
    pause();
    expect(kinds()).toEqual(["voice_start"]);
    phrase(0, "보내지 마");
    pause();
    final();
    await flush();
    expect(posted).toEqual(["보내지 마"]);
    expect(phase()).toBe("listening");
  });

  it("without a voice (Linux without one) listens, sends, shows the answer and listens again", async () => {
    voice.voices = [];
    await talking();
    // The page waits up to `VOICES_WAIT_MS` for voices; none come.
    await vi.waitFor(() => expect(useTalkStore.getState().talk?.voice).toBe(false), { timeout: 3000 });
    phrase(0, "들려?");
    pause();
    final();
    talkAnswered("room", { id: 9, text: "들려요." });
    expect(voice.queue).toEqual([]);
    expect(phase()).toBe("listening");
  });

  it("turns a dictation the chord's first press started into the talk's first turn, on the same session", async () => {
    receiveVoiceFrame(ready);
    pressVoice("room");
    await flush();
    startTalk("room");
    await flush();
    expect(kinds()).toEqual(["voice_start"]);
    expect(session()?.mode).toBe("talk");
    expect(phase()).toBe("listening");
  });

  it.each([
    ["대화 끝 or esc", () => endTalk()],
    ["the box going", () => releaseVoiceBox("room")],
    ["the window hidden", () => {
      Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true });
      document.dispatchEvent(new Event("visibilitychange"));
      Object.defineProperty(document, "visibilityState", { value: "visible", configurable: true });
    }],
    ["the connection lost", () => loseVoiceConnection()],
  ])("ends the microphone, the engine's session and the reading on %s", async (_, leave) => {
    await talking();
    phrase(0, "질문");
    pause();
    final();
    talkAnswered("room", { id: 9, text: "답이에요." });
    readOn(false);
    const cancelled = voice.cancelled;
    leave();
    expect(useTalkStore.getState().talk).toBeNull();
    expect(session()).toBeNull();
    expect(mic.closed).toBe(1);
    expect(voice.cancelled).toBeGreaterThan(cancelled);
    // The connection's close cancels its session on the daemon itself; every other way out cancels it here.
    if (!kinds().includes("voice_cancel")) expect(_).toBe("the connection lost");
  });
});
