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

import { act } from "react";
import { createRoot } from "react-dom/client";
import type { DeskItem } from "../snapshot";
import { useShellStore } from "../store";
import { configureVoice, hideVoice, loseVoiceConnection, pressVoice, receiveVoiceFrame, releaseVoiceBox, useVoiceStore, type VoiceLink } from "./dictation";
import { configureSpeech, VOICES_WAIT_MS, type SpeechHost } from "./speech";
import { echoGrace, endTalk, HOLD_RETRY_MS, openTalkPort, startTalk, talkAnswered, talkBusy, talkPhase, useTalkAnswers, useTalkStore } from "./talk";

type Sent = { kind: string; session?: string };
let sent: Sent[];
let posted: string[];
/** What the box answers a turn with, the core's say on whether the conversation answers (`busy`). */
let answer: "taken" | "refused" | "later";
let busy: boolean;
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
/** Lets the page's pending work run, on fake timers too. */
const flush = () => (vi.isFakeTimers() ? vi.advanceTimersByTimeAsync(1) : new Promise((done) => setTimeout(done, 0)));
const kinds = () => sent.map((one) => one.kind);
const session = () => useVoiceStore.getState().session;
const phase = () => {
  const talk = useTalkStore.getState().talk;
  return talk ? talkPhase(talk, session(), busy) : null;
};
const phrase = (index: number, text: string) => receiveVoiceFrame({ type: "voice_phrase", payload: { session: session()!.id, index, text } });
const pause = () => receiveVoiceFrame({ type: "voice_utterance_end", payload: { session: session()!.id } });
/** The engine's final for the turn, and the box's answer to the turn it sent. */
const final = async (capped = false) => {
  receiveVoiceFrame({ type: "voice_final", payload: { session: session()!.id, text: "engine's own join", capped } });
  await flush();
};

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
  answer = "taken";
  busy = false;
  Object.assign(mic, { opened: 0, closed: 0 });
  Object.assign(voice, { queue: [], spoken: [], cancelled: 0, voices: [{ lang: "ko-KR", name: "Yuna" }] });
  configureVoice(link());
  configureSpeech({ host, utterance: (text) => ({ text, lang: "", voice: null }) as unknown as SpeechSynthesisUtterance });
  closePort = openTalkPort("room", async (text) => {
    if (answer !== "later") posted.push(text);
    // A turn the core took makes its conversation answer until the answer lands.
    if (answer === "taken") busy = true;
    return answer;
  });
});

afterEach(() => {
  vi.useRealTimers();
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
    await final();
    // The person's words as heard, not the engine's join; the next turn listens on the same microphone.
    expect(posted).toEqual(["오늘 미션 어디까지 왔어"]);
    expect(kinds()).toEqual(["voice_start", "voice_stop", "voice_start"]);
    expect(sent[2]!.session).not.toBe(sent[0]!.session);
    expect(mic.opened).toBe(1);
    expect(phase()).toBe("answering");
    busy = false;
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
    await final();
    busy = false;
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
    await final();
    expect(posted).toEqual(["PR 몇 개야", "잠깐 그거 말고 미션 보여 줘"]);
  });

  it("sends a turn spoken while the bot answers, and does not read an answer over the person speaking", async () => {
    await talking();
    phrase(0, "첫 질문");
    pause();
    await final();
    expect(phase()).toBe("answering");
    // Spoken while the bot answers: it goes as the next message, as typed words would, and waits in the line there.
    phrase(0, "그리고 하나 더");
    expect(phase()).toBe("listening");
    // The first answer lands while they speak: shown, not read.
    busy = false;
    talkAnswered("room", { id: 9, text: "첫 답이에요." });
    expect(voice.queue).toEqual([]);
    pause();
    await final();
    expect(posted).toEqual(["첫 질문", "그리고 하나 더"]);
    expect(phase()).toBe("answering");
    busy = false;
    talkAnswered("room", { id: 11, text: "둘째 답이에요." });
    expect(readOn()).toBe("둘째 답이에요.");
  });

  it("sends what was heard when the engine's two-minute cap ends a turn mid-utterance, then listens again", async () => {
    await talking();
    phrase(0, "아주 긴 이야기");
    await final(true);
    expect(posted).toEqual(["아주 긴 이야기"]);
    expect(kinds()).toEqual(["voice_start", "voice_start"]);
    expect(phase()).toBe("answering");
  });

  it("goes back to listening when the core refuses a turn, and sends nothing for a pause with no words", async () => {
    await talking();
    answer = "refused";
    pause();
    expect(kinds()).toEqual(["voice_start"]);
    phrase(0, "보내지 마");
    pause();
    await final();
    await flush();
    expect(posted).toEqual(["보내지 마"]);
    expect(phase()).toBe("listening");
  });

  it("without a voice (Linux without one) listens, sends, shows the answer and listens again", async () => {
    voice.voices = [];
    vi.useFakeTimers();
    await talking();
    // The page waits up to `VOICES_WAIT_MS` for voices; none come.
    await vi.advanceTimersByTimeAsync(VOICES_WAIT_MS);
    expect(useTalkStore.getState().talk?.voice).toBe(false);
    phrase(0, "들려?");
    pause();
    await final();
    busy = false;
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
    // Another machine's screen in the desktop window is never hidden to its page: its tile's message hides it (`ws.ts`).
    ["another machine's tile hidden", () => hideVoice()],
  ])("ends the microphone, the engine's session and the reading on %s", async (_, leave) => {
    await talking();
    phrase(0, "질문");
    pause();
    await final();
    busy = false;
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

  it("says 답하는 중 from the core taking the turn until its conversation says it answers, with no 듣는 중 between", async () => {
    await talking();
    phrase(0, "질문");
    pause();
    await final();
    // Taken, its turn not in the snapshot yet: nothing else says the conversation answers.
    busy = false;
    expect(phase()).toBe("answering");
    // The conversation says it answers: its say rules from now.
    busy = true;
    talkBusy("room");
    expect(phase()).toBe("answering");
    busy = false;
    expect(phase()).toBe("listening");
  });

  it("ends 답하는 중 for a taken turn when an answer lands or the person speaks", async () => {
    await talking();
    phrase(0, "첫 질문");
    pause();
    await final();
    busy = false;
    phrase(0, "아 그리고");
    expect(phase()).toBe("listening");
    pause();
    await final();
    busy = false;
    expect(phase()).toBe("answering");
    talkAnswered("room", { id: 9, text: "답이에요." });
    expect(phase()).toBe("reading");
  });

  it("keeps the answer shown, says the failure in the log only, and listens again when the voice fails mid-answer", async () => {
    const notes: string[] = [];
    const before = useShellStore.getState().noteDiagnostic;
    useShellStore.setState({ noteDiagnostic: (message: string) => void notes.push(message) });
    try {
      await talking();
      phrase(0, "질문");
      pause();
      await final();
      busy = false;
      talkAnswered("room", { id: 9, text: "첫 문장이에요. 둘째 문장이에요." });
      expect(phase()).toBe("reading");
      // A runner or a system without an audio device: the voice starts and fails (Chromium's `synthesis-failed`).
      readOn(false);
      voice.queue.shift()!.onerror?.({ error: "synthesis-failed" } as SpeechSynthesisErrorEvent);
      expect(phase()).toBe("listening");
      expect(useTalkStore.getState().talk?.reading).toBeNull();
      expect(notes).toContain("voice: talk reading answer 9 failed: synthesis-failed");
      // Nothing for the person to act on reaches the box's line.
      expect(useVoiceStore.getState().line).toBeNull();
      // It goes on listening: the next turn's session is open.
      expect(session()?.phase).toBe("listening");
    } finally {
      useShellStore.setState({ noteDiagnostic: before });
    }
  });

  it("drops a talk still waiting for the model when the window or the tile is hidden, so none starts later", () => {
    startTalk("room");
    expect(kinds()).toEqual(["voice_model_read"]);
    hideVoice();
    expect(useTalkStore.getState().talk).toBeNull();
    receiveVoiceFrame(ready);
    expect(kinds()).toEqual(["voice_model_read"]);
  });

  it("holds a turn the box cannot take yet and sends it once it can", async () => {
    vi.useFakeTimers();
    await talking();
    answer = "later";
    phrase(0, "드래그하는 동안 말했어");
    pause();
    await final();
    await flush();
    expect(posted).toEqual([]);
    expect(phase()).toBe("answering");
    answer = "taken";
    await vi.advanceTimersByTimeAsync(HOLD_RETRY_MS);
    expect(posted).toEqual(["드래그하는 동안 말했어"]);
  });

  it("says under another box of the window that a talk runs here, and leaves the talk alone", async () => {
    await talking();
    startTalk("thread:7");
    expect(useVoiceStore.getState().line).toEqual({ box: "thread:7", kind: "talking" });
    expect(useTalkStore.getState().talk?.box).toBe("room");
    pressVoice("thread:7");
    expect(useTalkStore.getState().talk?.box).toBe("room");
  });
});

describe("the grace after a reading", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("follows this machine's time for a phrase, between three and ten seconds", () => {
    expect([echoGrace(null), echoGrace(300), echoGrace(2500), echoGrace(4500)]).toEqual([3000, 3000, 6000, 10_000]);
  });

  /** One turn whose phrase the engine wrote down in `took` ms, its answer read through. */
  async function turnRead(took: number, text: string) {
    await talking();
    phrase(0, "질문");
    pause();
    vi.setSystemTime(Date.now() + took);
    await final();
    busy = false;
    talkAnswered("room", { id: 9, text });
    while (voice.queue.length > 0) readOn();
    expect(phase()).toBe("listening");
  }

  it("takes a reply that reuses the answer's words as the person's once a fast machine's grace has passed", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    await turnRead(300, "CI 결과를 기다리는 중이에요.");
    vi.setSystemTime(Date.now() + 3500);
    phrase(0, "CI 결과 기다리는 중이야?");
    expect(session()!.phrases).toEqual(["CI 결과 기다리는 중이야?"]);
  });

  it("sends nothing when the answer's short end is written down after the voice stopped", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    await turnRead(300, "완료했어요.");
    vi.setSystemTime(Date.now() + 1000);
    phrase(0, "완료했어요");
    expect(session()!.phrases).toEqual([]);
    pause();
    expect(kinds().filter((one) => one === "voice_stop")).toHaveLength(1);
    expect(posted).toEqual(["질문"]);
  });

  it("drops the first sentence's late echo inside a slow machine's grace", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    await turnRead(4500, "mission-166은 7단계 중 7단계 끝났어요. 리뷰어는 두 명이에요. 내일 아침에 돌아요. 남은 일은 하나예요.");
    vi.setSystemTime(Date.now() + 8000);
    phrase(0, "미션 166은 7단계 중 7단계 끝났어요");
    expect(session()!.phrases).toEqual([]);
  });
});

describe("the answers a talk reads", () => {
  /** Draws `items` as the box `room`'s conversation reads them for talk. */
  async function conversation() {
    const container = document.createElement("div");
    const root = createRoot(container);
    function Answers({ items }: { items: DeskItem[] }) {
      useTalkAnswers("room", items);
      return null;
    }
    return {
      show: (items: DeskItem[]) => act(async () => root.render(<Answers items={items} />)),
      close: () => act(async () => root.unmount()),
    };
  }
  const reply = (id: number, at_ms: number, text: string): DeskItem => ({ kind: "reply", id, agent: "claude", text, at_ms, state: "done", thought_ms: null, mentions: [], missions: [] });

  it("never reads an older page drawn during the talk, nor one that arrived after it started, and reads a new answer", async () => {
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    const view = await conversation();
    try {
      await talking();
      const since = useTalkStore.getState().talk!.since;
      // The page arrives after the start, with what was there before it.
      await view.show([reply(3, since - 60_000, "예전 답이에요.")]);
      // 이전 대화 보기 prepends older answers.
      await view.show([reply(1, since - 600_000, "아주 예전 답이에요."), reply(2, since - 300_000, "또 예전 답이에요."), reply(3, since - 60_000, "예전 답이에요.")]);
      expect(voice.queue).toEqual([]);
      await view.show([reply(1, since - 600_000, "아주 예전 답이에요."), reply(3, since - 60_000, "예전 답이에요."), reply(9, since + 5_000, "새 답이에요.")]);
      expect(readOn()).toBe("새 답이에요.");
    } finally {
      await view.close();
      vi.unstubAllGlobals();
    }
  });
});

