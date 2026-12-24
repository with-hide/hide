// @vitest-environment jsdom
import { act, useState } from "react";
import { createRoot } from "react-dom/client";
import { beforeEach, expect, it, onTestFinished, vi } from "vitest";
import { useUiStore } from "../../ui";
import { TooltipProvider } from "../ui/tooltip";
import { DeskComposer } from "./desk-composer";
import { DeskUserMessage, TalkSpeakingTurn } from "./desk-chat";

// docs/ui-behavior/voice-input.md, Talk mode: the waveform before send and the dictation chord pressed twice turn talk
// on in a box that sends turns; the talk bar stands in the box's place and says where the talk is; esc and `대화 끝` end
// it and the box comes back as it was. The microphone is a fake, and no voice reads.
// Talk mode is hidden in the product for now (`TALK_OFFERED`, operator 2026-12-20); these tests keep it offered, but one.
const talkOffer = vi.hoisted(() => ({ on: true }));
vi.mock("../../voice/talkOffer", () => ({ get TALK_OFFERED() { return talkOffer.on; } }));
vi.mock("../../voice/microphone", async (actual) => ({
  ...(await actual<typeof import("../../voice/microphone")>()),
  microphoneSupported: () => true,
  openMicrophone: async () => ({ finish: async () => undefined, close: () => undefined }),
}));

import type { LiveSpeechEvent } from "../../host";
import { configureLiveSpeech, configureVoice, receiveVoiceFrame } from "../../voice/dictation";
import { configureSpeech } from "../../voice/speech";
import { useTalkStore } from "../../voice/talk";
import { CHORD_TWICE_MS } from "../../voice/useVoiceBox";

const sent: string[] = [];
let session = "";

async function mountBox(talks: boolean, posted: string[] = []) {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
  });
  function Box() {
    const [value, setValue] = useState("쓰던 말");
    return <DeskComposer value={value} label="box" placeholder="" voice="room" talkSend={talks ? async (text) => (posted.push(text), "taken" as const) : undefined} onChange={(next) => setValue(next)} onSend={() => undefined} />;
  }
  await act(async () => root.render(<TooltipProvider><Box /></TooltipProvider>));
  const field = container.querySelector<HTMLTextAreaElement>("textarea")!;
  await act(async () => field.focus());
  const key = (target: HTMLElement, init: KeyboardEventInit) => act(async () => {
    target.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));
    await new Promise((done) => setTimeout(done, 0));
  });
  const frame = () => container.querySelector<HTMLElement>("[data-desk-composer-frame]")!;
  const bar = () => container.querySelector<HTMLElement>("[data-talk-bar]");
  return { container, field, key, frame, bar };
}

const CHORD = { code: "KeyS", key: "S", metaKey: true, shiftKey: true };

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  Object.defineProperty(navigator, "platform", { value: "MacIntel", configurable: true });
  useUiStore.setState({ screen: { kind: "desk" }, escapeLayers: [], escapeStops: [], overlay: "none", pendingClose: null });
  sent.length = 0;
  configureSpeech({ host: null });
  configureVoice({
    events: {
      voiceModelRead: () => (sent.push("voice_model_read"), true),
      voiceModelWarm: () => true,
      voiceModelDownload: () => true,
      voiceModelDownloadCancel: () => undefined,
      voiceStart: (id) => ((session = id), sent.push("voice_start"), true),
      voiceStop: () => void sent.push("voice_stop"),
      voiceCancel: () => void sent.push("voice_cancel"),
    },
    sendAudio: () => undefined,
  });
  receiveVoiceFrame({ type: "voice_model", payload: { state: "ready", percent: null, reason: null, size_bytes: 574_041_195 } });
  onTestFinished(() => {
    useTalkStore.setState({ talk: null });
    configureLiveSpeech(undefined);
    configureVoice(null);
    vi.unstubAllGlobals();
  });
});

// Operator, 2026-12-20: talk mode hidden until its speed is good enough; a box that could talk offers dictation alone.
it("offers no talk while talk mode is hidden: no waveform, 🎤's hint without it, and the chord twice staying dictation", async () => {
  talkOffer.on = false;
  onTestFinished(() => { talkOffer.on = true; });
  const box = await mountBox(true);
  expect(box.container.querySelector("[data-talk-button]")).toBeNull();
  await box.key(box.field, CHORD);
  await box.key(box.frame(), CHORD);
  expect(box.bar()).toBeNull();
  expect(sent).toEqual(["voice_start", "voice_stop"]);
});

it("draws the waveform before send only in a box that sends turns", async () => {
  const talking = await mountBox(true);
  const wave = talking.container.querySelector<HTMLElement>("[data-talk-button]")!;
  expect(wave.getAttribute("aria-label")).toBe("Talk mode");
  expect(wave.nextElementSibling?.querySelector("[data-desk-composer-send]") ?? wave.parentElement?.querySelector("[data-desk-composer-send]")).not.toBeNull();
  const plain = await mountBox(false);
  expect(plain.container.querySelector("[data-talk-button]")).toBeNull();
});

it("turns talk on with the waveform: the talk bar stands in the box's place, and esc brings the box back as it was", async () => {
  const box = await mountBox(true);
  await act(async () => box.container.querySelector<HTMLElement>("[data-talk-button]")!.click());
  await act(async () => new Promise((done) => setTimeout(done, 0)));
  expect(sent).toEqual(["voice_start"]);
  expect(box.bar()?.dataset.talkBar).toBe("listening");
  expect(box.container.querySelector("[data-talk-phase]")!.textContent).toBe("Listening");
  expect(box.field.closest(".hidden")).not.toBeNull();
  expect(box.container.querySelector("[data-talk-end]")!.textContent).toContain("End talk");
  await box.key(box.frame(), { key: "Escape" });
  expect(sent).toEqual(["voice_start", "voice_cancel"]);
  expect(box.bar()).toBeNull();
  expect(box.field.closest(".hidden")).toBeNull();
  expect(box.field.value).toBe("쓰던 말");
});

it("turns talk on with the chord pressed twice, a single press staying dictation, and sends at the pause with the box untouched", async () => {
  const posted: string[] = [];
  const box = await mountBox(true, posted);
  await box.key(box.field, CHORD);
  expect(box.container.querySelector("[data-voice-bar='listening']")).not.toBeNull();
  await box.key(box.frame(), CHORD);
  expect(sent).toEqual(["voice_start"]);
  expect(box.bar()?.dataset.talkBar).toBe("listening");
  await act(async () => receiveVoiceFrame({ type: "voice_phrase", payload: { session, index: 0, text: "들리니" } }));
  await act(async () => receiveVoiceFrame({ type: "voice_utterance_end", payload: { session } }));
  expect(box.bar()?.dataset.talkBar).toBe("converting");
  await act(async () => receiveVoiceFrame({ type: "voice_final", payload: { session, text: "들리니", capped: false } }));
  expect(posted).toEqual(["들리니"]);
  // Taken: 답하는 중 until the conversation says it answers, an answer lands or the person speaks.
  expect(box.bar()?.dataset.talkBar).toBe("answering");
  // `대화 끝` ends it; the words the box held before stay, the spoken turn never was the box's.
  await act(async () => box.container.querySelector<HTMLElement>("[data-talk-end]")!.click());
  expect(box.bar()).toBeNull();
  expect(box.field.value).toBe("쓰던 말");
});

it("reads a held chord's repeats as one press, and ends a talk once when the chord is pressed twice during it", async () => {
  const box = await mountBox(true);
  await box.key(box.field, CHORD);
  await box.key(box.frame(), { ...CHORD, repeat: true });
  // Held a little long: still dictation, not talk.
  expect(box.container.querySelector("[data-voice-bar='listening']")).not.toBeNull();
  expect(box.bar()).toBeNull();
  await box.key(box.frame(), { key: "Escape" });
  const apart = () => act(async () => new Promise((done) => setTimeout(done, CHORD_TWICE_MS + 50)));
  await apart();
  await box.key(box.field, CHORD);
  await box.key(box.frame(), CHORD);
  expect(box.bar()?.dataset.talkBar).toBe("listening");
  // Twice during the talk, as it began: it ends, and the second press does not start it again.
  await box.key(box.frame(), CHORD);
  await box.key(box.field, CHORD);
  expect(box.bar()).toBeNull();
  expect(box.container.querySelector("[data-voice-bar]")).toBeNull();
});

it("says 답하는 중 while the conversation answers, as the box is told", async () => {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
  });
  const draw = (busy: boolean) => act(async () => root.render(<TooltipProvider><DeskComposer value="" label="box" placeholder="" voice="room" busy={busy} talkSend={async () => "taken" as const} onChange={() => undefined} onSend={() => undefined} /></TooltipProvider>));
  await draw(false);
  await act(async () => container.querySelector<HTMLElement>("[data-talk-button]")!.click());
  await act(async () => new Promise((done) => setTimeout(done, 0)));
  expect(container.querySelector<HTMLElement>("[data-talk-bar]")?.dataset.talkBar).toBe("listening");
  await draw(true);
  expect(container.querySelector<HTMLElement>("[data-talk-bar]")?.dataset.talkBar).toBe("answering");
});

it("marks a spoken message with 🎤 and a typed one with nothing", async () => {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
  });
  await act(async () => root.render(<><DeskUserMessage text="말로 보냈어" mentions={[]} mine spoken /><DeskUserMessage text="쳐서 보냈어" mentions={[]} mine /></>));
  const marks = container.querySelectorAll("[data-desk-spoken]");
  expect(marks).toHaveLength(1);
  expect(marks[0]!.textContent).toBe("Spoken");
  expect(marks[0]!.closest("[data-desk-item='user']")!.textContent).toContain("말로 보냈어");
});

it("shows live grey words in talk mode while listening, suppresses them while reading, and sends only Whisper's confirmed phrases", async () => {
  let emit: ((event: LiveSpeechEvent) => void) | null = null;
  const resets: string[] = [];
  configureLiveSpeech({
    start: () => undefined,
    audio: () => undefined,
    confirm: () => undefined,
    reset: (id) => void resets.push(id),
    stop: () => undefined,
    onEvent: (listener) => ((emit = listener), () => { emit = null; }),
  }, () => "ko-KR");
  const posted: string[] = [];
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
  });
  await act(async () => root.render(
    <TooltipProvider>
      <TalkSpeakingTurn box="room" />
      <DeskComposer value="" label="box" placeholder="" voice="room" talkSend={async (text) => (posted.push(text), "taken" as const)} onChange={() => undefined} onSend={() => undefined} />
    </TooltipProvider>,
  ));
  await act(async () => container.querySelector<HTMLElement>("[data-talk-button]")!.click());
  await act(async () => new Promise((done) => setTimeout(done, 0)));

  // Live grey words appear in TalkSpeakingTurn immediately before Whisper confirms.
  await act(async () => emit!({ kind: "partial", session, text: "지금 말하는 중" }));
  expect(container.querySelector("[data-talk-speaking] [data-voice-live]")!.textContent).toBe("지금 말하는 중");

  // While reading aloud, incoming live partials are suppressed so speaker echo never flashes.
  await act(async () => useTalkStore.setState((s) => ({ talk: s.talk ? { ...s.talk, reading: 9 } : null })));
  await act(async () => emit!({ kind: "partial", session, text: "봇이 읽는 소리" }));
  expect(container.querySelector("[data-talk-speaking] [data-voice-live]")!.textContent).toBe("지금 말하는 중");
  await act(async () => useTalkStore.setState((s) => ({ talk: s.talk ? { ...s.talk, reading: null } : null })));

  // Whisper confirms and sends strictly Whisper's text, never the raw Apple Speech text.
  await act(async () => receiveVoiceFrame({ type: "voice_phrase", payload: { session, index: 0, text: "확정된 질문" } }));
  expect(container.querySelector("[data-talk-speaking] [data-voice-live]")).toBeNull();
  expect(container.querySelector("[data-talk-speaking] [data-voice-words]")!.textContent).toBe("확정된 질문");
  await act(async () => receiveVoiceFrame({ type: "voice_utterance_end", payload: { session } }));
  await act(async () => receiveVoiceFrame({ type: "voice_final", payload: { session, text: "확정된 질문", capped: false } }));
  expect(posted).toEqual(["확정된 질문"]);
});
