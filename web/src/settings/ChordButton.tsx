import { useEffect, useState, type KeyboardEvent, type ReactNode } from "react";
import { Button } from "../components/ui/button";
import { keySystem } from "../host";
import { useInterfaceTranslation } from "../i18n/client";
import { composingKey } from "../keys";
import { chordFromEvent, type BindingProblem, type Chord } from "../shortcuts";
import type { ChordRefusal } from "../shortcutLabels";
import { useUiStore } from "../ui";

/**
 * A chord that is its own control, as Settings › Shortcuts and Settings › Labs draw it: pressing it (or Enter on it) waits
 * for the next chord, which `check` judges and `onChord` applies at once; Escape cancels and keeps the old one (B61).
 * While it waits the window's own shortcuts stand aside (`recordingShortcut`), and `onRefused` hears why a chord was
 * not taken, or null when a new recording starts or ends without one; `onRecording` hears it start and end, in the
 * same handler as the press that starts or ends it, after `onRefused` and `onChord`.
 */
export function ChordButton({
  shows,
  ariaLabel,
  recordAria,
  check,
  onChord,
  onRefused,
  onRecording,
  ...data
}: {
  shows: ReactNode;
  ariaLabel: string;
  recordAria: string;
  check: (chord: Chord) => BindingProblem | null;
  onChord: (chord: Chord) => void;
  onRefused: (refusal: ChordRefusal | null) => void;
  onRecording?: (recording: boolean) => void;
} & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  const [recording, setRecording] = useState(false);
  const setRecordingFlag = useUiStore((s) => s.setRecordingShortcut);
  useEffect(() => {
    if (!recording) return;
    setRecordingFlag(true);
    return () => setRecordingFlag(false);
  }, [recording, setRecordingFlag]);
  const stop = () => {
    setRecording(false);
    onRecording?.(false);
  };
  const record = (event: KeyboardEvent<HTMLButtonElement>) => {
    // IME composition and lone modifiers are not chords; the recorder waits.
    if (composingKey(event)) return;
    if (["Meta", "Alt", "Shift", "Control", "CapsLock"].includes(event.key)) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape" && !event.metaKey && !event.altKey && !event.ctrlKey) {
      onRefused(null);
      stop();
      return;
    }
    const chord = chordFromEvent(event.nativeEvent);
    // AltGr types a character on Windows and Linux layouts (Windows reports it
    // as Ctrl+Alt), so a key pressed with it is never a chord, as the window
    // listener already treats it.
    const reason: ChordRefusal | null = keySystem() === "pc" && event.nativeEvent.getModifierState?.("AltGraph") ? "altgr" : check(chord);
    onRefused(reason);
    if (!reason) onChord(chord);
    stop();
  };
  return (
    <Button
      variant={recording ? "default" : "secondary"}
      size="sm"
      aria-label={recording ? recordAria : ariaLabel}
      onKeyDown={recording ? record : undefined}
      onBlur={() => {
        if (recording) stop();
      }}
      onClick={() => {
        onRefused(null);
        if (recording) return;
        setRecording(true);
        onRecording?.(true);
      }}
      {...data}
    >
      {recording ? t("settings.shortcuts.pressChord") : shows}
    </Button>
  );
}
