// A Hide Bot thread at the room's right (PRD hide-bot-threads D-15, B11-B16,
// B21, B31, B52; Doop ThreadTop, ThreadTab): the thread's first post, a tab
// strip of its replies and of each session it started, in the order they
// started, the session tabs sliding past the panel's width, and under it the replies
// with the thread's own box or the session tab's panel. The thread's body is
// read by `desk_thread_call` `read`, again whenever its row's `rev` moves;
// the reply being written comes through `desk_live`.

import { EntryContextMenu, type MenuEntry } from "../entry-menu";
import { commandLabel } from "../../shortcutLabels";
import { WaypointsIcon, XIcon } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { AgentMark } from "../../AgentMark";
import { agentProductName } from "../../agentAdapters";
import { callDeskThreads } from "../../deskThreadCall";
import { revealedScroll } from "../../areaLayout";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { DeskItem, DeskJob, DeskThreadPage, DeskThreadRow } from "../../snapshot";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { RowOverlayButton } from "../ui/row-button";
import { Tabs, TabsList, TabsTrigger } from "../ui/tabs";
import { Hint } from "../ui/tooltip";
import { PicturePreview } from "../conversation/image-preview";
import { MentionText, SentFiles } from "./desk-chat";
import { PostMenu, type DeskPostMenu, type QuotedPost } from "./post-menu";

/** What the head's menu names before the thread's page is read; no menu is drawn then. */
const NO_POST: QuotedPost = { item: 0, who: null, at_ms: 0, text: "", mentions: [] };
import { ThreadClock } from "./desk-thread-list";

/** What the window holds of a thread's body: being read, read, refused as gone (B45), or not read. */
export type ThreadPageState = { page: DeskThreadPage | null; state: "reading" | "ready" | "gone" | "failed" };

/** The page of the thread shown at the right, which one window draws at a time: ⌘P reads the project it named last. */
let shown: { thread: number; items: readonly DeskItem[] } | null = null;

/** `thread`'s page items as the thread at the right shows them now; null when it leaves. */
export function noteShownThread(thread: number, items: readonly DeskItem[] | null): void {
  if (items) shown = { thread, items };
  else if (shown?.thread === thread) shown = null;
}

/** The items of `thread`'s page while it is the one shown, else none. */
export function shownThreadItems(thread: number | null): readonly DeskItem[] {
  return shown !== null && shown.thread === thread ? shown.items : [];
}

/**
 * Reads thread `thread` and again each time `rev` moves (its row changed) or
 * `sweep` moves (threads were swept), keeping the earlier replies `earlier`
 * loaded in front of the newest page; a thread no longer kept answers
 * `thread_not_found` (B45). A read, newest or earlier, that answers after
 * the thread changed is dropped.
 */
export function useDeskThreadPage(thread: number, rev: number | null, sweep: number | null): ThreadPageState & { earlier: () => void } {
  const [held, setHeld] = useState<ThreadPageState>({ page: null, state: "reading" });
  // Once earlier replies were loaded, a re-read keeps every item older than the new page, the ones that slid off the
  // newest page between two reads too.
  const earlierLoaded = useRef(false);
  const asked = useRef(0);
  const current = useRef(thread);
  useEffect(() => {
    current.current = thread;
    earlierLoaded.current = false;
    setHeld({ page: null, state: "reading" });
  }, [thread]);
  useEffect(() => {
    const call = ++asked.current;
    void callDeskThreads({ read: { thread } }).then((answer) => {
      if (call !== asked.current) return;
      if (!answer.ok) return setHeld((now) => ({ page: now.page, state: answer.code === "thread_not_found" ? "gone" : "failed" }));
      const first = answer.value.items[0]?.id ?? Infinity;
      setHeld((now) => {
        const kept = earlierLoaded.current && now.page ? now.page.items.filter((item) => item.id < first) : [];
        return { page: kept.length && now.page ? { ...answer.value, items: [...kept, ...answer.value.items], more: now.page.more } : answer.value, state: "ready" };
      });
    });
  }, [thread, rev, sweep]);
  const earlier = useCallback(() => {
    const before = held.page?.items[0]?.id;
    if (before === undefined) return;
    void callDeskThreads({ read: { thread, before } }).then((answer) => {
      if (!answer.ok || current.current !== thread) return;
      setHeld((now) => {
        // Another thread, or the same earlier replies already in front: this answer is for a page no longer drawn.
        if (!now.page || now.page.items[0]?.id !== before) return now;
        const page = now.page;
        earlierLoaded.current = true;
        return { state: now.state, page: { ...page, items: [...answer.value.items, ...page.items], more: answer.value.more } };
      });
    });
  }, [held.page, thread]);
  useEffect(() => {
    // The first post is the page's head, not an item; it names projects as a reply does.
    const head = held.page ? ({ kind: "user", id: 0, text: held.page.head.text, at_ms: held.page.head.at_unix_ms, mentions: held.page.head.mentions } as DeskItem) : null;
    noteShownThread(thread, held.page && head ? [head, ...held.page.items] : null);
    return () => noteShownThread(thread, null);
  }, [thread, held.page]);
  return { ...held, earlier };
}

/** A session tab of the thread (B13): its card, its pane once it has one, ended or not. */
export type ThreadSessionTab = { job: string; pane: string | null; card: DeskJob | null };

const ENDED: ReadonlySet<string> = new Set(["failed", "cancelled", "closed", "archived", "moved_out"]);

/** Every session the thread started, in the order it started them (D-15, D-28). */
export function sessionTabs(page: DeskThreadPage | null, cards: Readonly<Record<string, DeskJob>>): ThreadSessionTab[] {
  return (page?.spawned ?? []).map((one) => ({ job: one.job_id, pane: cards[one.job_id]?.pane_id ?? one.pane_id, card: cards[one.job_id] ?? one.card }));
}

/** What a session tab's right-click offers (PRD Hide Bot 2 D-13, B12, drawing ⑥). */
export type SessionTabAction = "go" | "terminal" | "mention" | "copy_name";

function sessionTabMenu(tab: ThreadSessionTab, t: ReturnType<typeof useInterfaceTranslation>["t"]): MenuEntry<SessionTabAction>[] {
  const gone = tab.pane === null ? t("deskBots.tab.gone") : null;
  return [
    { id: "go", label: t("deskBots.tab.go"), unavailable: gone },
    { id: "terminal", label: t("deskBots.tab.terminal"), unavailable: gone, shortcut: commandLabel("desk_terminal") || undefined },
    { id: "mention", label: t("deskBots.row.mention"), unavailable: gone },
    { id: "copy_name", label: t("deskBots.tab.copyName"), unavailable: null },
  ];
}

/**
 * A session tab's face: its agent, or the mission mark for a Conductor (PRD Hide Bot 2 D-44, B48), its name, its mark,
 * and a dot while its card is unread (B14).
 */
function SessionTabFace({ tab }: { tab: ThreadSessionTab }) {
  const card = tab.card;
  return (
    <>
      {card?.mission ? <WaypointsIcon aria-hidden="true" className="size-(--size-icon) text-muted-foreground" data-desk-thread-tab-mission={card.mission.id} />
        : card ? <AgentMark kind={card.agent_kind} className="size-(--size-icon)" /> : null}
      <span className="max-w-(--size-tab-preferred) truncate">{card?.title ?? tab.job}</span>
      {card?.mark ? <StatusMark mark={card.mark} read={card.mark_read} /> : null}
      {card && !card.read && !ENDED.has(card.state) ? <span aria-hidden="true" className="size-(--size-tab-status-dot) rounded-full bg-primary" data-desk-thread-tab-new="true" /> : null}
    </>
  );
}

/** The session tabs' edges faded where a tab is hidden past them, as a code block's are. */
const SLIDE_FADE: Record<string, string | undefined> = {
  "true-false": "[mask-image:linear-gradient(to_right,transparent,currentColor_var(--spacing-xl))]",
  "false-true": "[mask-image:linear-gradient(to_left,transparent,currentColor_var(--spacing-xl))]",
  "true-true": "[mask-image:linear-gradient(to_right,transparent,currentColor_var(--spacing-xl),currentColor_calc(100%-var(--spacing-xl)),transparent)]",
};

/** How far one wheel notch slides the session tabs, past which the browser's own wheel step would jump a whole page. */
const WHEEL_LINE = 40;

/**
 * The tab strip (Doop ThreadTab; PRD Hide Bot 2 D-37, B39, drawing tabs.html): `답글 n` stands at the left, and a tab
 * per session the thread started follows; past the strip's width the session tabs slide under it, by two fingers or
 * the wheel, with no scrollbar, a fade at the edge that hides more, and the chosen tab sliding into sight by itself
 * (`revealedScroll`, as a work area's tab strip does). An ended session's tab stays, dimmed, and opens its record.
 */
export function ThreadTabStrip({ replies, tabs, active, onReplies, onSession, onAction }: {
  replies: number;
  tabs: readonly ThreadSessionTab[];
  active: string | null;
  onReplies: () => void;
  onSession: (tab: ThreadSessionTab) => void;
  /** A session tab's right-click (PRD Hide Bot 2 B12, drawing ⑥ `세션 탭`); absent, a tab has no menu. */
  onAction?: (tab: ThreadSessionTab, action: SessionTabAction) => void;
}) {
  const { t } = useInterfaceTranslation();
  const slide = useRef<HTMLDivElement>(null);
  // Which ends hide a tab, each faded where it does.
  const [hidden, setHidden] = useState({ start: false, end: false });
  const edges = useCallback(() => {
    const box = slide.current;
    if (!box) return;
    const start = box.scrollLeft > 0;
    const end = box.scrollLeft + box.clientWidth < box.scrollWidth - 1;
    setHidden((now) => (now.start === start && now.end === end ? now : { start, end }));
  }, []);
  useLayoutEffect(() => {
    const box = slide.current;
    if (!box) return;
    const reveal = () => {
      const tab = active === null ? null : [...box.querySelectorAll<HTMLElement>("[data-desk-thread-tab]")].find((one) => one.dataset.deskThreadTab === active);
      if (tab) box.scrollLeft = revealedScroll(box.scrollLeft, box.clientWidth, tab.getBoundingClientRect().left - box.getBoundingClientRect().left + box.scrollLeft, tab.offsetWidth);
      edges();
    };
    reveal();
    const resized = new ResizeObserver(reveal);
    resized.observe(box);
    return () => resized.disconnect();
  }, [active, tabs.length, edges]);
  useEffect(() => {
    const box = slide.current;
    if (!box) return;
    // A wheel turned up or down slides the tabs sideways while they overflow; React's own wheel cannot keep the panel from scrolling too.
    const wheel = (event: WheelEvent) => {
      if (Math.abs(event.deltaY) <= Math.abs(event.deltaX) || box.scrollWidth <= box.clientWidth) return;
      event.preventDefault();
      box.scrollLeft += event.deltaMode === 0 ? event.deltaY : Math.sign(event.deltaY) * WHEEL_LINE;
    };
    box.addEventListener("wheel", wheel, { passive: false });
    return () => box.removeEventListener("wheel", wheel);
  }, []);
  return (
    <Tabs value={active ?? "replies"} className="min-w-0 gap-0 border-b border-border px-sm" data-desk-thread-tabs={tabs.length}>
      <TabsList variant="folder" className="w-full min-w-0" aria-label={t("desk.panel.title")}>
        <TabsTrigger value="replies" data-desk-thread-tab="replies" onClick={onReplies}>{t("desk.panel.replies", { count: replies })}</TabsTrigger>
        <div ref={slide} className={cn("flex min-w-0 flex-1 items-end gap-xxs overflow-x-auto scroll-smooth [scrollbar-width:none] motion-reduce:scroll-auto [&::-webkit-scrollbar]:hidden", SLIDE_FADE[`${hidden.start}-${hidden.end}`])} data-desk-thread-slide={hidden.start || hidden.end ? "overflow" : "fits"} onScroll={edges}>
          {tabs.map((tab) => {
            const ended = tab.card === null || ENDED.has(tab.card.state);
            const trigger = (
              <TabsTrigger key={tab.job} value={tab.job} disabled={tab.pane === null} className={cn("shrink-0", ended && "opacity-(--opacity-secondary)")} data-desk-thread-tab={tab.job} data-desk-thread-tab-ended={ended ? "true" : undefined} onClick={() => onSession(tab)}>
                <SessionTabFace tab={tab} />
              </TabsTrigger>
            );
            return onAction ? (
              <EntryContextMenu key={tab.job} label={t("deskBots.tab.menu")} title={tab.card?.title ?? undefined} items={() => sessionTabMenu(tab, t)} onSelect={(action) => onAction(tab, action)} data-desk-tab-menu={tab.job}>
                {trigger}
              </EntryContextMenu>
            ) : trigger;
          })}
        </div>
      </TabsList>
    </Tabs>
  );
}

/**
 * The top of an open thread (Doop ThreadTop, mockup row-files F1): `스레드` and its `✕`, the first post in two lines at
 * most, which a press opens whole with its chips (B12), its files under it whether it is open or not (D-31), who
 * wrote it, when and on which agent, then the tab strip.
 */
export function DeskThreadTop({ row, page, tabs, posts = null, onClose, onMention }: {
  row: DeskThreadRow;
  page: DeskThreadPage | null;
  tabs: ReactNode;
  /** The thread's posts' right-click, which the first post and its files carry as every post of the thread does (B12). */
  posts?: DeskPostMenu | null;
  onClose: () => void;
  onMention: Parameters<typeof MentionText>[0]["onMention"];
}) {
  const { t } = useInterfaceTranslation();
  const [whole, setWhole] = useState(false);
  useEffect(() => setWhole(false), [row.number]);
  const head = page?.head ?? null;
  // Before the page is read, the row's first files stand in for the post's.
  const files = head?.attachments ?? row.attachments;
  const menu = head && posts ? { post: { item: head.item, who: null, at_ms: head.at_unix_ms, text: head.text, mentions: head.mentions }, actions: posts } : undefined;
  return (
    <div className="flex shrink-0 flex-col bg-sidebar" data-desk-thread-top={row.number}>
      <div className="flex h-(--size-tab-strip) items-center px-lg text-body font-semibold text-foreground">
        <span className="flex-1">{t("desk.panel.title")}</span>
        <Hint label={t("desk.panel.close")}>
          <Button variant="ghost" size="icon-xs" className="text-muted-foreground" aria-label={t("desk.panel.close")} data-desk-thread-close="true" onClick={onClose}><XIcon /></Button>
        </Hint>
      </div>
      {/* The opened post keeps its chips and files pressable, so the fold is a button behind it, not around it. */}
      <PostMenu post={menu?.post ?? NO_POST} menu={menu?.actions}>
      <div className="relative flex min-w-0 px-lg">
        <RowOverlayButton hover={false} className="rounded-none" aria-label={row.title} aria-expanded={whole} data-desk-thread-head="true" onClick={() => setWhole((now) => !now)} />
        <span className="pointer-events-none relative flex min-w-0 flex-col gap-xs text-body text-foreground [&_a]:pointer-events-auto [&_button]:pointer-events-auto">
          {whole && head ? <span className="whitespace-pre-wrap break-words"><MentionText text={head.text} mentions={head.mentions} onMention={onMention} /></span>
            : row.text || !files.length ? <span className="line-clamp-2 min-w-0">{row.text || row.title}</span> : null}
          {files.length ? <div className="pointer-events-auto self-start" data-desk-thread-head-files={files.length}><PicturePreview><SentFiles attachments={files} small menu={menu} /></PicturePreview></div> : null}
        </span>
      </div>
      </PostMenu>
      <p className="flex items-center gap-xxs px-lg pt-xs pb-sm text-micro text-muted-foreground">
        <span>{t("desk.list.me")}</span>
        <span aria-hidden="true">·</span>
        <ThreadClock at={row.at_unix_ms} />
        {row.agent ? <><span aria-hidden="true">·</span><span>{agentProductName(row.agent)}</span></> : null}
      </p>
      {tabs}
    </div>
  );
}
