// Dictation's parts in a message box (`DeskComposer`, docs/ui-behavior/voice-input.md): 🎤 with the model's download
// under it, the words heard so far, the listening row (its dot, the sound's waveform, the time, `취소 esc` and `다 말했어요
// ↵`), the finishing row, and the one line under the box. They take plain values, so the gallery draws each state.

import { CheckIcon, DownloadIcon, LoaderCircleIcon, MicIcon } from "lucide-react";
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
import { Button } from "../ui/button";
import { Kbd } from "../ui/kbd";
import { Hint } from "../ui/tooltip";

/** 🎤, after 📎 in the box's bar or before send in the one-line box: pressed while its session or its model's line stands, with the model's download as a thin band under the icon. */
export function VoiceButton({ chord, on, downloading, onPress }: { chord: string | null; on: boolean; downloading: number | null; onPress: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <Hint label={t("voice.button")} shortcut={chord ?? undefined}>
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

/** The words heard so far, each finished phrase solid, then the one being spoken. */
export function VoiceWords({ session, className }: { session: VoiceSession; className?: string }) {
  const { t } = useInterfaceTranslation();
  const said = session.phrases.filter(Boolean).join(" ");
  return (
    <p className={cn("break-keep text-foreground", className)} aria-live="polite" aria-label={said || t("voice.listening")} data-voice-words={session.phrases.length}>
      {said ? <span>{said}</span> : null}
      <Speaking />
    </p>
  );
}

/** The listening dot: lime, breathing while the microphone is open. */
export function ListeningDot() {
  return <span aria-hidden="true" className="size-sm shrink-0 rounded-full bg-primary motion-safe:animate-working-pulse" data-voice-dot="true" />;
}

/** The sound's loudness over the last frames, one bar each, as tall as it was loud. */
export function Waveform({ levels }: { levels: readonly number[] }) {
  return (
    <span aria-hidden="true" className="flex h-lg shrink-0 items-center gap-xxs" data-voice-wave="true">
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
export function VoiceBar({ session, wave, onStop }: { session: VoiceSession; /** The waveform, `Waveform` with the levels heard. */ wave: ReactNode; onStop: () => void }) {
  const { t } = useInterfaceTranslation();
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
  // The desktop app's pages: its window, another machine's screen in it, and the small window of Hide & Peek.
  const desktop = hostBridge() !== null || remoteBridge() !== null || askPage();
  if (!desktop) return "voice.mic.deniedBrowser";
  const platform = hostPlatform();
  if (/mac|darwin/i.test(platform)) return "voice.mic.deniedMac";
  if (/win/i.test(platform)) return "voice.mic.deniedWindows";
  return "voice.mic.deniedLinux";
}

const LINE_WORDS: Record<Exclude<VoiceLineKind, "model" | "mic_denied">, MessageKey> = {
  mic_missing: "voice.mic.missing",
  unfinished: "voice.unfinished",
  stalled: "voice.stalled",
  cpu_unsupported: "voice.cpu",
  busy: "voice.busy",
  capped: "voice.capped",
};

/** The line under the box: what it says and whether it warns (`notice`) or only tells (`hint`). */
export function voiceLine(kind: VoiceLineKind, model: VoiceModel | null, actions: { onDownload: () => void; onCancelDownload: () => void }, t: ReturnType<typeof useInterfaceTranslation>["t"], language: string): { words: ReactNode; warns: boolean } | null {
  if (kind === "mic_denied") return { words: t(deniedKey()), warns: true };
  if (kind !== "model") return { words: t(LINE_WORDS[kind]), warns: kind !== "capped" };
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
