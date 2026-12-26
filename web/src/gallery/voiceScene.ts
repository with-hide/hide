// Dictation's states in the gallery (docs/ui-behavior/voice-input.md, mockup sections 1, 2 and 5): each scene is a
// page of its own, so it seeds the window's one dictation store with the state it shows and no microphone opens.

import { useLayoutEffect } from "react";
import { LEVELS, useVoiceStore, type VoiceState } from "../voice/dictation";
import { installOwnVoice } from "../voice/onDevice";
import { useTalkStore, type TalkState } from "../voice/talk";

export const VOICE_SCENES = [
  { state: "voice-idle", label: "말로 쓰기: 평소, 📎 옆 🎤 (mission-167)" },
  { state: "voice-listening", label: "말로 쓰기: 듣는 중, 마디마다 글자 · 말하는 마디는 ··· · 파형 · 시간 · 취소 esc · 다 말했어요 ↵" },
  { state: "voice-live", label: "말로 쓰기: 맥 · 듣는 중, 확정 마디 검정 + 말하는 단어 회색 바로 보임 (mission-171)" },
  { state: "voice-live-denied", label: "말로 쓰기: 맥 · 음성 인식 권한 꺼짐, 로컬 받아쓰기만으로 듣는 중 + 조용한 안내 한 줄 (mission-171)" },
  { state: "voice-finishing", label: "말로 쓰기: 다 말했어요 뒤, 마지막 말 글자로 바꾸는 중" },
  { state: "voice-filled", label: "말로 쓰기: 커서 자리에 채움, 채운 곳만 잠깐 칠함, 보내기는 사람이" },
  { state: "voice-model", label: "말로 쓰기: 처음 누름, 모델 받기 한 줄" },
  { state: "voice-downloading", label: "말로 쓰기: 모델 받는 중, 🎤 밑 진행 막대와 한 줄" },
  { state: "voice-failed", label: "말로 쓰기: 모델을 못 받음, 다시 받기" },
  { state: "voice-loading", label: "말로 쓰기: 처음 한 번 모델을 올리는 동안 듣는 중, 준비 중 한 줄" },
  { state: "voice-disk", label: "말로 쓰기: 모델을 저장하지 못함, 다시 받기" },
  { state: "voice-denied", label: "말로 쓰기: 마이크가 꺼짐, 켜는 곳 한 줄 (브라우저)" },
  { state: "voice-denied-mac", label: "말로 쓰기: 마이크가 꺼짐 (데스크톱 앱, macOS)" },
  { state: "voice-denied-windows", label: "말로 쓰기: 마이크가 꺼짐 (데스크톱 앱, Windows)" },
  { state: "voice-denied-linux", label: "말로 쓰기: 마이크를 열지 못함 (데스크톱 앱, Linux)" },
  { state: "voice-missing", label: "말로 쓰기: 마이크를 찾지 못함" },
  { state: "voice-stalled", label: "말로 쓰기: 마이크에서 소리가 안 들어옴" },
  { state: "voice-unfinished", label: "말로 쓰기: 마지막 말을 글자로 바꾸지 못함" },
  { state: "voice-cpu", label: "말로 쓰기: 이 프로세서에서는 못 함" },
  { state: "voice-capped", label: "말로 쓰기: 2분이 지나 거기까지 채움" },
  { state: "voice-busy", label: "말로 쓰기: 다른 창에서 듣는 중" },
  { state: "voice-ask", label: "Hide & Peek 작은 창: 🎤, 듣는 중, 채움 (mission-167)" },
  { state: "talk-listening", label: "대화모드: 듣는 중, 말하는 중인 글이 대화 끝에 · 대화 끝 esc (mission-167)" },
  { state: "talk-live", label: "대화모드: 맥 · 듣는 중, 확정 마디 검정 + 말하는 단어 회색 바로 보임 (mission-171)" },
  { state: "talk-converting", label: "대화모드: 말이 멈춰 글자로 바꾸는 중" },
  { state: "talk-answering", label: "대화모드: 보냄, 🎤 말로 표시 · 답하는 중" },
  { state: "talk-reading", label: "대화모드: 답을 읽는 중, 답 밑 🔊 읽는 중" },
  { state: "talk-no-voice", label: "대화모드: 읽어 줄 목소리가 없음 (Linux), 답은 화면에만" },
  { state: "talk-ask", label: "Hide & Peek 작은 창: 대화모드 읽는 중 · 말하면 멈춰요 · 끝 (mission-167)" },
] as const;

export type VoiceSceneState = (typeof VOICE_SCENES)[number]["state"];

const MODEL = { state: "ready", percent: null, reason: null, size_bytes: 574_041_195 } as const;
/** A waveform of someone talking. */
export const TALKING = Array.from({ length: LEVELS }, (_, index) => [0.02, 0.06, 0.12, 0.04, 0.09, 0.15, 0.03, 0.08][index % 8]!);
const PHRASES = ["어제 머지된 PR 중에", "윈도우에서 아직 확인 안 된 거"];

/** The store as the scene `state` draws the box `box`. */
export function voiceSceneState(state: VoiceSceneState, box: string, now: number): Partial<VoiceState> {
  const session = (phase: "listening" | "finishing", phrases: string[], live?: string) => ({ id: "scene", box, mode: "dictate" as const, phase, phrases, ...(live !== undefined ? { live } : {}), startedAt: now - 7_000 });
  switch (state) {
    case "voice-listening":
      return { model: MODEL, session: session("listening", PHRASES), levels: TALKING };
    case "voice-live":
      return { model: MODEL, session: session("listening", [PHRASES[0]!], "윈도우에서 아직 확인 안 된"), levels: TALKING };
    case "voice-live-denied":
      return { model: MODEL, session: session("listening", [PHRASES[0]!]), line: { box, kind: "live_denied" }, levels: TALKING };
    case "voice-finishing":
      return { model: MODEL, session: session("finishing", [...PHRASES, "정리해 줘"]) };
    case "voice-filled":
      return { model: MODEL, filled: { box, text: "윈도우에서 아직 확인 안 된 거 정리해 줘", id: 1 } };
    case "voice-model":
      return { model: { ...MODEL, state: "missing" }, line: { box, kind: "model" } };
    case "voice-downloading":
      return { model: { ...MODEL, state: "downloading", percent: 42 }, line: { box, kind: "model" } };
    case "voice-failed":
      return { model: { ...MODEL, state: "failed", reason: "network" }, line: { box, kind: "model" } };
    case "voice-loading":
      return { model: { ...MODEL, state: "loading" }, session: session("listening", []), levels: TALKING };
    case "voice-disk":
      return { model: { ...MODEL, state: "failed", reason: "disk" }, line: { box, kind: "model" } };
    case "voice-denied":
    case "voice-denied-mac":
    case "voice-denied-windows":
    case "voice-denied-linux":
      return { model: MODEL, line: { box, kind: "mic_denied" } };
    case "voice-missing":
      return { model: MODEL, line: { box, kind: "mic_missing" } };
    case "voice-stalled":
      return { model: MODEL, line: { box, kind: "stalled" } };
    case "voice-unfinished":
      return { model: MODEL, line: { box, kind: "unfinished" } };
    case "voice-cpu":
      return { model: null, line: { box, kind: "cpu_unsupported" } };
    case "voice-capped":
      return { model: MODEL, line: { box, kind: "capped" }, filled: { box, text: "두 분 넘게 말한 내용이 여기까지 채워졌어요", id: 2 } };
    case "voice-busy":
      return { model: MODEL, line: { box, kind: "busy" } };
    default:
      return { model: MODEL };
  }
}

/**
 * The desktop app a refusal scene stands in: the gallery is a browser page, so it takes the small window's mark
 * (`hideAsk`, which makes it a desktop page to the refusal's words) and the system's platform name. Gallery pages only.
 */
export function standInDesktop(state: VoiceSceneState): void {
  const platform = { "voice-denied-mac": "macOS", "voice-denied-windows": "Windows", "voice-denied-linux": "Linux" }[state as string];
  if (!platform) return;
  Object.assign(window, { hideAsk: {} });
  // The browser's own report comes before `navigator.platform` (`hostPlatform`).
  Object.defineProperty(navigator, "userAgentData", { value: { platform }, configurable: true });
  Object.defineProperty(navigator, "platform", { value: platform, configurable: true });
}

/** Seeds the window's dictation store for a scene, before the box it shows reads it. */
export function useVoiceScene(state: VoiceSceneState, box: string, now: number): void {
  useLayoutEffect(() => {
    useVoiceStore.setState(voiceSceneState(state, box, now));
  }, [state, box, now]);
}

/** A talk scene's state: what the window's dictation and talk stores hold for the box `box` that talks. */
export function talkSceneState(state: VoiceSceneState, box: string, now: number): { voice: Partial<VoiceState>; talk: TalkState | null } {
  const talk = (over: Partial<TalkState>): TalkState => ({ box, id: 1, converting: false, held: 0, awaiting: false, reading: null, voice: true, ...over });
  const turn = (phase: "listening" | "finishing", phrases: string[], live?: string) => ({ id: "scene", box, mode: "talk" as const, phase, phrases, ...(live !== undefined ? { live } : {}), startedAt: now - 4_000 });
  switch (state) {
    case "talk-listening":
      return { voice: { model: MODEL, session: turn("listening", ["163 CI 끝나면"]), levels: TALKING }, talk: talk({}) };
    case "talk-live":
      return { voice: { model: MODEL, session: turn("listening", ["163 CI 끝나면"], "바로 알려 줘"), levels: TALKING }, talk: talk({}) };
    case "talk-converting":
      return { voice: { model: MODEL, session: turn("finishing", ["163 CI 끝나면", "알려 줘"]), levels: TALKING }, talk: talk({ converting: true }) };
    case "talk-answering":
      return { voice: { model: MODEL, session: turn("listening", []), levels: QUIET_LEVELS }, talk: talk({}) };
    case "talk-reading":
    case "talk-ask":
      return { voice: { model: MODEL, session: turn("listening", []), levels: TALKING }, talk: talk({ reading: 2 }) };
    case "talk-no-voice":
      return { voice: { model: MODEL, session: turn("listening", []), levels: QUIET_LEVELS }, talk: talk({ voice: false }) };
    default:
      return { voice: { model: MODEL }, talk: null };
  }
}

const QUIET_LEVELS: number[] = Array.from({ length: LEVELS }, () => 0);

/** Seeds the window's dictation and talk stores for a talk scene, before the box it shows reads them. */
export function useTalkScene(state: VoiceSceneState, box: string, now: number): void {
  useLayoutEffect(() => {
    const { voice, talk } = talkSceneState(state, box, now);
    useVoiceStore.setState(voice);
    useTalkStore.setState({ talk });
  }, [state, box, now]);
}

/** The phone's bot box with its own recognizer and voice (mockup section 4): the phone gallery's `phone-bot-voice*` scenes. */
export const PHONE_VOICE_SCENES = [
  { state: "phone-bot-voice", label: "폰 말로 쓰기: 평소, 입력창 안 🎤 · 비었을 때 보내기 자리에 대화모드 (mission-167)" },
  { state: "phone-bot-voice-listening", label: "폰 말로 쓰기: 듣는 중, 한 단어씩 · 고치는 중인 끝 단어는 회색 · ✕ · 파형 · 시간 · ✓" },
  { state: "phone-bot-voice-filled", label: "폰 말로 쓰기: ✓ 뒤 입력창에 채움, 보내기는 사람이" },
  { state: "phone-bot-voice-denied", label: "폰 말로 쓰기: 마이크가 꺼짐, 켜는 곳 한 줄 (iPhone)" },
  { state: "phone-bot-voice-off-device", label: "폰 말로 쓰기: 기기 안에서 못 해 폰의 음성 인식이 소리를 들음, 한 줄" },
  { state: "phone-bot-voice-talk", label: "폰 대화모드: 듣는 중, 시트 · 앱을 닫거나 화면이 꺼지면 끝 · 대화 끝" },
  { state: "phone-bot-voice-reading", label: "폰 대화모드: 폰 목소리로 읽는 중, 말하면 멈춤" },
  { state: "phone-bot-voice-talk-off-device", label: "폰 대화모드: 폰의 음성 인식 서비스가 소리를 들음, 시트 안 한 줄" },
  { state: "phone-bot-voice-answering", label: "폰 대화모드: 보냄, 답하는 중" },
] as const;

export type PhoneVoiceSceneState = (typeof PHONE_VOICE_SCENES)[number]["state"];

/** The words a phone scene's box was filled with. */
export const PHONE_FILLED = "지금 리뷰 기다리는 PR 몇 개인지 알려 줘";

/** A stand-in for the phone app's recognizer that hears nothing, so a box draws 🎤 as in an app with `HideSpeech`; answers the way to take it back. */
export function phoneVoiceStandIn(): () => void {
  return installOwnVoice({ system: "ios", both: async () => true, start: async () => ({ onDevice: true }), stop: async () => "", cancel: async () => undefined, listen: () => () => undefined }, () => "ko-KR");
}

/** The phone's dictation and talk stores as the scene `state` draws the box `box`. */
export function phoneVoiceSceneState(state: PhoneVoiceSceneState, box: string, now: number): { voice: Partial<VoiceState>; talk: TalkState | null } {
  const talk = (over: Partial<TalkState>): TalkState => ({ box, id: 1, converting: false, held: 0, awaiting: false, reading: null, voice: true, ...over });
  const listening = (mode: "dictate" | "talk", phrases: string[]) => ({ id: "scene", box, mode, phase: "listening" as const, phrases, startedAt: now - 5_000, tentative: true });
  const voice: Partial<VoiceState> = { model: null, line: null, filled: null, session: null, levels: QUIET_LEVELS };
  switch (state) {
    case "phone-bot-voice-listening":
      return { voice: { ...voice, session: listening("dictate", ["지금 리뷰 기다리는 PR 몇"]), levels: TALKING }, talk: null };
    case "phone-bot-voice-denied":
      return { voice: { ...voice, line: { box, kind: "mic_denied" } }, talk: null };
    case "phone-bot-voice-off-device":
      return { voice: { ...voice, session: listening("dictate", ["오늘 일정"]), levels: TALKING, line: { box, kind: "off_device" } }, talk: null };
    case "phone-bot-voice-talk":
      return { voice: { ...voice, session: listening("talk", ["지금 리뷰 기다리는"]), levels: TALKING }, talk: talk({}) };
    case "phone-bot-voice-talk-off-device":
      return { voice: { ...voice, session: listening("talk", []), levels: TALKING, line: { box, kind: "off_device" } }, talk: talk({}) };
    case "phone-bot-voice-reading":
      return { voice: { ...voice, session: listening("talk", []), levels: TALKING }, talk: talk({ reading: 2 }) };
    case "phone-bot-voice-answering":
      return { voice: { ...voice, session: listening("talk", []) }, talk: talk({ awaiting: true }) };
    default:
      return { voice, talk: null };
  }
}

/** Seeds the phone's voice stores for a scene, mounted with the box it shows so it seeds again after that box's first effects. */
export function usePhoneVoiceScene(state: PhoneVoiceSceneState | null, box: string, now: number): void {
  useLayoutEffect(() => {
    if (state === null) return;
    const { voice, talk } = phoneVoiceSceneState(state, box, now);
    useVoiceStore.setState(voice);
    useTalkStore.setState({ talk });
    return () => {
      useTalkStore.setState({ talk: null });
      useVoiceStore.setState({ session: null, line: null, filled: null });
    };
  }, [state, box, now]);
}
