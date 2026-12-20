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
import type { PracticeChapter, PracticeSection } from "./chapter";
import { CHAPTERS, currentProgress, nextChapter } from "./chapters";
import { PRACTICE_CHANNEL, type ChapterProgress, type PracticeMessage, type PracticeProgress, type ShellAnswer } from "./channel";
import { holdPageClipboard } from "./clipboard";
import { HUB_CSS } from "./coachStyle";
import { keyParts } from "./PracticeCoach";
import { PracticePreview, PREVIEW_CSS } from "./PracticePreview";
import { Button } from "../components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from "../components/ui/dialog";
import { Kbd, KbdGroup } from "../components/ui/kbd";
import { RowButton } from "../components/ui/row-button";
import { commandLabel, screenShortcuts } from "../shortcutLabels";
import { hostChord, type CommandId } from "../shortcuts";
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
 * Back to Hide: the practice window closes, and the desktop host brings the main window forward
 * (`openPractice` in `desktop/src/main/host.ts`); a browser tab the shell opened closes back to the shell's tab.
 */
function leave() {
  window.close();
}

/**
 * `opening` is the chapter the address asks for (`practiceAddress`): the window plays it at once instead of listing the chapters,
 * or with `show` lists them with that chapter's card open.
 */
export function PracticeApp({ opening = null, show = false }: { opening?: string | null; show?: boolean }) {
  const { t } = useInterfaceTranslation();
  const [answer, setAnswer] = useState<ShellAnswer | null>(null);
  const [unanswered, setUnanswered] = useState(false);
  const [playing, setPlaying] = useState<Playing | null>(() => {
    const chapter = show ? null : chapterById(opening);
    return chapter ? { chapter, resume: 0, run: 1 } : null;
  });
  // The chapter whose card the list opens with, and a count that opens it again when the shell asks a second time.
  const [showing, setShowing] = useState<{ id: string; run: number } | null>(() => (show && chapterById(opening) ? { id: opening!, run: 1 } : null));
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
        // The shell brings this window forward and asks for a chapter from the start (the sidebar's invitation).
        const chapter = chapterById(event.data.chapter);
        if (chapter) start(chapter, 0);
      } else if (event.data.kind === "show" && chapterById(event.data.chapter)) {
        // The window after an update asks for a chapter's card: the list, with that card open.
        const id = event.data.chapter;
        setPlaying(null);
        setShowing((before) => ({ id, run: (before?.run ?? 0) + 1 }));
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
  return <PracticeHub key={showing?.run ?? 0} progress={progress} operator={operator} unsaved={unanswered && !answer} onStart={start} onLeave={leave} openChapter={showing?.id ?? null} />;
}

type HubProps = { progress: PracticeProgress; operator: OperatorChoices; unsaved: boolean; onStart: (chapter: PracticeChapter, resume: number) => void; onLeave: () => void; openChapter?: string | null; layout?: "a" | "b" };

/** The list's groups in the order they are drawn: the chapters of no section first, then each section's, each by its indexes into `chapters`. */
function hubSections(chapters: readonly PracticeChapter[]): { section: PracticeSection | null; at: number[] }[] {
  const groups: { section: PracticeSection | null; at: number[] }[] = [];
  chapters.forEach((chapter, at) => {
    const section = chapter.section ?? null;
    const group = groups.find((one) => one.section === section);
    if (group) group.at.push(at);
    else groups.push({ section, at: [at] });
  });
  return groups;
}

/** `id`'s chord on this host with the operator's bindings as keycap parts, or null where the host has none. */
function chordParts(id: CommandId, operator: OperatorChoices): string[] | null {
  const { host, registry } = screenShortcuts(operator);
  const command = registry.find((row) => row.id === id);
  return command && hostChord(command, host) ? keyParts(commandLabel(id, operator)) : null;
}

/**
 * The chapter list: a card per chapter with the move it teaches playing on
 * it, and pressing a card opens what the chapter has the learner do before it
 * starts. The cards hold still while that is open.
 */
export function PracticeHub({ progress, operator, unsaved, onStart, onLeave, openChapter = null, layout = "a" }: HubProps) {
  const { t } = useInterfaceTranslation();
  const rows = CHAPTERS.map((chapter) => ({ chapter, status: chapterStatus(chapter, progress[chapter.id]), step: progress[chapter.id]?.step ?? 0 }));
  const firstOpen = rows.findIndex((row) => row.status !== "done");
  const asked = openChapter === null ? -1 : rows.findIndex((row) => row.chapter.id === openChapter);
  const [chosen, setChosen] = useState(asked !== -1 ? asked : firstOpen === -1 ? 0 : firstOpen);
  const [opened, setOpened] = useState<number | null>(asked !== -1 ? asked : null);
  const cards = useRef<(HTMLButtonElement | null)[]>([]);
  const play = useCallback((at: number, fromStart: boolean) => {
    const row = rows[at]!;
    onStart(row.chapter, !fromStart && row.status === "paused" ? row.step : 0);
  }, [onStart, rows]);
  const choose = useCallback((at: number) => {
    setChosen(at);
    cards.current[at]?.focus();
  }, []);

  useEffect(() => {
    if (opened !== null) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey || composingKey(event)) return;
      const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key];
      if (step) {
        event.preventDefault();
        choose(Math.max(0, Math.min(rows.length - 1, chosen + step)));
      } else if (event.key === "Enter" && !(event.target instanceof HTMLButtonElement)) {
        event.preventDefault();
        setOpened(chosen);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [choose, chosen, opened, rows.length]);

  const open = opened === null ? null : rows[opened]!;
  const sections = hubSections(rows.map((row) => row.chapter));
  return (
    <div className="ph-page" data-practice-hub>
      <style>{HUB_CSS}{PREVIEW_CSS}</style>
      <main className="ph-col">
        <div className="ph-head">
          <h1>{t("practice.hubTitle")}</h1>
          <Button variant="secondary" onClick={onLeave} data-practice-leave>{t("practice.leave")}</Button>
        </div>
        <p className="ph-lead">{t("practice.hubLead")}</p>
        <p className="ph-again">{t("practice.hubAgain")}</p>
        {sections.map(({ section, at }) => {
          const cells = at.map((index) => {
            const row = rows[index]!;
            const id = row.chapter.id;
            return (
              <li key={id} className="ph-cell" style={{ animationDelay: `${index * 60}ms` }}>
                {layout === "b" && section ? <span className="ph-order" aria-hidden>{at.indexOf(index) + 1}</span> : null}
                <RowButton
                  ref={(node) => { cards.current[index] = node; }}
                  className={`ph-card${index === chosen ? " on" : ""}`}
                  data-practice-hub-chapter={id}
                  data-status={row.status}
                  onMouseEnter={() => setChosen(index)}
                  onFocus={() => setChosen(index)}
                  onClick={() => setOpened(index)}
                >
                  <PracticePreview kind={row.chapter.preview} playing={opened === null} />
                  <span className="ph-meta">
                    <span className="ph-top">
                      <small>{t("practice.chapter", { number: row.chapter.number })}</small>
                      <StatusChip status={row.status} step={row.step} total={row.chapter.steps.length} since={row.chapter.since} />
                    </span>
                    <b>{t(`practice.${id}.title` as never)}</b>
                    <span className="ph-sum">{t(`practice.${id}.summary` as never)}</span>
                  </span>
                </RowButton>
              </li>
            );
          });
          if (!section) return <ol key="none" className="ph-grid">{cells}</ol>;
          return (
            <section key={section} className={`ph-section${layout === "b" ? " track" : ""}`} data-practice-hub-section={section}>
              <h2>{t(`practice.section.${section}`)}</h2>
              <p className="ph-section-lead">{t(`practice.section.${section}Lead`)}</p>
              <ol className={layout === "b" ? "ph-track" : "ph-grid"}>{cells}</ol>
            </section>
          );
        })}
        <p className="ph-keys">{t("practice.hubKeys")}</p>
        {unsaved ? <p className="ph-note" data-practice-unsaved>{t("practice.hubUnsaved")}</p> : null}
      </main>
      <Dialog open={open !== null} onOpenChange={(next) => { if (!next) setOpened(null); }}>
        {open ? <ChapterDetail row={open} operator={operator} onPlay={(fromStart) => play(opened!, fromStart)} returnTo={() => cards.current[opened!] ?? null} /> : null}
      </Dialog>
    </div>
  );
}

function StatusChip({ status, step, total, since }: { status: ChapterStatus; step: number; total: number; since?: string }) {
  const { t } = useInterfaceTranslation();
  const label = status === "paused" ? t("practice.status.paused", { index: step + 1, total }) : status === "new" && since ? t("practice.status.newSince", { version: since }) : t(`practice.status.${status}`);
  return <span className={`ph-chip ${status}`}>{label}</span>;
}

type HubRow = { chapter: PracticeChapter; status: ChapterStatus; step: number };

/** What a chapter has the learner do, with the keys this host presses for each, and the way to start it. */
function ChapterDetail({ row, operator, onPlay, returnTo }: { row: HubRow; operator: OperatorChoices; onPlay: (fromStart: boolean) => void; returnTo: () => HTMLElement | null }) {
  const { t } = useInterfaceTranslation();
  const { chapter, status } = row;
  const tasks = chapter.quest ? chapter.steps.filter((step) => step.quest) : [];
  const go = useRef<HTMLButtonElement>(null);
  return (
    <DialogContent
      className="ph-detail"
      showCloseButton
      returnFocusTo={returnTo}
      onOpenAutoFocus={(event) => { event.preventDefault(); go.current?.focus(); }}
      data-practice-detail={chapter.id}
    >
      <PracticePreview kind={chapter.preview} playing large />
      <div className="ph-body">
        <small>{t("practice.chapter", { number: chapter.number })} · {t("practice.steps", { count: chapter.steps.length })}</small>
        <DialogTitle className="ph-title">{t(`practice.${chapter.id}.title` as never)}</DialogTitle>
        <DialogDescription className="ph-desc">{t(`practice.${chapter.id}.summary` as never)}</DialogDescription>
        {tasks.length ? (
          <>
            <p className="ph-learn-head">{t("practice.learn")}</p>
            <ol className="ph-learn">
              {tasks.map((step) => {
                const keys = step.command ? chordParts(step.command, operator) : null;
                return (
                  <li key={step.id}>
                    <span>{t(`practice.${chapter.id}.${step.id}.quest` as never)}</span>
                    {keys ? <KbdGroup>{keys.map((part, at) => <Kbd key={at}>{part}</Kbd>)}</KbdGroup> : null}
                  </li>
                );
              })}
            </ol>
          </>
        ) : null}
      </div>
      <DialogFooter className="ph-foot">
        {status === "paused" ? <Button variant="text" onClick={() => onPlay(true)} data-practice-from-start>{t("practice.fromStart")}</Button> : null}
        <Button ref={go} variant="practice" onClick={() => onPlay(false)} data-practice-play>
          {status === "paused" ? t("practice.continue") : status === "done" ? t("practice.replay") : t("practice.start")}
        </Button>
      </DialogFooter>
    </DialogContent>
  );
}
