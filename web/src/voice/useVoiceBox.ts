// A message box's side of dictation (`dictation.ts`): what the box `key` draws of the window's one session and its
// line, the chord that toggles it there, and the text a finished session leaves, handed to `fill` once.

import { useEffect, useRef } from "react";
import { useShallow } from "zustand/react/shallow";
import { keySystem } from "../host";
import { screenShortcuts } from "../shortcutLabels";
import { chordEquals, chordFromEvent, displayChord, hostChord, resolvedRegistry, storedBindings, type Chord } from "../shortcuts";
import { useShellStore } from "../store";
import type { VoiceModel } from "../snapshot";
import { cancelVoice, cancelVoiceModelDownload, downloadVoiceModel, pressVoice, readVoiceModel, releaseVoiceBox, stopVoice, takeVoiceText, useVoiceStore, type VoiceLineKind, type VoiceSession } from "./dictation";
import { microphoneSupported } from "./microphone";

export type VoiceBox = {
  /** This box's session, while it listens or finishes; null when it has none (another box's is not its). */
  session: VoiceSession | null;
  /** The line under this box, if one stands. */
  line: VoiceLineKind | null;
  model: VoiceModel | null;
  /** The chord as this system writes it (`⇧⌘S`), or null when the operator bound none. */
  chord: string | null;
  /** Whether a key press is the chord. */
  isChord: (event: { code: string; metaKey: boolean; ctrlKey: boolean; altKey: boolean; shiftKey: boolean }) => boolean;
  press: () => void;
  stop: () => void;
  cancel: () => void;
  download: () => void;
  cancelDownload: () => void;
};

/**
 * The chord that toggles dictation where a box holds the keyboard: the shortcut registry's `voice_input` as this
 * screen runs it, the stored set applied. The small window of Hide & Peek is a page of the desktop app without its
 * window bridge, so it reads the desktop's set too.
 */
export function voiceChord(uiState: Parameters<typeof screenShortcuts>[0]): Chord | null {
  const small = typeof window !== "undefined" && "hideAsk" in window;
  const { registry, host } = small ? { ...resolvedRegistry(storedBindings(uiState, "electron"), "electron", keySystem()), host: "electron" as const } : screenShortcuts(uiState);
  const command = registry.find((one) => one.id === "voice_input");
  return command ? hostChord(command, host) : null;
}

/** The box `key`'s dictation, or null where the page cannot record (no key, or no microphone interface). */
export function useVoiceBox(key: string | null | undefined, fill: (text: string) => void): VoiceBox | null {
  const can = Boolean(key) && microphoneSupported();
  const box = key ?? "";
  const { session, line, model, filled } = useVoiceStore(
    useShallow((s) => ({
      session: s.session?.box === box ? s.session : null,
      line: s.line?.box === box ? s.line.kind : null,
      model: s.model,
      filled: s.filled?.box === box ? s.filled : null,
    })),
  );
  const live = useShellStore((s) => s.connection === "live");
  const uiState = useShellStore((s) => s.rest?.ui_state);
  const latestFill = useRef(fill);
  latestFill.current = fill;
  // The model's state is read once a box that dictates shows on a live connection, so the first press knows it.
  useEffect(() => {
    if (can && live) readVoiceModel();
  }, [can, live]);
  // A box that goes ends what it started.
  useEffect(() => (can ? () => releaseVoiceBox(box) : undefined), [can, box]);
  useEffect(() => {
    if (!filled) return;
    takeVoiceText(filled.id);
    latestFill.current(filled.text);
  }, [filled]);
  if (!can) return null;
  const chord = voiceChord(uiState);
  return {
    session,
    line,
    model,
    chord: chord ? displayChord(chord, keySystem()) : null,
    isChord: (event) => chord !== null && chordEquals(chordFromEvent(event), chord),
    press: () => pressVoice(box),
    stop: stopVoice,
    cancel: cancelVoice,
    download: downloadVoiceModel,
    cancelDownload: cancelVoiceModelDownload,
  };
}
