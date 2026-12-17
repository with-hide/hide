// The screen mini (mission-156 takeover, Doop ③): the one line the desktop
// host shows where the system's notices appear when an app step needs the
// real mouse (a click or a scroll). It asks "화면 잠깐 써도 될까요?" with what the step
// will do, then says "화면 쓰는 중" with 멈추기 while Hide uses the screen,
// then what Hide did, fading after 3 s. It never takes the keyboard.
//
// Before a step that is hard to undo it asks the same way, as a taller card
// that holds everything that goes with it (`MiniConfirmCard`), then says what
// became of it: done only when the screen showed it.
//
// The page is the shell's own (`?mini=1`) on a connection of its own to
// Hide. A request from a thread is that thread's question too (`screen` on
// its card): the mini answers it as the card and the phone do, and the core
// hands whichever answer came first to the host, which runs or drops the
// step, so either answer settles both. A request with no thread (a pane's
// agent, or a thread that refused the question) is answered here alone.

import { AppWindowIcon, ArrowUpRightIcon, Maximize2Icon } from "lucide-react";
import { useEffect, useState } from "react";
import { useAppearance } from "../appearance";
import { HideBotFace } from "../components/bot-mark";
import { useDeskThreadPage } from "../components/desk/desk-thread-panel";
import { askedParts, AskedWords } from "../components/desk/bot-ask-card";
import { Button } from "../components/ui/button";
import { Hint } from "../components/ui/tooltip";
import { callDeskThreads } from "../deskThreadCall";
import { threadRow } from "../deskThreads";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import type { DeskItem } from "../snapshot";
import { useShellStore } from "../store";
import { useAskConnection } from "./AskApp";
import { WindowCard } from "./WindowCard";
import type { CardBox } from "../hostAsk";
import { MINI_DONE_MS, type HideMiniBridge, type MiniFinalKind, type MiniOutcome, type MiniView, type MiniWhy } from "./hostMini";

type AskCard = Extract<DeskItem, { kind: "ask" }>;

/** When a finished step's line starts to fade, before the host takes it away (Doop ③ 끝남: dimmed at 2.5 s). */
const FADE_AT_MS = MINI_DONE_MS - 500;

/** The dot before the words: orange while it asks, blue while Hide uses the screen, green when done, red when it failed. */
const DOT: Record<string, string> = {
  asking: "bg-warning",
  using: "bg-agent-working",
  done: "bg-success",
  stopped: "bg-muted-foreground",
  failed: "bg-destructive",
};

export type MiniLineProps = {
  tone: keyof typeof DOT;
  title: string;
  line: string;
  /** The buttons at the right: the answers while it asks, 멈추기 while it runs. */
  actions?: React.ReactNode;
  onExpand: () => void;
  faded?: boolean;
  platform: string;
  onCard?: (box: CardBox) => void;
};

/** The mini's one line as Doop ③ draws it: Hide's face, the dot, the title over one line, the buttons, the expand arrow. */
export function MiniLine({ tone, title, line, actions, onExpand, faded = false, platform, onCard }: MiniLineProps) {
  const { t } = useInterfaceTranslation();
  return (
    <WindowCard platform={platform} className={cn("max-w-full min-w-0 transition-opacity", faded && "opacity-(--opacity-dimmed)")} cardClass="min-w-0 py-sm pr-xs pl-md" onCard={onCard}>
      <div className="flex min-w-0 flex-1 items-center gap-sm" data-mini={tone}>
        <HideBotFace className="size-(--size-control) rounded-md" />
        <span aria-hidden="true" className={cn("size-(--size-tab-status-dot) shrink-0 rounded-full", DOT[tone])} />
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="truncate text-body font-semibold text-foreground" data-mini-title>{title}</span>
          {/* What is asked is read whole: the line wraps to a second line before it is cut (verify O-V1). */}
          <span className="line-clamp-2 break-keep text-caption text-subtle-foreground" title={line} data-mini-line>{line}</span>
        </span>
        {actions ? <span className="flex shrink-0 items-center gap-xs">{actions}</span> : null}
        <Hint label={t("ask.mini.expand")}>
          <Button variant="ghost" size="icon-sm" className="shrink-0 text-subtle-foreground" aria-label={t("ask.mini.expand")} onClick={onExpand} data-mini-expand>
            <Maximize2Icon aria-hidden="true" />
          </Button>
        </Hint>
      </div>
    </WindowCard>
  );
}

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];

export type MiniConfirmCardProps = {
  /** What will happen and where, then what goes with it (`askedParts`). */
  question: string;
  yes: string;
  myself: string;
  disabled?: boolean;
  onAnswer: (allow: boolean) => void;
  onExpand: () => void;
  /** Unfolded from the folded small window's pill: `작은 창에서 보기` brings that window back, beside `Hide에서 열기`. */
  onSmall?: () => void;
  platform: string;
  onCard?: (box: CardBox) => void;
};

/**
 * A step that is hard to undo, asked once: what and where, everything that goes with it, and the word of what is done.
 * Neither answer is the default. Unfolded from the pill (`onSmall`), it ends in `작은 창에서 보기 · Hide에서 열기` where
 * the expand arrow stood (Doop page `Hide & Peek 최종 UI (12-17)`, 03 ②).
 */
export function MiniConfirmCard({ question, yes, myself, disabled = false, onAnswer, onExpand, onSmall, platform, onCard }: MiniConfirmCardProps) {
  const { t } = useInterfaceTranslation();
  const { line, note, words } = askedParts(question);
  return (
    <WindowCard platform={platform} className="w-full min-w-0" cardClass="min-w-0 flex-col gap-sm p-md" onCard={onCard}>
      <div className="flex min-w-0 items-start gap-sm" data-mini="confirm">
        <HideBotFace className="size-(--size-control) shrink-0 rounded-md" />
        <p className="min-w-0 flex-1 text-body font-semibold break-keep text-foreground" data-mini-title>{line}</p>
        {onSmall ? null : (
          <Hint label={t("ask.mini.expand")}>
            <Button variant="ghost" size="icon-sm" className="shrink-0 text-subtle-foreground" aria-label={t("ask.mini.expand")} onClick={onExpand} data-mini-expand>
              <Maximize2Icon aria-hidden="true" />
            </Button>
          </Hint>
        )}
      </div>
      <AskedWords note={note} words={words} />
      <div className="flex items-center justify-end gap-xs">
        <Button variant="secondary" size="sm" disabled={disabled} onClick={() => onAnswer(true)} data-mini-allow>{yes}</Button>
        <Button variant="ghost" size="sm" disabled={disabled} onClick={() => onAnswer(false)} data-mini-myself>{myself}</Button>
      </div>
      {onSmall ? (
        <div className="flex items-center gap-md border-t border-border pt-sm text-caption" data-mini-pill="true">
          <Button variant="text" size="inline" className="gap-xs text-caption text-muted-foreground hover:text-foreground" onClick={onSmall} data-mini-small><AppWindowIcon aria-hidden="true" />{t("ask.mini.small")}</Button>
          <Button variant="text" size="inline" className="gap-xs text-caption text-muted-foreground hover:text-foreground" onClick={onExpand} data-mini-open><ArrowUpRightIcon aria-hidden="true" />{t("ask.keys.open")}</Button>
        </div>
      ) : null}
    </WindowCard>
  );
}

/** Why nothing was pressed, where the person knows the reason by its own words; any other is only that it could not be. */
const SAID: ReadonlySet<MiniWhy> = new Set(["window", "room", "text", "control", "around", "unread"]);

/** Where a confirmed step ended, by what it was: done when Hide pressed it once, whose effect the conversation reads from the window. */
function finalTitle(outcome: MiniOutcome, kind: MiniFinalKind, why: MiniWhy | undefined, t: Translate): string {
  if (outcome === "done") return t(`ask.mini.final.done.${kind}`);
  if (outcome === "unconfirmed") return t(`ask.mini.final.check.${kind}`);
  if (why === "by_hand") return t("ask.mini.final.byHand");
  const told = why && SAID.has(why) ? (why as "window" | "room" | "text" | "control" | "around" | "unread") : "other";
  return t(`ask.mini.final.not.${kind}`, { why: t(`ask.mini.final.why.${told}`) });
}

const isFinal = (action: string): action is MiniFinalKind => action !== "click" && action !== "scroll";

/** The title of a finished step: what Hide did with the screen (Conductor's answer: the act, not the work's result), or, for one that is hard to undo, that it was pressed, may have been, or was not. */
export function doneTitle(view: Extract<MiniView, { kind: "done" }>, t: Translate): string {
  if (isFinal(view.action)) return finalTitle(view.outcome, view.action, view.why, t);
  if (view.outcome === "stopped") return t("ask.mini.stopped");
  if (view.outcome === "failed") return t("ask.mini.failed");
  // What Hide did with the mouse; its effect is the conversation's to read (review S3).
  return view.action === "click" ? t("ask.mini.done.click", { label: view.label }) : t("ask.mini.done.scroll");
}

/** The view the host shows now, or null before its first. */
function useMiniView(bridge: HideMiniBridge | null): MiniView | null {
  const [view, setView] = useState<MiniView | null>(null);
  useEffect(() => (bridge ? bridge.onView(setView) : undefined), [bridge]);
  return view;
}

/** Request `id`'s card in thread `thread`, read as any window reads a thread's page; null until it is in. */
function useScreenCard(thread: number, id: string): AskCard | null {
  const section = useShellStore((s) => s.deskThreads);
  const row = threadRow(thread, section);
  const read = useDeskThreadPage(thread, row?.rev ?? null, section?.sweep_rev ?? null);
  const card = read.page?.items.find((item): item is AskCard => item.kind === "ask" && item.screen === id);
  return card ?? null;
}

export function MiniApp({ bridge, platform }: { bridge: HideMiniBridge | null; platform: string }) {
  const view = useMiniView(bridge);
  useAskConnection();
  const known = useAppearance();
  // The host runs a step only once the page drew its `using` view, 멈추기 within reach (review S8).
  const shownId = view && view.kind !== "idle" ? view.id : null;
  const shownKind = view && view.kind !== "idle" ? view.kind : null;
  useEffect(() => {
    if (known && shownId && shownKind) bridge?.shown(shownId, shownKind);
  }, [bridge, known, shownId, shownKind]);
  if (!view || view.kind === "idle") return null;
  return (
    // The card keeps to the corner the host put the window in: the top right on macOS, the bottom right on Windows.
    // Unfolded from the folded small window's pill it grows up from the pill's corner, the bottom right.
    <div className={cn("flex h-screen justify-end", !known && "opacity-0", platform === "win32" || view.at === "pill" ? "items-end" : "items-start")}>
      {view.kind === "asking" && view.asked === "thread" && view.threadId !== null ? (
        <ThreadMini key={view.id} view={view} thread={view.threadId} bridge={bridge} platform={platform} />
      ) : (
        <MiniBody key={view.id} view={view} card={null} thread={view.threadId} bridge={bridge} platform={platform} />
      )}
    </div>
  );
}

/** A thread's request: its card is the one answer, which the mini presses as the card's own choice. */
function ThreadMini({ view, thread, bridge, platform }: { view: Extract<MiniView, { kind: "asking" }>; thread: number; bridge: HideMiniBridge | null; platform: string }) {
  const card = useScreenCard(thread, view.id);
  return <MiniBody view={view} card={card} thread={thread} bridge={bridge} platform={platform} />;
}

function MiniBody({ view, card, thread, bridge, platform }: { view: Exclude<MiniView, { kind: "idle" }>; card: AskCard | null; thread: number | null; bridge: HideMiniBridge | null; platform: string }) {
  const { t } = useInterfaceTranslation();
  const title = useShellStore((s) => (thread !== null ? (threadRow(thread, s.deskThreads)?.title ?? null) : null));
  const [sending, setSending] = useState(false);
  const [faded, setFaded] = useState(false);
  useEffect(() => {
    // One the person has to look into stays until the host takes it away.
    if (view.kind !== "done" || (isFinal(view.action) && view.outcome !== "done")) return;
    const timer = setTimeout(() => setFaded(true), FADE_AT_MS);
    return () => clearTimeout(timer);
  }, [view]);
  const expand = async () => {
    if (thread !== null) await callDeskThreads({ open: { thread } });
    bridge?.expand();
  };
  // Who takes the answer (review O3): a thread's request only its card, which the core hands back to the host (the mini,
  // Needs You and the phone all press it); a request only the mini asks, the host itself. Until `hided` said which, none.
  const asked = view.kind === "asking" ? view.asked : null;
  const onCard = (box: CardBox) => bridge?.card(box);
  const ready = asked === "mini" || (asked === "thread" && card !== null && !card.answer);
  const answer = async (allow: boolean) => {
    if (sending || !ready) return;
    if (asked === "mini") return bridge?.settle(view.id, allow);
    setSending(true);
    const sent = await callDeskThreads({ send: { thread: thread!, text: card!.choices[allow ? 0 : 1] ?? "", mentions: [], ask: card!.id, way: "choice" } });
    // A refused answer leaves the question standing: the buttons come back for another press (principle 4).
    if (!sent.ok) setSending(false);
  };
  if (view.kind === "asking" && view.confirm) {
    const { text, note, yes } = view.confirm;
    return (
      <MiniConfirmCard
        platform={platform}
        onCard={onCard}
        question={`${[view.line, note].filter(Boolean).join("\n")}${text ? `\n\n${text}` : ""}`}
        yes={card?.choices[0] ?? yes}
        myself={card?.choices[1] ?? t("ask.mini.myself")}
        disabled={sending || !ready}
        onAnswer={(allow) => void answer(allow)}
        onExpand={() => void expand()}
        onSmall={view.at === "pill" ? () => bridge?.small() : undefined}
      />
    );
  }
  if (view.kind === "asking") {
    return (
      <MiniLine
        platform={platform}
        onCard={onCard}
        tone="asking"
        title={t("ask.mini.asking")}
        line={view.line}
        onExpand={() => void expand()}
        actions={
          <>
            <Button size="sm" disabled={sending || !ready} onClick={() => void answer(true)} data-mini-allow>{card?.choices[0] ?? t("ask.mini.allow")}</Button>
            <Button variant="ghost" size="sm" disabled={sending || !ready} onClick={() => void answer(false)} data-mini-myself>{card?.choices[1] ?? t("ask.mini.myself")}</Button>
          </>
        }
      />
    );
  }
  if (view.kind === "using") {
    return (
      <MiniLine
        platform={platform}
        onCard={onCard}
        tone="using"
        title={view.final ? t(`ask.mini.final.doing.${view.final}`) : t("ask.mini.using")}
        line={title ?? view.line}
        onExpand={() => void expand()}
        actions={view.final ? null : <Button variant="outline" size="sm" onClick={() => bridge?.stop()} data-mini-stop>{t("ask.mini.stop")}</Button>}
      />
    );
  }
  return <MiniLine platform={platform} onCard={onCard} tone={view.outcome !== "unconfirmed" ? view.outcome : isFinal(view.action) ? "asking" : "done"} title={doneTitle(view, t)} line={title ?? view.line} onExpand={() => void expand()} faded={faded} />;
}
