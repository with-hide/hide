// Dictation's parts in a message box (`DeskComposer`, docs/ui-behavior/voice-input.md): 🎤 with the model's download
// under it, the words heard so far, the listening row (its dot, the sound's waveform, the time, `취소 esc` and `다 말했어요
// ↵`), the finishing row, and the one line under the box; and talk mode's: the waveform button before send, the talk
// bar in the box's place, the turn being spoken in the conversation and `읽는 중` under the answer read; and the phone's
// forms of them at its size (`size="phone"`), its talk being a sheet over the conversation (`TalkSheet`). They take plain
// values, so the gallery draws each state.

import { AudioLinesIcon, CheckIcon, DownloadIcon, LoaderCircleIcon, MicIcon, Volume1Icon, Volume2Icon, XIcon } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { hostBridge, hostPlatform } from "../../host";
import { remoteBridge } from "../../remoteView";
import { askPage } from "../../hostAsk";
import { useInterfaceTranslation } from "../../i18n/client";
import { formatBytes } from "../../i18n/format";
import { requireInterfaceLanguage } from "../../i18n/locale";
import type { MessageKey } from "../../i18n/catalogs";
import { cn } from "../../lib/utils";
import type { VoiceModel } from "../../snapshot";
import type { VoiceLineKind, VoiceSession } from "../../voice/dictation";
import { ownVoiceSystem } from "../../voice/onDevice";
import type { TalkPhase } from "../../voice/talk";
import { Button } from "../ui/button";
import { Kbd } from "../ui/kbd";
import { Sheet, SheetContent, SheetDescription, SheetTitle } from "../ui/sheet";
import { Hint } from "../ui/tooltip";

/**
 * 🎤, after 📎 in the box's bar or before send in the one-line box: pressed while its session or its model's line stands,
 * with the model's download as a thin band under the icon. In a box that talks its hint adds that the chord twice is talk
 * mode (`twice`).
 */
export function VoiceButton({ chord, on, downloading, twice = false, size = "desktop", disabled, onPress }: { chord: string | null; on: boolean; downloading: number | null; twice?: boolean; /** The phone's: a round touch target with no hover hint. */ size?: "desktop" | "phone"; /** Off on the phone while what was written is on its way, which takes the box's words with it. */ disabled?: boolean; onPress: () => void }) {
  const { t } = useInterfaceTranslation();
  if (size === "phone") {
    return (
      <Button variant="ghost" size="icon" type="button" className="size-(--size-touch-target) shrink-0 rounded-full text-muted-foreground" aria-label={t("voice.button")} disabled={disabled} onClick={onPress} data-voice-button="true">
        <MicIcon aria-hidden="true" className="size-(--size-icon-lg)" />
      </Button>
    );
  }
  return (
    <Hint label={t("voice.button")} shortcut={chord ? (twice ? `${chord} · ${t("voice.twice")}` : chord) : undefined}>
      <Button variant="ghost" size="icon-sm" className={cn("relative", on ? "bg-secondary text-foreground" : "text-muted-foreground")} aria-label={t("voice.button")} aria-pressed={on} onClick={onPress} data-voice-button={on ? "on" : "true"}>
        <MicIcon />
        {downloading !== null ? (
          <span className="absolute inset-x-xs bottom-xxs h-(--size-hairline) overflow-hidden rounded-full bg-border" role="progressbar" aria-label={t("voice.model.downloading", { percent: downloading })} aria-valuemin={0} aria-valuemax={100} aria-valuenow={downloading} data-voice-download={downloading}>
            <span className="block h-full rounded-full bg-muted-foreground" style={{ width: `${downloading}%` }} />
          </span>
        ) : null}
      </Button>
    </Hint>
  );
}

/** The phrase being spoken: three dots that light one after another, on the working dot's breath. */
function Speaking() {
  return (
    <span aria-hidden="true" className="ml-xs inline-flex gap-xxs align-middle" data-voice-speaking="true">
      {[0, 1, 2].map((dot) => (
        <span key={dot} className="size-xs rounded-full bg-muted-foreground motion-safe:animate-working-pulse" style={{ animationDelay: `calc(var(--motion-working-pulse) * ${dot / 6}s)` }} />
      ))}
    </span>
  );
}

/**
 * The words heard so far: confirmed phrases solid (`text-foreground`), followed by either live on-device words in grey
 * (`text-subtle-foreground`, macOS) while the person speaks, the phone's last word muted while it may still revise it
 * (`tentative`), or three breathing dots (`···`) when only confirmed phrases are shown.
 */
export function VoiceWords({ session, className }: { session: VoiceSession; className?: string }) {
  const { t } = useInterfaceTranslation();
  const said = session.phrases.filter(Boolean).join(" ");
  const live = session.live?.trim() ?? "";
  const cut = !live && session.tentative ? said.search(/\S+$/u) : -1;
  const firm = cut > 0 ? said.slice(0, cut) : cut === 0 ? "" : said;
  const soft = cut >= 0 ? said.slice(cut) : "";
  const spoken = [said, live].filter(Boolean).join(" ");
  return (
    <p className={cn("break-keep text-foreground", className)} aria-live="polite" aria-label={spoken || t("voice.listening")} data-voice-words={session.phrases.length}>
      {firm ? <span>{firm}</span> : null}
      {live ? (
        <>
          {firm ? " " : null}
          <span className="text-subtle-foreground" data-voice-live="true">{live}</span>
        </>
      ) : soft ? (
        <span className="text-muted-foreground" data-voice-tentative="true">{soft}</span>
      ) : (
        <Speaking />
      )}
    </p>
  );
}

/** The listening dot: lime, breathing while the microphone is open. */
export function ListeningDot() {
  return <span aria-hidden="true" className="size-sm shrink-0 rounded-full bg-primary motion-safe:animate-working-pulse" data-voice-dot="true" />;
}

/** The sound's loudness over the last frames, one bar each, as tall as it was loud; `tall` is the talk bar's, the mockup's 24 px. */
export function Waveform({ levels, tall = false }: { levels: readonly number[]; tall?: boolean }) {
  return (
    <span aria-hidden="true" className={cn("flex shrink-0 items-center gap-xxs", tall ? "h-xl" : "h-lg")} data-voice-wave="true">
      {levels.map((level, index) => (
        // A whisper still shows, a shout fills the row; speech's loudness is far under 1, so it is lifted first.
        <span key={index} className="w-xxs shrink-0 rounded-full bg-foreground transition-[height]" style={{ height: `${Math.round(15 + 85 * Math.min(1, Math.sqrt(level) * 2.5))}%` }} />
      ))}
    </span>
  );
}

/** Minutes and seconds since `since`, counted each second. */
function Clock({ since }: { since: number }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, []);
  const seconds = Math.max(0, Math.floor((now - since) / 1000));
  return <span className="text-caption tabular-nums text-muted-foreground" data-voice-clock={seconds}>{`${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`}</span>;
}

/** `다 말했어요 ↵`: the lime press that ends the listening; `compact`, the one-line box's, is its check and ↵ alone. */
export function VoiceStop({ compact = false, onStop }: { compact?: boolean; onStop: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <Button variant="default" size="sm" className="shrink-0 gap-xs rounded-full" aria-label={t("voice.stop")} onClick={onStop} data-voice-stop="true">
      <CheckIcon />
      {compact ? null : t("voice.stop")}
      <span aria-hidden="true" className="font-normal opacity-(--opacity-dimmed)">↵</span>
    </Button>
  );
}

/** The box's bar while it dictates: listening, its dot, waveform, time, `취소 esc` and the stop; finishing, the spinner and its words. */
export function VoiceBar({ session, wave, size = "desktop", onStop, onCancel }: { session: VoiceSession; /** The waveform, `Waveform` with the levels heard. */ wave: ReactNode; /** The phone's: ✕ first, then the dot, the waveform and the time, and a round lime ✓ at the end. */ size?: "desktop" | "phone"; onStop: () => void; /** ✕, the phone's way to cancel, which has no esc. */ onCancel?: () => void }) {
  const { t } = useInterfaceTranslation();
  if (size === "phone" && session.phase !== "finishing") {
    return (
      <div className="flex min-w-0 flex-1 items-center gap-sm" data-voice-bar={session.phase}>
        <Button variant="ghost" size="icon" type="button" className="-ml-xs size-(--size-touch-target) shrink-0 rounded-full text-muted-foreground" aria-label={t("voice.cancel")} onClick={onCancel} data-voice-cancel="true">
          <XIcon aria-hidden="true" className="size-(--size-icon-lg)" />
        </Button>
        <ListeningDot />
        {wave}
        <Clock since={session.startedAt} />
        <Button variant="default" size="icon" type="button" className="ml-auto size-(--size-touch-target) shrink-0 rounded-full" aria-label={t("voice.stop")} onClick={onStop} data-voice-stop="true">
          <CheckIcon aria-hidden="true" className="size-(--size-icon-lg)" />
        </Button>
      </div>
    );
  }
  if (session.phase === "finishing") {
    return (
      <div role="status" className="flex h-(--size-control-compact) min-w-0 items-center gap-xs text-caption text-muted-foreground" data-voice-bar="finishing">
        <LoaderCircleIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 motion-safe:animate-spin" />
        <span className="truncate">{t("voice.finishing")}</span>
      </div>
    );
  }
  return (
    <div className="flex min-w-0 flex-1 items-center gap-sm" data-voice-bar={session.phase}>
      <ListeningDot />
      {wave}
      <Clock since={session.startedAt} />
      <span className="ml-xs flex shrink-0 items-center gap-xs text-caption text-muted-foreground">
        {t("voice.cancel")}
        <Kbd aria-hidden="true" className="text-micro">esc</Kbd>
      </span>
      <span className="ml-auto" />
      <VoiceStop onStop={onStop} />
    </div>
  );
}

/** Which system's settings the microphone's refusal names. */
function deniedKey(): MessageKey {
  // The phone app's own recognizer: its settings.
  const phone = ownVoiceSystem();
  if (phone) return phone === "ios" ? "voice.mic.deniedIos" : "voice.mic.deniedAndroid";
  // The desktop app's pages: its window, another machine's screen in it, and the small window of Hide & Peek.
  const desktop = hostBridge() !== null || remoteBridge() !== null || askPage();
  if (!desktop) return "voice.mic.deniedBrowser";
  const platform = hostPlatform();
  if (/mac|darwin/i.test(platform)) return "voice.mic.deniedMac";
  if (/win/i.test(platform)) return "voice.mic.deniedWindows";
  return "voice.mic.deniedLinux";
}

const LINE_WORDS: Record<Exclude<VoiceLineKind, "model" | "mic_denied" | "off_device">, MessageKey> = {
  speech_denied: "voice.phone.speechDenied",
  recognizer_missing: "voice.phone.missing",
  offline: "voice.phone.offline",
  mic_missing: "voice.mic.missing",
  live_denied: "voice.live.deniedMac",
  unfinished: "voice.unfinished",
  stalled: "voice.stalled",
  cpu_unsupported: "voice.cpu",
  busy: "voice.busy",
  talking: "voice.talking",
  capped: "voice.capped",
};

/** The line under the box: what it says and whether it warns (`notice`) or only tells (`hint`). */
export function voiceLine(kind: VoiceLineKind, model: VoiceModel | null, actions: { onDownload: () => void; onCancelDownload: () => void }, t: ReturnType<typeof useInterfaceTranslation>["t"], language: string): { words: ReactNode; warns: boolean } | null {
  if (kind === "mic_denied") return { words: t(deniedKey()), warns: true };
  // Only tells: the phone's own service hears the sound, never the computer.
  if (kind === "off_device") return { words: t(ownVoiceSystem() === "ios" ? "voice.phone.offDeviceIos" : "voice.phone.offDeviceAndroid"), warns: false };
  if (kind !== "model") return { words: t(LINE_WORDS[kind]), warns: kind !== "capped" && kind !== "live_denied" };
  if (model === null) return null;
  if (model.state === "downloading") {
    return {
      warns: false,
      words: (
        <span className="flex flex-wrap items-center gap-x-xs" data-voice-line-model="downloading">
          <span>{t("voice.model.downloading", { percent: model.percent ?? 0 })}</span>
          <span aria-hidden="true">·</span>
          <Button variant="text" size="inline" className="text-foreground" onClick={actions.onCancelDownload} data-voice-download-cancel="true">{t("voice.cancel")}</Button>
        </span>
      ),
    };
  }
  if (model.state === "ready" || model.state === "loading") return null;
  const failed = model.state === "failed";
  // An about-size: the mockup's `약 550MB`, rounded to ten megabytes rather than the file's exact count.
  const step = 10 * 1024 * 1024;
  const size = formatBytes(requireInterfaceLanguage(language), Math.round(model.size_bytes / step) * step);
  return {
    warns: failed,
    words: (
      <span className="flex flex-wrap items-center gap-x-sm" data-voice-line-model={model.state}>
        <span>{failed ? t(model.reason === "disk" ? "voice.model.disk" : "voice.model.failed") : t("voice.model.get", { size })}</span>
        <Button variant="text" size="inline" className="gap-xxs font-medium text-foreground" onClick={actions.onDownload} data-voice-download-press="true">
          {failed ? null : <DownloadIcon className="size-(--size-icon-sm)" />}
          {t(failed ? "voice.model.retry" : "voice.model.getButton")}
        </Button>
      </span>
    ),
  };
}

/** The waveform, talk mode's button, just before send: the chord pressed twice does the same. */
export function TalkButton({ chord, size = "desktop", onPress }: { chord: string | null; /** The phone's: a round touch target in send's place while the box is empty. */ size?: "desktop" | "phone"; onPress: () => void }) {
  const { t } = useInterfaceTranslation();
  if (size === "phone") {
    return (
      <Button variant="secondary" size="icon" type="button" className="size-(--size-touch-target) shrink-0 rounded-full" aria-label={t("voice.talk.button")} onClick={onPress} data-talk-button="true">
        <AudioLinesIcon aria-hidden="true" className="size-(--size-icon-lg)" />
      </Button>
    );
  }
  return (
    <Hint label={t("voice.talk.button")} shortcut={chord ? t("voice.talk.chordTwice", { chord }) : undefined}>
      <Button variant="ghost" size="icon-sm" className="text-muted-foreground" aria-label={t("voice.talk.button")} onClick={onPress} data-talk-button="true">
        <AudioLinesIcon />
      </Button>
    </Hint>
  );
}

const PHASE_WORDS: Record<TalkPhase, MessageKey> = {
  listening: "voice.talk.listening",
  converting: "voice.talk.converting",
  answering: "voice.talk.answering",
  reading: "voice.talk.reading",
};

/**
 * The talk bar in the box's place: the state with its mark (the lime dot breathing while it listens or reads, a spinner
 * while it waits), the sound's waveform, quiet while it waits, and `대화 끝 esc`; `compact`, the one-line box's, is the
 * dot, the state, the waveform and `끝`.
 */
export function TalkBar({ phase, wave, compact = false, onEnd }: { phase: TalkPhase; /** The waveform, `Waveform` with the levels heard. */ wave: ReactNode; compact?: boolean; onEnd: () => void }) {
  const { t } = useInterfaceTranslation();
  const waits = phase === "converting" || phase === "answering";
  return (
    <div className={cn("flex min-w-0 flex-1 items-center", compact ? "gap-sm" : "gap-md")} data-talk-bar={phase}>
      {waits ? <LoaderCircleIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground motion-safe:animate-spin" /> : <ListeningDot />}
      <span role="status" className="shrink-0 text-body font-medium text-foreground" data-talk-phase={phase}>{t(PHASE_WORDS[phase])}</span>
      <span className={cn("flex min-w-0 flex-1 items-center overflow-hidden", waits && "opacity-(--opacity-dimmed)")}>{wave}</span>
      <Button variant="outline" size="sm" className="ml-auto shrink-0 gap-xs rounded-full" aria-label={t("voice.talk.end")} onClick={onEnd} data-talk-end="true">
        <XIcon />
        {compact ? t("voice.talk.endShort") : t("voice.talk.end")}
        {compact ? null : <Kbd aria-hidden="true" className="text-micro">esc</Kbd>}
      </Button>
    </div>
  );
}

const PHASE_ICONS = { listening: MicIcon, reading: Volume2Icon } as const;

/**
 * The phone's talk mode (approved mockup section 4, panel 3): a sheet over the dimmed conversation with an orb, the state in
 * words, that speaking stops the reading and that the app leaving the screen ends the talk, and `대화 끝`. The orb's ring
 * breathes while it listens or reads, and a spinner stands in its core while it waits; a press on the dim or a pull down ends
 * the talk too, as the sheet's own close does. The line the box would show under it (`line`, from `voiceLine`) stands under the
 * note, since the sheet covers the box for the whole talk.
 */
export function TalkSheet({ phase, line = null, onEnd }: { /** Null while no talk runs: the sheet is closed, or on its way down. */ phase: TalkPhase | null; line?: { words: ReactNode; warns: boolean } | null; onEnd: () => void }) {
  const { t } = useInterfaceTranslation();
  const waits = phase === "converting" || phase === "answering";
  const Icon = phase === "listening" || phase === "reading" ? PHASE_ICONS[phase] : LoaderCircleIcon;
  return (
    <Sheet open={phase !== null} onOpenChange={(open) => { if (!open) onEnd(); }}>
      <SheetContent side="bottom" className="items-center gap-md" data-talk-sheet={phase ?? undefined} onOpenAutoFocus={(event) => event.preventDefault()} onCloseAutoFocus={(event) => event.preventDefault()}>
        <span aria-hidden="true" className="relative flex size-(--size-talk-orb) items-center justify-center">
          <span className={cn("absolute inset-0 rounded-full bg-primary opacity-(--opacity-dictated-fill)", !waits && "motion-safe:animate-working-pulse")} />
          <span className="relative flex size-(--size-talk-orb-core) items-center justify-center rounded-full bg-primary text-primary-foreground">
            <Icon className={cn("size-(--size-icon-lg)", waits && "motion-safe:animate-spin")} />
          </span>
        </span>
        <SheetTitle aria-live="polite" data-talk-phase={phase}>{phase ? t(PHASE_WORDS[phase]) : null}</SheetTitle>
        <SheetDescription className="break-keep text-center text-caption text-muted-foreground">
          {t("voice.talk.phoneHint")}
          <br />
          {t("voice.talk.phoneNote")}
        </SheetDescription>
        {line ? <p role="status" className={cn("break-keep text-center text-caption", line.warns ? "text-warning" : "text-muted-foreground")} data-talk-sheet-line="true">{line.words}</p> : null}
        <Button variant="outline" className="h-(--size-touch-target) w-full rounded-lg text-body" onClick={onEnd} data-talk-end="true">
          {t("voice.talk.end")}
        </Button>
      </SheetContent>
    </Sheet>
  );
}

/** The turn being spoken, at the conversation's foot where the message will stand: `🎤 말하는 중` over the words heard so far, dimmed until it goes. */
export function SpeakingTurn({ session, className }: { session: VoiceSession; className?: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className={cn("flex min-w-0 flex-col gap-xxs opacity-(--opacity-secondary)", className)} data-talk-speaking="true">
      <span className="flex items-center gap-xxs text-micro text-muted-foreground">
        <MicIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
        {t("voice.talk.speaking")}
      </span>
      <VoiceWords session={session} />
    </div>
  );
}

/** `🔊 읽는 중` under the answer being read; the small window's says that speaking stops it. */
export function ReadingMark({ hint = false }: { hint?: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <span className="flex items-center gap-xxs text-micro text-muted-foreground" data-talk-reading="true">
      <Volume1Icon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
      {t(hint ? "voice.talk.readingHint" : "voice.talk.reading")}
    </span>
  );
}
