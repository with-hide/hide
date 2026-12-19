// Dictation's states in the gallery (docs/ui-behavior/voice-input.md, mockup sections 1, 2 and 5): each scene is a
// page of its own, so it seeds the window's one dictation store with the state it shows and no microphone opens.

import { useLayoutEffect } from "react";
import { LEVELS, useVoiceStore, type VoiceState } from "../voice/dictation";
import { useTalkStore, type TalkState } from "../voice/talk";

export const VOICE_SCENES = [
  { state: "voice-idle", label: "말로 쓰기: 평소, 📎 옆 🎤 (mission-167)" },
  { state: "voice-listening", label: "말로 쓰기: 듣는 중, 마디마다 글자 · 말하는 마디는 ··· · 파형 · 시간 · 취소 esc · 다 말했어요 ↵" },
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
  const session = (phase: "listening" | "finishing", phrases: string[]) => ({ id: "scene", box, mode: "dictate" as const, phase, phrases, startedAt: now - 7_000 });
  switch (state) {
    case "voice-listening":
      return { model: MODEL, session: session("listening", PHRASES), levels: TALKING };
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
  const talk = (over: Partial<TalkState>): TalkState => ({ box, since: now - 60_000, converting: false, held: 0, awaiting: false, reading: null, voice: true, ...over });
  const turn = (phase: "listening" | "finishing", phrases: string[]) => ({ id: "scene", box, mode: "talk" as const, phase, phrases, startedAt: now - 4_000 });
  switch (state) {
    case "talk-listening":
      return { voice: { model: MODEL, session: turn("listening", ["163 CI 끝나면"]), levels: TALKING }, talk: talk({}) };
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
