// The practice window's page (`/?practice`): the chapter list, and the chapter
// being played. It holds no daemon connection; the operator's language,
// chords, theme and progress come from the shell over `channel.ts`, and each
// step reached goes back the same way for the core to keep.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { clientI18n, useInterfaceTranslation } from "../i18n/translator";
import { isInterfaceLanguage } from "../i18n/locale";
import { resetRecent } from "../recent";
import { useShellStore } from "../store";
import { applyTerminalTheme } from "../terminals";
import { PALETTE_HIDE_CLASS, readColorTheme, readTheme, resolveTheme } from "../theme";
import { useUiStore } from "../ui";
import type { PracticeChapter } from "./chapter";
import { CHAPTERS, currentProgress, nextChapter } from "./chapters";
import { PRACTICE_CHANNEL, type ChapterProgress, type PracticeMessage, type PracticeProgress, type ShellAnswer } from "./channel";
import { holdPageClipboard } from "./clipboard";
import { Button } from "../components/ui/button";
import { RowOverlayButton } from "../components/ui/row-button";
import { PracticePlayer, type OperatorChoices } from "./PracticePlayer";
import { composingKey } from "../keys";

export type ChapterStatus = "new" | "paused" | "done" | "changed";

/** Where a learner stands in `chapter`: a progress kept for older steps reads as changed. */
export function chapterStatus(chapter: PracticeChapter, progress: ChapterProgress | undefined): ChapterStatus {
  if (!progress) return "new";
  if (progress.version !== chapter.version) return "changed";
  if (progress.finished) return "done";
  return progress.step > 0 ? "paused" : "new";
}

/** How long the page waits for a shell to answer before it says progress is not being kept. */
const ANSWER_WAIT_MS = 1500;

type Playing = { chapter: PracticeChapter; resume: number; run: number };

/**
 * The shell's page state as the page loaded it. Its stores and its recent
 * order are the page's, not the chapter's, so without this a chapter started
 * over, or after another, would keep what the last run left: a relationship
 * focus still waiting for a world that is gone, an open overlay, a focus, a
 * copied file. The player then fills the stores from its new world.
 */
export function freshShell() {
  useShellStore.setState(useShellStore.getInitialState(), true);
  useUiStore.setState(useUiStore.getInitialState(), true);
  resetRecent();
}

/** The chapter whose id is `id`, or null for an id no chapter has (the window then opens on the list). */
function chapterById(id: string | null | undefined): PracticeChapter | null {
  return CHAPTERS.find((chapter) => chapter.id === id) ?? null;
}

/**
 * End practice: the window closes, and the desktop host brings the main window forward
 * (`openPractice` in `desktop/src/main/host.ts`); a browser tab the shell opened closes back to the shell's tab.
 */
function leave() {
  window.close();
}

/** `opening` is the chapter the address asks for (`practiceAddress`): the window plays it at once instead of listing the chapters. */
export function PracticeApp({ opening = null }: { opening?: string | null }) {
  const { t } = useInterfaceTranslation();
  const [answer, setAnswer] = useState<ShellAnswer | null>(null);
  const [unanswered, setUnanswered] = useState(false);
  const [playing, setPlaying] = useState<Playing | null>(() => {
    const chapter = chapterById(opening);
    return chapter ? { chapter, resume: 0, run: 1 } : null;
  });
  const channel = useRef<BroadcastChannel | null>(null);
  // A chapter keeps the page's copy and paste on its own clipboard; the chapter list holds them with none.
  const listing = playing === null;
  useEffect(() => (listing ? holdPageClipboard(null) : undefined), [listing]);

  // Every start goes through here: a chapter from the list, from its start again, the next one, or one the shell asks for.
  const start = useCallback((chapter: PracticeChapter, resume: number) => {
    freshShell();
    setPlaying((before) => ({ chapter, resume, run: (before?.run ?? 0) + 1 }));
  }, []);

  useEffect(() => {
    const opened = new BroadcastChannel(PRACTICE_CHANNEL);
    channel.current = opened;
    opened.onmessage = (event: MessageEvent<ShellAnswer | PracticeMessage>) => {
      if (event.data.kind === "state") setAnswer(event.data);
      else if (event.data.kind === "play") {
        // The shell brings this window forward and asks for a chapter from the start (the sidebar's invitation, a feature's 체험하기).
        const chapter = chapterById(event.data.chapter);
        if (chapter) start(chapter, 0);
      }
    };
    opened.postMessage({ kind: "hello" } satisfies PracticeMessage);
    const timer = window.setTimeout(() => setUnanswered(true), ANSWER_WAIT_MS);
    return () => {
      window.clearTimeout(timer);
      opened.close();
      channel.current = null;
    };
  }, [start]);

  useLayoutEffect(() => {
    const language = answer?.language;
    if (isInterfaceLanguage(language) && clientI18n.language !== language) void clientI18n.changeLanguage(language);
    if (isInterfaceLanguage(language)) document.documentElement.lang = language;
  }, [answer?.language]);

  useLayoutEffect(() => {
    const theme = resolveTheme(readTheme(answer?.theme).choice, window.matchMedia("(prefers-color-scheme: dark)").matches);
    const root = document.documentElement.classList;
    root.toggle("dark", theme === "dark");
    root.toggle("light", theme === "light");
    root.toggle(PALETTE_HIDE_CLASS, readColorTheme(answer?.color_theme).choice === "hide");
    applyTerminalTheme();
  }, [answer?.theme, answer?.color_theme]);

  // The window wears the practice's own name, playing or listing, so it is never taken for the main window.
  useEffect(() => {
    document.title = t("practice.hubTitle");
  }, [t]);

  const progress = useMemo(() => currentProgress(answer?.progress ?? {}), [answer?.progress]);
  const operator: OperatorChoices = useMemo(() => ({ shortcut_bindings: answer?.shortcut_bindings, browser_shortcut_bindings: answer?.browser_shortcut_bindings }), [answer?.shortcut_bindings, answer?.browser_shortcut_bindings]);

  const chapter = playing?.chapter;
  const onStep = useCallback((step: number, finished: boolean) => {
    if (!chapter) return;
    const before = progress[chapter.id];
    // Seeing a chapter again keeps it seen: a learner who finished it once has finished it.
    const kept = before?.version === chapter.version && before.finished;
    channel.current?.postMessage({ kind: "progress", chapter: chapter.id, version: chapter.version, step, finished: finished || kept } satisfies PracticeMessage);
  }, [chapter, progress]);

  if (playing) {
    const next = nextChapter(playing.chapter);
    return <PracticePlayer key={playing.run} chapter={playing.chapter} next={next} resume={playing.resume} operator={operator} onStep={onStep} onStart={start} onHub={() => setPlaying(null)} onLeave={leave} />;
  }
  return <PracticeHub progress={progress} unsaved={unanswered && !answer} onStart={start} onLeave={leave} />;
}

type HubProps = { progress: PracticeProgress; unsaved: boolean; onStart: (chapter: PracticeChapter, resume: number) => void; onLeave: () => void };

/**
 * The chapter list: one row per chapter, a press on which plays it, from where
 * it stopped when it did. The first chapter not seen yet wears the start mark,
 * and ⏎ plays it until the arrows go to another.
 */
export function PracticeHub({ progress, unsaved, onStart, onLeave }: HubProps) {
  const { t } = useInterfaceTranslation();
  const rows = CHAPTERS.map((chapter) => ({ chapter, status: chapterStatus(chapter, progress[chapter.id]), step: progress[chapter.id]?.step ?? 0 }));
  const next = rows.findIndex((row) => row.status !== "done");
  const chosen = useRef(Math.max(0, next));
  const buttons = useRef<(HTMLButtonElement | null)[]>([]);
  const play = (row: HubRow) => onStart(row.chapter, row.status === "paused" ? row.step : 0);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey || composingKey(event)) return;
      const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
      if (step) {
        event.preventDefault();
        buttons.current[Math.max(0, Math.min(buttons.current.length - 1, chosen.current + step))]?.focus();
      } else if (event.key === "Enter" && !(event.target instanceof HTMLButtonElement)) {
        event.preventDefault();
        buttons.current[chosen.current]?.click();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className="flex min-h-full justify-center overflow-auto bg-background text-foreground" data-practice-hub>
      <main className="w-(--size-practice-hub) max-w-full px-xl py-xxxl">
        <div className="flex items-center justify-between gap-md">
          <h1 className="text-display font-semibold">{t("practice.hubTitle")}</h1>
          <Button variant="secondary" onClick={onLeave} data-practice-leave>{t("practice.leave")}</Button>
        </div>
        <p className="mt-sm text-subhead break-keep text-muted-foreground">{t("practice.hubLead")}</p>
        <ol className="my-xl divide-y divide-border overflow-hidden rounded-xl bg-card">
          {rows.map((row, index) => (
            <li key={row.chapter.id} className="relative">
              <RowOverlayButton
                ref={(node) => { buttons.current[index] = node; }}
                aria-label={t(`practice.${row.chapter.id}.title` as never)}
                aria-describedby={`practice-${row.chapter.id}`}
                data-practice-hub-chapter={row.chapter.id}
                data-status={row.status}
                onFocus={() => { chosen.current = index; }}
                onClick={() => play(row)}
              />
              <div className="pointer-events-none relative flex items-center gap-lg px-lg py-md">
                <div className="min-w-0 flex-1">
                  <div className="text-title font-semibold break-keep">{t(`practice.${row.chapter.id}.title` as never)}</div>
                  <div id={`practice-${row.chapter.id}`} className="mt-xxs text-body break-keep text-muted-foreground">{t(`practice.${row.chapter.id}.summary` as never)}</div>
                </div>
                <RowEnd row={row} next={index === next} onFromStart={() => onStart(row.chapter, 0)} />
              </div>
            </li>
          ))}
        </ol>
        <p className="text-body break-keep text-muted-foreground">{t("practice.hubAgain")}</p>
        {unsaved ? <p className="mt-xs text-body break-keep text-muted-foreground" data-practice-unsaved>{t("practice.hubUnsaved")}</p> : null}
      </main>
    </div>
  );
}

type HubRow = { chapter: PracticeChapter; status: ChapterStatus; step: number };

/** What a row says at its right: how long the chapter is or where the learner stands in it, and on the next one to play what a press does. */
function RowEnd({ row, next, onFromStart }: { row: HubRow; next: boolean; onFromStart: () => void }) {
  const { t } = useInterfaceTranslation();
  const { chapter, status, step } = row;
  const total = chapter.steps.length;
  return (
    <div className="flex shrink-0 items-center gap-md text-body text-muted-foreground">
      {status === "paused" ? (
        <>
          <Button variant="text" size="inline" className="pointer-events-auto" onClick={onFromStart} data-practice-from-start>{t("practice.fromStart")}</Button>
          <span>{t("practice.status.paused", { index: step + 1, total })}</span>
        </>
      ) : status === "new" ? (next ? null : <span>{t("practice.steps", { count: total })}</span>) : <span>{t(`practice.status.${status}`)}</span>}
      {next ? <span className="rounded-lg bg-practice-accent px-md py-xs font-semibold text-practice-ink">{t(status === "paused" ? "practice.continue" : "practice.start")}</span> : null}
    </div>
  );
}
