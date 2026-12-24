// A message box's side of dictation (`dictation.ts`): what the box `key` draws of the window's one session and its
// line, the chord that toggles it there, and the text a finished session leaves, handed to `fill` once.

import { useEffect, useRef } from "react";
import { useShallow } from "zustand/react/shallow";
import { keySystem } from "../host";
import { askPage } from "../hostAsk";
import { screenShortcuts } from "../shortcutLabels";
import { chordEquals, chordFromEvent, displayChord, hostChord, resolvedRegistry, storedBindings, type Chord } from "../shortcuts";
import { useShellStore } from "../store";
import type { VoiceModel } from "../snapshot";
import { cancelVoice, cancelVoiceModelDownload, downloadVoiceModel, hasOwnVoice, pressVoice, readVoiceModel, releaseVoiceBox, stopVoice, takeVoiceText, useVoiceStore, type VoiceLineKind, type VoiceSession } from "./dictation";
import { microphoneSupported } from "./microphone";
import { endTalk, startTalk, useTalkPort, useTalkStore, type TalkSend, type TalkState } from "./talk";
import { TALK_OFFERED } from "./talkOffer";

/** The chord pressed again within this long is its second press, which turns talk mode on; one press stays dictation. */
export const CHORD_TWICE_MS = 450;

/** This box's talk while it talks: its state and the turn's words heard so far (`talkPhase` says what its bar shows). */
export type TalkBox = { session: VoiceSession | null; state: TalkState };

export type VoiceBox = {
  /** This box's dictation, while it listens or finishes; null when it has none (another box's, or a talk, is not it). */
  session: VoiceSession | null;
  /** This box's talk, while it talks; null otherwise. */
  talk: TalkBox | null;
  /** Whether this box offers talk mode (it sends turns, `useVoiceBox`'s `send`). */
  talks: boolean;
  /** The line under this box, if one stands. */
  line: VoiceLineKind | null;
  model: VoiceModel | null;
  /** The chord as this system writes it (`⇧⌘S`), or null when the operator bound none. */
  chord: string | null;
  /** Whether a key press is the chord. */
  isChord: (event: { code: string; metaKey: boolean; ctrlKey: boolean; altKey: boolean; shiftKey: boolean }) => boolean;
  press: () => void;
  /** The chord in this box: dictation, or, pressed twice, talk mode; during a talk it ends it. */
  chordPress: () => void;
  /** The waveform: talk mode on. */
  talkPress: () => void;
  endTalk: () => void;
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
  const small = askPage();
  const { registry, host } = small ? { ...resolvedRegistry(storedBindings(uiState, "electron"), "electron", keySystem()), host: "electron" as const } : screenShortcuts(uiState);
  const command = registry.find((one) => one.id === "voice_input");
  return command ? hostChord(command, host) : null;
}

/** When and where the chord was last pressed, for its second press, and whether that press ended a talk. */
let lastChord: { box: string; at: number; ended: boolean } | null = null;

/**
 * The box `key`'s dictation, and its talk mode when it sends turns (`send`, the box's send of spoken words), or null where
 * the page cannot record (no key, or no microphone interface and no recognizer of the device's own).
 */
export function useVoiceBox(key: string | null | undefined, fill: (text: string) => void, send?: TalkSend): VoiceBox | null {
  const can = Boolean(key) && (hasOwnVoice() || microphoneSupported());
  const box = key ?? "";
  useTalkPort(can ? box : null, send);
  const talkState = useTalkStore((s) => (s.talk?.box === box ? s.talk : null));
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
  // A box talks when it has a way to send a spoken turn and talk mode is offered at all (`TALK_OFFERED`).
  const talks = TALK_OFFERED && send !== undefined;
  const talk = talkState ? { session: session?.mode === "talk" ? session : null, state: talkState } : null;
  return {
    session: session?.mode === "dictate" ? session : null,
    talk,
    talks,
    line,
    model,
    chord: chord ? displayChord(chord, keySystem()) : null,
    isChord: (event) => chord !== null && chordEquals(chordFromEvent(event), chord),
    press: () => pressVoice(box),
    chordPress: () => {
      const now = Date.now();
      const recent = lastChord?.box === box && now - lastChord.at <= CHORD_TWICE_MS ? lastChord : null;
      // A talk ends at the chord; the chord's second press of the pair that ended it does nothing, so pressing twice
      // during a talk, the way it began, ends it once rather than ending and starting it again.
      if (talkState) {
        lastChord = { box, at: now, ended: true };
        return endTalk();
      }
      if (recent?.ended) {
        lastChord = null;
        return;
      }
      lastChord = recent ? null : { box, at: now, ended: false };
      if (recent && talks) return startTalk(box);
      pressVoice(box);
    },
    talkPress: () => startTalk(box),
    endTalk,
    stop: stopVoice,
    cancel: cancelVoice,
    download: downloadVoiceModel,
    cancelDownload: cancelVoiceModelDownload,
  };
}
