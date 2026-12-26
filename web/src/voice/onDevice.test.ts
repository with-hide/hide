// @vitest-environment jsdom
// Dictation and talk mode with the phone's own recognizer (docs/ui-behavior/voice-input.md, On the phone): a stand-in
// recognizer the test speaks through, word by word as the phone's does, and the box's talk port, so a dictation and a talk
// run here as they do in the app.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { hideVoice, pressVoice, releaseVoiceBox, stopVoice, cancelVoice, useVoiceStore } from "./dictation";
import { CAP_MS, COMPUTER_ALONE_WAIT_MS, COMPUTER_TAKES_MS, COMPUTER_WAIT_MS, installOwnVoice, PAUSE_MS, recognitionLanguage, type Computer, type ComputerEvent, type Recognizer, type RecognizerEvent } from "./onDevice";
import { configureSpeech, type SpeechHost } from "./speech";
import { endTalk, openTalkPort, startTalk, talkAnswered, talkPhase, useTalkStore } from "./talk";

type Call = { kind: "start" | "stop" | "cancel"; session: string; language?: string; talk?: boolean; hears?: string };
let calls: Call[];
let emit: (event: RecognizerEvent) => void;
/** How the next start answers: on the phone, or refused with a code. */
let starts: { onDevice: boolean } | { refuse: string };
/** The words the next stop answers with. */
let last: string;
let posted: string[];
let uninstall: () => void;
let closePort: () => void;

/** Whether the phone feeds one microphone to its recognizer and the computer. */
let both: boolean;

const recognizer: Recognizer = {
  system: "ios",
  both: async () => both,
  start: async (session, language, talk, hears) => {
    calls.push({ kind: "start", session, language, talk, hears });
    if ("refuse" in starts) throw Object.assign(new Error(starts.refuse), { code: starts.refuse });
    return starts;
  },
  stop: async (session) => {
    calls.push({ kind: "stop", session });
    return last;
  },
  cancel: async (session) => void calls.push({ kind: "cancel", session }),
  listen: (callback) => {
    emit = callback;
    return () => undefined;
  },
};

/** A system voice the test reads through. */
const voice = { queue: [] as SpeechSynthesisUtterance[], cancelled: 0 };
const host: SpeechHost = {
  speak: (one) => void voice.queue.push(one),
  cancel: () => {
    voice.cancelled += 1;
    const gone = voice.queue;
    voice.queue = [];
    for (const one of gone) one.onerror?.({ error: "interrupted" } as SpeechSynthesisErrorEvent);
  },
  getVoices: () => [{ lang: "ko-KR" } as SpeechSynthesisVoice],
  addEventListener: () => undefined,
  removeEventListener: () => undefined,
};

const flush = () => (vi.isFakeTimers() ? vi.advanceTimersByTimeAsync(1) : new Promise((done) => setTimeout(done, 0)));
const session = () => useVoiceStore.getState().session;
const line = () => useVoiceStore.getState().line;
const heard = (text: string) => emit({ kind: "heard", session: session()!.id, text });
const kinds = () => calls.map((one) => one.kind);

beforeEach(() => {
  calls = [];
  posted = [];
  starts = { onDevice: true };
  both = true;
  last = "";
  Object.assign(voice, { queue: [], cancelled: 0 });
  useVoiceStore.setState({ session: null, line: null, filled: null });
  uninstall = installOwnVoice(recognizer, () => "ko-KR");
  configureSpeech({ host, utterance: (text) => ({ text, lang: "", voice: null }) as unknown as SpeechSynthesisUtterance });
  closePort = openTalkPort("room", async (text) => {
    posted.push(text);
    return "taken";
  });
});

afterEach(() => {
  vi.useRealTimers();
  endTalk();
  closePort();
  uninstall();
  configureSpeech({ host: null });
});

describe("dictation with the phone's recognizer", () => {
  it("shows the words as the phone writes them, the last one still open, and fills the box with the final words on ✓", async () => {
    pressVoice("room");
    expect(session()?.phase).toBe("opening");
    await flush();
    expect(calls).toEqual([{ kind: "start", session: session()!.id, language: "ko-KR", talk: false, hears: "phone" }]);
    expect(session()?.phase).toBe("listening");
    heard("지금 리뷰");
    expect(session()).toMatchObject({ phrases: ["지금 리뷰"], tentative: true });
    heard("지금 리뷰 기다리는 PR");
    expect(session()!.phrases).toEqual(["지금 리뷰 기다리는 PR"]);
    last = "지금 리뷰 기다리는 PR 몇 개야";
    stopVoice();
    expect(session()?.phase).toBe("finishing");
    await flush();
    expect(kinds()).toEqual(["start", "stop"]);
    // The words fill the box; nothing is sent.
    expect(useVoiceStore.getState().filled).toMatchObject({ box: "room", text: "지금 리뷰 기다리는 PR 몇 개야" });
    expect(session()).toBeNull();
    expect(posted).toEqual([]);
  });

  it("a second press of 🎤 is ✓, and esc's cancel fills nothing", async () => {
    pressVoice("room");
    await flush();
    heard("하나 둘");
    last = "하나 둘 셋";
    pressVoice("room");
    await flush();
    expect(useVoiceStore.getState().filled?.text).toBe("하나 둘 셋");
    pressVoice("room");
    await flush();
    heard("지울 말");
    cancelVoice();
    expect(kinds()).toEqual(["start", "stop", "start", "cancel"]);
    expect(session()).toBeNull();
    expect(useVoiceStore.getState().filled).toBeNull();
  });

  it("says under the box where to allow what the phone refused, and that its own service hears the sound when it does", async () => {
    for (const [code, kind] of [["microphone_denied", "mic_denied"], ["recognition_denied", "speech_denied"], ["unavailable", "recognizer_missing"], ["offline", "offline"]] as const) {
      starts = { refuse: code };
      pressVoice("room");
      await flush();
      expect(session()).toBeNull();
      expect(line()).toEqual({ box: "room", kind });
    }
    // A failure the person cannot act on leaves no line.
    starts = { refuse: "failed" };
    pressVoice("room");
    await flush();
    expect(line()).toBeNull();
    starts = { onDevice: false };
    pressVoice("room");
    await flush();
    expect(session()?.phase).toBe("listening");
    expect(line()).toEqual({ box: "room", kind: "off_device" });
  });

  it("keeps what was heard in the box when the app leaves the screen or the recognizer ends by itself", async () => {
    pressVoice("room");
    await flush();
    heard("나가기 전에 한 말");
    hideVoice();
    expect(useVoiceStore.getState().filled?.text).toBe("나가기 전에 한 말");
    expect(kinds()).toEqual(["start", "cancel"]);
    pressVoice("room");
    await flush();
    emit({ kind: "ended", session: session()!.id, reason: "offline", text: "끊기기 전 말" });
    expect(useVoiceStore.getState().filled?.text).toBe("끊기기 전 말");
    expect(line()).toEqual({ box: "room", kind: "offline" });
  });

  it("says the next press goes to the system's service after the phone's own recognizer failed before a word, and keeps no line for a backgrounded app", async () => {
    pressVoice("room");
    await flush();
    emit({ kind: "ended", session: session()!.id, reason: "left_device", text: "" });
    expect(session()).toBeNull();
    expect(useVoiceStore.getState().filled).toBeNull();
    expect(line()).toEqual({ box: "room", kind: "off_device" });
    pressVoice("room");
    await flush();
    heard("bye");
    emit({ kind: "ended", session: session()!.id, reason: "background", text: "bye now" });
    expect(useVoiceStore.getState().filled?.text).toBe("bye now");
    expect(line()).toBeNull();
  });

  it("stops at two minutes with what was heard", async () => {
    vi.useFakeTimers();
    pressVoice("room");
    await flush();
    heard("아주 긴 받아쓰기");
    last = "아주 긴 받아쓰기";
    await vi.advanceTimersByTimeAsync(CAP_MS);
    expect(useVoiceStore.getState().filled?.text).toBe("아주 긴 받아쓰기");
    expect(line()).toEqual({ box: "room", kind: "capped" });
  });

  it("ends a session whose box went", async () => {
    pressVoice("room");
    await flush();
    releaseVoiceBox("room");
    expect(kinds()).toEqual(["start", "cancel"]);
    expect(session()).toBeNull();
  });
});

describe("talk mode with the phone's recognizer and voice", () => {
  /** Talk in the room's box, listening. */
  async function talking() {
    vi.useFakeTimers();
    startTalk("room");
    await flush();
    await flush();
  }

  it("sends the turn at the pause, marked as the box's talk send, and listens again", async () => {
    await talking();
    expect(calls[0]).toMatchObject({ kind: "start", talk: true });
    heard("오늘 미션");
    heard("오늘 미션 어디까지 왔어");
    expect(talkPhase(useTalkStore.getState().talk!, session(), false)).toBe("listening");
    last = "오늘 미션 어디까지 왔어";
    await vi.advanceTimersByTimeAsync(PAUSE_MS);
    await flush();
    expect(posted).toEqual(["오늘 미션 어디까지 왔어"]);
    // The next turn is a new session of the recognizer.
    expect(kinds()).toEqual(["start", "stop", "start"]);
    expect(calls[2]!.session).not.toBe(calls[0]!.session);
    expect(session()?.phase).toBe("listening");
  });

  it("cuts the reading heard back from the turn, and the person's words stop the reading", async () => {
    await talking();
    talkAnswered("room", { id: 9, text: "세 개예요. 4130번이 제일 오래됐어요." });
    expect(useTalkStore.getState().talk?.reading).toBe(9);
    // The phone hears its own voice: dropped, the reading goes on.
    heard("세 개예요");
    expect(session()!.phrases).toEqual([]);
    expect(voice.cancelled).toBe(0);
    // The person speaks over it: the reading stops, and only their words are the turn.
    heard("세 개예요 잠깐 그거 말고 미션 보여 줘");
    expect(voice.cancelled).toBe(1);
    expect(useTalkStore.getState().talk?.reading).toBeNull();
    expect(session()!.phrases).toEqual(["잠깐 그거 말고 미션 보여 줘"]);
    last = "세 개예요 잠깐 그거 말고 미션 보여 줘";
    await vi.advanceTimersByTimeAsync(PAUSE_MS);
    await flush();
    expect(posted).toEqual(["잠깐 그거 말고 미션 보여 줘"]);
  });

  it("ends with nothing sent when the app leaves the screen", async () => {
    await talking();
    heard("보내지 않을 말");
    hideVoice();
    expect(useTalkStore.getState().talk).toBeNull();
    expect(session()).toBeNull();
    expect(kinds()).toEqual(["start", "cancel"]);
    await vi.advanceTimersByTimeAsync(PAUSE_MS);
    expect(posted).toEqual([]);
  });

  it("ends with nothing sent when a call or a headset change interrupts the recognizer", async () => {
    await talking();
    heard("half a sentence");
    emit({ kind: "ended", session: session()!.id, reason: "interrupted", text: "half a sentence" });
    expect(useTalkStore.getState().talk).toBeNull();
    expect(session()).toBeNull();
    await vi.advanceTimersByTimeAsync(PAUSE_MS);
    expect(posted).toEqual([]);
    expect(line()).toBeNull();
  });

  it("ends when the recognizer cannot start, saying why", async () => {
    starts = { refuse: "recognition_denied" };
    await talking();
    expect(useTalkStore.getState().talk).toBeNull();
    expect(line()).toEqual({ box: "room", kind: "speech_denied" });
  });
});

describe("the recognizer's language", () => {
  it("takes the phone's own region of the interface's language, else its usual one", () => {
    expect(recognitionLanguage("ko", ["ko-KR", "en-US"])).toBe("ko-KR");
    expect(recognitionLanguage("en", ["ko-KR", "en-GB"])).toBe("en-GB");
    expect(recognitionLanguage("en", ["ko-KR"])).toBe("en-US");
    expect(recognitionLanguage("ja", [])).toBe("ja-JP");
    expect(recognitionLanguage("zh-CN", ["zh-TW"])).toBe("zh-CN");
  });
});

describe("dictation the open computer hears too", () => {
  /** What the computer was asked, in order, and the way it answers. */
  let asked: string[];
  let sounds: number;
  let ready: boolean;
  let answer: (event: ComputerEvent) => void;
  const computer: Computer = {
    ready: () => ready,
    warm: () => void asked.push("warm"),
    begin: (_id, tell) => {
      asked.push("begin");
      answer = tell;
    },
    sound: (_id, bytes) => void (sounds += bytes.length),
    stop: () => void asked.push("stop"),
    cancel: () => void asked.push("cancel"),
  };
  const filled = () => useVoiceStore.getState().filled;
  const sound = (bytes: number, last = false) => emit({ kind: "sound", session: session()!.id, bytes: new Uint8Array(bytes), last });

  beforeEach(() => {
    vi.useFakeTimers();
    asked = [];
    sounds = 0;
    ready = true;
    uninstall();
    uninstall = installOwnVoice(recognizer, () => "ko-KR", computer);
  });

  /** A dictation both hear, whose phone wrote `words`. */
  async function said(words: string): Promise<void> {
    pressVoice("room");
    await flush();
    answer({ kind: "started" });
    if (words) heard(words);
    sound(8_000);
  }

  it("shows the phone's words while speaking, and fills the box with the computer's on ✓", async () => {
    await said("피아 올리기 전에");
    expect(calls[0]).toMatchObject({ hears: "both" });
    // A phrase of the computer's comes behind the phone's own words, which stay.
    answer({ kind: "phrase", index: 0, text: "PR 올리기" });
    expect(session()!.phrases).toEqual(["피아 올리기 전에"]);
    last = "피아 올리기 전에 확인해 줘";
    stopVoice();
    sound(100, true);
    expect(asked).toEqual(["begin", "stop"]);
    expect(sounds).toBe(8_100);
    await vi.advanceTimersByTimeAsync(COMPUTER_WAIT_MS - 100);
    expect(filled()).toBeNull();
    answer({ kind: "final", text: "PR 올리기 전에 확인해 줘" });
    await flush();
    expect(filled()).toMatchObject({ box: "room", text: "PR 올리기 전에 확인해 줘" });
    expect(line()).toBeNull();
    expect(asked).not.toContain("cancel");
  });

  it("keeps the phone's last words when the computer is late, and drops what it still answers", async () => {
    await said("하나 둘");
    last = "하나 둘 셋";
    stopVoice();
    await vi.advanceTimersByTimeAsync(COMPUTER_WAIT_MS);
    expect(filled()).toMatchObject({ text: "하나 둘 셋" });
    expect(asked).toEqual(["begin", "cancel"]);
    answer({ kind: "final", text: "늦은 글" });
    await flush();
    expect(filled()).toMatchObject({ text: "하나 둘 셋" });
  });

  it("does not wait for a computer that refused or went away, and waits for the phone's last words then", async () => {
    await said("하나 둘");
    answer({ kind: "failed", reason: "busy" });
    expect(session()?.phase).toBe("listening");
    last = "하나 둘 셋";
    stopVoice();
    await flush();
    expect(filled()).toMatchObject({ text: "하나 둘 셋" });
    expect(line()).toBeNull();
  });

  it("goes on with the computer's phrases when the phone's recognizer gives up, and waits for its last words", async () => {
    await said("앞의 말");
    emit({ kind: "wordless", session: session()!.id, reason: "left_device" });
    answer({ kind: "phrase", index: 0, text: "앞의 말 그리고" });
    expect(session()).toMatchObject({ phase: "listening", phrases: ["앞의 말 그리고"], tentative: false });
    last = "앞의 말";
    stopVoice();
    await vi.advanceTimersByTimeAsync(COMPUTER_WAIT_MS * 3);
    expect(filled()).toBeNull();
    answer({ kind: "final", text: "앞의 말 그리고 뒤의 말" });
    await flush();
    expect(filled()).toMatchObject({ text: "앞의 말 그리고 뒤의 말" });
  });

  it("gives the microphone to the computer alone where the phone's recognition is refused or cannot share it", async () => {
    starts = { refuse: "recognition_denied" };
    pressVoice("room");
    await flush();
    expect(calls.map((one) => one.hears)).toEqual(["both", "computer"]);
    cancelVoice();
    calls = [];
    starts = { onDevice: true };
    both = false;
    pressVoice("room");
    await flush();
    // Not before the computer took it: the phone would then write nothing.
    expect(calls).toEqual([]);
    answer({ kind: "started" });
    await flush();
    expect(calls.map((one) => one.hears)).toEqual(["computer"]);
    // The computer goes: what it heard fills the box, and the line says the rest is not there.
    answer({ kind: "phrase", index: 0, text: "여기까지" });
    answer({ kind: "failed", reason: "lost" });
    await flush();
    expect(filled()).toMatchObject({ text: "여기까지" });
    expect(line()).toEqual({ box: "room", kind: "unfinished" });
  });

  it("keeps the phone's own recognizer where the computer does not take the microphone in time or is not there", async () => {
    both = false;
    pressVoice("room");
    await vi.advanceTimersByTimeAsync(COMPUTER_TAKES_MS + 1);
    expect(calls.map((one) => one.hears)).toEqual(["phone"]);
    expect(asked).toEqual(["begin", "cancel"]);
    cancelVoice();
    calls = [];
    asked = [];
    ready = false;
    pressVoice("room");
    await flush();
    expect(calls.map((one) => one.hears)).toEqual(["phone"]);
    expect(asked).toEqual([]);
  });

  it("leaves a press alone that came after one cancelled while the computer was asked", async () => {
    both = false;
    pressVoice("room");
    await flush();
    cancelVoice();
    pressVoice("room");
    await flush();
    answer({ kind: "started" });
    await flush();
    asked = [];
    // The first press's wait for the computer runs out during the second's dictation.
    await vi.advanceTimersByTimeAsync(COMPUTER_TAKES_MS);
    expect(asked).toEqual([]);
    expect(session()?.phase).toBe("listening");
    stopVoice();
    answer({ kind: "final", text: "두 번째 말" });
    await flush();
    expect(filled()).toMatchObject({ text: "두 번째 말" });
  });

  it("fills the computer's phrases and says the rest is missing when its whole text never comes and the phone has only the start", async () => {
    await said("앞의 말");
    emit({ kind: "wordless", session: session()!.id, reason: "failed" });
    answer({ kind: "phrase", index: 0, text: "앞의 말 그리고" });
    answer({ kind: "phrase", index: 1, text: "가운데 말" });
    last = "앞의 말";
    stopVoice();
    answer({ kind: "failed", reason: "transcribe_failed" });
    await flush();
    expect(filled()).toMatchObject({ text: "앞의 말 그리고 가운데 말" });
    expect(line()).toEqual({ box: "room", kind: "unfinished" });
  });

  it("never takes the start a recognizer left for the whole when the computer is late", async () => {
    await said("앞의 말");
    emit({ kind: "wordless", session: session()!.id, reason: "failed" });
    answer({ kind: "phrase", index: 0, text: "앞의 말 그리고 뒤의 말" });
    last = "앞의 말";
    stopVoice();
    await vi.advanceTimersByTimeAsync(COMPUTER_ALONE_WAIT_MS);
    expect(filled()).toMatchObject({ text: "앞의 말 그리고 뒤의 말" });
    expect(line()).toEqual({ box: "room", kind: "unfinished" });
  });

  it("frees the microphone's session for the next press once the computer's words filled the box", async () => {
    await said("하나 둘");
    stopVoice();
    answer({ kind: "final", text: "하나 둘 셋" });
    await flush();
    expect(kinds()).toEqual(["start", "stop", "cancel"]);
  });

  /** A press whose permission questions stood until the computer gave its session up. */
  async function allowedLate(): Promise<void> {
    let allow = () => undefined as void;
    const start = recognizer.start;
    recognizer.start = (...given) => new Promise((resolve) => (allow = () => resolve(start(...given))));
    pressVoice("room");
    await flush();
    answer({ kind: "started" });
    await flush();
    answer({ kind: "failed", reason: "audio_stalled" });
    allow();
    recognizer.start = start;
    await flush();
  }

  it("keeps the phone's whole words when the system's questions outlasted the computer beside it", async () => {
    await allowedLate();
    expect(asked).toEqual(["begin"]);
    heard("처음부터 다");
    last = "처음부터 다 한 말";
    stopVoice();
    await flush();
    expect(filled()).toMatchObject({ text: "처음부터 다 한 말" });
  });

  it("asks the computer again when the system's questions outlasted it and it hears alone", async () => {
    both = false;
    await allowedLate();
    expect(asked).toEqual(["begin", "begin"]);
    expect(session()?.phase).toBe("listening");
    answer({ kind: "started" });
    stopVoice();
    answer({ kind: "final", text: "허락한 뒤의 말" });
    await flush();
    expect(filled()).toMatchObject({ text: "허락한 뒤의 말" });
  });

  it("says so when the only hearer never answers, and a talk is the phone's alone", async () => {
    await said("");
    stopVoice();
    await vi.advanceTimersByTimeAsync(COMPUTER_ALONE_WAIT_MS);
    expect(line()).toEqual({ box: "room", kind: "unfinished" });
    expect(session()).toBeNull();
    calls = [];
    asked = [];
    startTalk("room");
    await flush();
    expect(calls.map((one) => one.hears)).toEqual(["phone"]);
    expect(asked).toEqual([]);
  });
});
