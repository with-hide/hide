// Dictation's states in the gallery (docs/ui-behavior/voice-input.md, mockup sections 1, 2 and 5): each scene is a
// page of its own, so it seeds the window's one dictation store with the state it shows and no microphone opens.

import { useLayoutEffect } from "react";
import { LEVELS, useVoiceStore, type VoiceState } from "../voice/dictation";

export const VOICE_SCENES = [
  { state: "voice-idle", label: "말로 쓰기: 평소, 📎 옆 🎤 (mission-167)" },
  { state: "voice-listening", label: "말로 쓰기: 듣는 중, 마디마다 글자 · 말하는 마디는 ··· · 파형 · 시간 · 취소 esc · 다 말했어요 ↵" },
  { state: "voice-finishing", label: "말로 쓰기: 다 말했어요 뒤, 마지막 말 글자로 바꾸는 중" },
  { state: "voice-filled", label: "말로 쓰기: 커서 자리에 채움, 채운 곳만 잠깐 칠함, 보내기는 사람이" },
  { state: "voice-model", label: "말로 쓰기: 처음 누름, 모델 받기 한 줄" },
  { state: "voice-downloading", label: "말로 쓰기: 모델 받는 중, 🎤 밑 진행 막대와 한 줄" },
  { state: "voice-failed", label: "말로 쓰기: 모델을 못 받음, 다시 받기" },
  { state: "voice-denied", label: "말로 쓰기: 마이크가 꺼짐, 켜는 곳 한 줄" },
  { state: "voice-busy", label: "말로 쓰기: 다른 창에서 듣는 중" },
  { state: "voice-ask", label: "Hide & Peek 작은 창: 🎤, 듣는 중, 채움 (mission-167)" },
] as const;

export type VoiceSceneState = (typeof VOICE_SCENES)[number]["state"];

const MODEL = { state: "ready", percent: null, reason: null, size_bytes: 574_041_195 } as const;
/** A waveform of someone talking. */
export const TALKING = Array.from({ length: LEVELS }, (_, index) => [0.02, 0.06, 0.12, 0.04, 0.09, 0.15, 0.03, 0.08][index % 8]!);
const PHRASES = ["어제 머지된 PR 중에", "윈도우에서 아직 확인 안 된 거"];

/** The store as the scene `state` draws the box `box`. */
export function voiceSceneState(state: VoiceSceneState, box: string, now: number): Partial<VoiceState> {
  const session = (phase: "listening" | "finishing", phrases: string[]) => ({ id: "scene", box, phase, phrases, startedAt: now - 7_000 });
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
    case "voice-denied":
      return { model: MODEL, line: { box, kind: "mic_denied" } };
    case "voice-busy":
      return { model: MODEL, line: { box, kind: "busy" } };
    default:
      return { model: MODEL };
  }
}

/** Seeds the window's dictation store for a scene, before the box it shows reads it. */
export function useVoiceScene(state: VoiceSceneState, box: string, now: number): void {
  useLayoutEffect(() => {
    useVoiceStore.setState(voiceSceneState(state, box, now));
  }, [state, box, now]);
}
