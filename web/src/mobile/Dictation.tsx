// Dictation in a phone's message box (docs/ui-behavior/voice-input.md, On the phone): what a bot's box, an agent's reply field and
// the start sheet share. The words go after what is written, unsent; the parts are the desktop box's at the phone's size. Only an
// app with its own recognizer dictates, so a box elsewhere draws none of it.

import type { ReactNode } from "react";
import { VoiceBar, VoiceButton, VoiceWords, voiceLine, Waveform } from "../components/desk/voice-parts";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { clearVoiceLine, hasOwnVoice, prewarmVoice, useVoiceStore } from "../voice/dictation";
import type { TalkSend } from "../voice/talk";
import { useVoiceBox, type VoiceBox } from "../voice/useVoiceBox";

export type PhoneDictation = VoiceBox & {
  /** The line under the box in words, if one stands. */
  spoken: { words: ReactNode; warns: boolean } | null;
  /** The box's words were typed: a line about an earlier press goes. */
  typed: () => void;
  /** The box took the keyboard: the computer gets its model ready for a press. */
  warm: () => void;
};

const nothing = () => undefined;

/** The box `key`'s dictation over its words (`read`, `write`), or null where the box or the app does not dictate; `send` is talk mode's. */
export function usePhoneDictation(key: string | null, read: () => string, write: (text: string) => void, send?: TalkSend): PhoneDictation | null {
  const { t, i18n } = useInterfaceTranslation();
  const own = hasOwnVoice() ? key : null;
  const box = useVoiceBox(own, (words) => {
    const now = read();
    write(now && !/\s$/u.test(now) ? `${now} ${words}` : `${now}${words}`);
  }, send);
  if (!box || own === null) return null;
  return { ...box, spoken: box.line ? voiceLine(box.line, null, { onDownload: nothing, onCancelDownload: nothing }, t, i18n.language) : null, typed: () => clearVoiceLine(own), warm: prewarmVoice };
}

/** 🎤 beside the send; `sending` keeps words from being spoken into a box about to be emptied. */
export function DictateButton({ dictation, sending = false }: { dictation: PhoneDictation; sending?: boolean }) {
  return <VoiceButton size="phone" chord={null} on={false} downloading={null} disabled={sending} onPress={dictation.press} />;
}

/** The sound's loudness as the microphone hears it, for the listening row. */
function HeardWave() {
  const levels = useVoiceStore((s) => s.levels);
  return <Waveform levels={levels} />;
}

/** ✕, the time and ✓ while the box listens, in the place of its controls. */
export function DictationBar({ dictation }: { dictation: PhoneDictation }) {
  return dictation.session ? <VoiceBar size="phone" session={dictation.session} wave={<HeardWave />} onStop={dictation.stop} onCancel={dictation.cancel} /> : null;
}

/** The words heard and their bar in a reply field's place, in its shape (`Composer`), while it listens. */
export function DictationBox({ dictation }: { dictation: PhoneDictation }) {
  return dictation.session ? (
    <div className="flex min-w-0 flex-col rounded-(--spacing-xl) border border-input bg-input" data-phone-voice-box={dictation.session.phase}>
      <VoiceWords session={dictation.session} className="min-h-(--size-touch-target) px-lg py-sm text-subhead" />
      <div className="relative -mt-xs flex min-h-(--size-touch-target) items-center pr-xxs pb-xxs pl-sm"><DictationBar dictation={dictation} /></div>
    </div>
  ) : null;
}

/** The line under the box: what a press ran into, or what it only tells. */
export function DictationLine({ dictation, className }: { dictation: PhoneDictation | null; className?: string }) {
  if (!dictation?.spoken) return null;
  return <p role="status" className={cn("break-keep text-body", dictation.spoken.warns ? "text-warning" : "text-muted-foreground", className)} data-phone-voice-line={dictation.line ?? undefined}>{dictation.spoken.words}</p>;
}
