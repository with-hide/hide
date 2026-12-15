// The screen mini (mission-156 takeover, Doop ③): the one line the desktop
// host shows where the system's notices appear when an app step needs the
// real mouse (a click or a scroll). It asks "화면 잠깐 써도 될까요?" with what the step
// will do, then says "화면 쓰는 중" with 멈추기 while Hide uses the screen,
// then what Hide did, fading after 3 s. It never takes the keyboard.
//
// The page is the shell's own (`?mini=1`) on a connection of its own to
// Hide. A request from a thread is that thread's question too (`screen` on
// its card): the mini answers it as the card and the phone do, and the core
// hands whichever answer came first to the host, which runs or drops the
// step, so either answer settles both. A request with no thread (a pane's
// agent, or a thread that refused the question) is answered here alone.

import { Maximize2Icon } from "lucide-react";
import { useEffect, useState } from "react";
import { useAppearance } from "../appearance";
import { HideBotFace } from "../components/bot-mark";
import { useDeskThreadPage } from "../components/desk/desk-thread-panel";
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
import { MINI_DONE_MS, type HideMiniBridge, type MiniView } from "./hostMini";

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

/** The title of a finished step: what Hide did with the screen (Conductor's answer: the act, not the work's result). */
export function doneTitle(view: Extract<MiniView, { kind: "done" }>, t: ReturnType<typeof useInterfaceTranslation>["t"]): string {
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
    <div className={cn("flex h-screen justify-end", !known && "opacity-0", platform === "win32" ? "items-end" : "items-start")}>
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
    if (view.kind !== "done") return;
    const timer = setTimeout(() => setFaded(true), FADE_AT_MS);
    return () => clearTimeout(timer);
  }, [view.kind]);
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
        title={t("ask.mini.using")}
        line={title ?? view.line}
        onExpand={() => void expand()}
        actions={<Button variant="outline" size="sm" onClick={() => bridge?.stop()} data-mini-stop>{t("ask.mini.stop")}</Button>}
      />
    );
  }
  return <MiniLine platform={platform} onCard={onCard} tone={view.outcome === "unconfirmed" ? "done" : view.outcome} title={doneTitle(view, t)} line={title ?? view.line} onExpand={() => void expand()} faded={faded} />;
}
