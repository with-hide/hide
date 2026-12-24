import { StatusMark } from "./components/status-mark";
import { CheckIcon, MinusIcon, SquareIcon, XIcon } from "lucide-react";
import { useMinuteClock } from "./components/elapsed";
import { useInterfaceTranslation } from "./i18n/client";
import { requireInterfaceLanguage, type InterfaceLanguage } from "./i18n/locale";
import { cn } from "./lib/utils";
import { useShellStore } from "./store";
import { lookText, type RecordTone, type RunFacts } from "./automationWords";

// What the automation screen and a run's summary card draw alike: the words
// every line of a run is read with (its language, zone and the minute's
// clock), and a record's mark and line.

export type Words = { t: ReturnType<typeof useInterfaceTranslation>["t"]; language: InterfaceLanguage; zone: string | undefined; now: number };

export function useWords(): Words {
  return useWordsIn(useShellStore((s) => s.automations?.zone));
}

/** The same words, read in `zone`, the zone a computer reads its schedules in, which the phone holds in its own store. */
export function useWordsIn(zone: string | undefined): Words {
  const { t, i18n } = useInterfaceTranslation();
  const now = useMinuteClock();
  return { t, language: requireInterfaceLanguage(i18n.language), zone, now };
}

const TONE_CLASS: Record<RecordTone, string> = {
  ok: "text-success",
  failed: "text-destructive",
  skipped: "text-muted-foreground",
  running: "text-status-working",
  stopped: "text-muted-foreground",
  asking: "text-warning",
};

/** A record's mark: ✓, ✗, –, ● or ■ (B3, B16, B20, B22); `quiet` leaves it in the line's grey, `size="phone"` draws it a step larger. */
export function ToneMark({ tone, quiet = false, size }: { tone: RecordTone; quiet?: boolean; size?: "phone" }) {
  const className = cn(size === "phone" ? "size-(--size-icon)" : "size-(--size-icon-sm)", "shrink-0", !quiet && TONE_CLASS[tone]);
  switch (tone) {
    case "ok":
      return <CheckIcon aria-hidden="true" className={className} />;
    case "failed":
      return <XIcon aria-hidden="true" className={className} />;
    case "skipped":
      return <MinusIcon aria-hidden="true" className={className} />;
    case "running":
      return <StatusMark mark="going" />;
    case "asking":
      // The operator's turn in a bot automation's thread (PRD bot-automation B13), drawn as the room draws it.
      return <StatusMark mark="turn" />;
    case "stopped":
      // ■, filled, so it never reads as an empty checkbox.
      return <SquareIcon aria-hidden="true" className={cn(className, "fill-current")} />;
  }
}

/**
 * `자동화 · 한 번 · ✓ 끝남 · 4분`: what a once automation's run came to, its result in its tone with its mark (S-4, S-5); the one
 * line the sidebar, the Overview, the phone and its gathered list draw, and, `자동화 · ✓ 끝남 · 4분` without `once`, a repeating
 * automation's run resting in the 태스크 list's 쉬는 중, where `quiet` draws its result in a resting row's grey. A caption line
 * stays on one line and cuts the fixed words before its result; a body line (the phone) wraps.
 */
export function LookLine({ run, once = true, quiet = false, size = "caption", className }: { run: RunFacts | null; once?: boolean; quiet?: boolean; size?: "caption" | "body"; className?: string }) {
  const { t, i18n } = useInterfaceTranslation();
  const shown = run ? lookText(run, requireInterfaceLanguage(i18n.language), t) : null;
  return (
    <span className={cn("flex min-w-0 items-center gap-x-xs text-muted-foreground", size === "caption" ? "text-caption" : "flex-wrap text-body", className)} data-automation-look-line={shown?.tone ?? "none"}>
      {/* The same words on every such row, so on a short line they take only the room how the run ended leaves (`RowDevice`). */}
      <span className={size === "caption" ? "min-w-0 max-w-max shrink-0 grow basis-0 truncate" : "shrink-0"}>{t(once ? "automationScreen.look.kind" : "automationScreen.look.kindRepeat")}</span>
      {shown ? (
        <>
          <span aria-hidden="true" className="shrink-0">{" · "}</span>
          <ToneMark tone={shown.tone} quiet={quiet} />
          <span className={cn("min-w-0", size === "caption" && "truncate", !quiet && TONE_CLASS[shown.tone])}>{shown.text}</span>
        </>
      ) : null}
    </span>
  );
}

export function RecordWords({ tone, text }: { tone: RecordTone; text: string }) {
  return (
    <span className="flex min-w-0 items-center gap-xs text-caption text-subtle-foreground" data-automation-record-tone={tone}>
      <ToneMark tone={tone} />
      <span className={cn("min-w-0 truncate", tone === "failed" && "text-destructive")} title={text}>{text}</span>
    </span>
  );
}
