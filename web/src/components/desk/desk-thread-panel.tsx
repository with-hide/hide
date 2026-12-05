// A Hide Bot thread at the room's right (PRD hide-bot-threads D-15, B11-B16,
// B21, B31, B52; Doop page `봇 스레드 위쪽 정리 (12-04)`, frame ⑦): a tab strip
// of its replies and of each session it started, in the order they started,
// the session tabs sliding past the panel's width and its `✕` at the strip's
// end, and under it the replies with the thread's own box or the session
// tab's panel. The thread's body is read by
// `desk_thread_call` `read`, again whenever its row's `rev` moves; the reply
// being written comes through `desk_live`.

import { EntryContextMenu, type MenuEntry } from "../entry-menu";
import { commandLabel } from "../../shortcutLabels";
import { ArrowUpRightIcon, FolderIcon, WaypointsIcon, XIcon } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { TabMark } from "../../TabMark";
import { callDeskThreads, DESK_THREAD_GONE_MAX } from "../../deskThreadCall";
import { revealedScroll } from "../../areaLayout";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { DeskItem, DeskJob, DeskThreadPage } from "../../snapshot";
import { useShellStore } from "../../store";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuTrigger } from "../ui/dropdown-menu";
import { FilesButton } from "./desk-session";
import { Tabs, TabsList, TabsTrigger } from "../ui/tabs";
import { Hint } from "../ui/tooltip";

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
 * the thread changed is dropped; `reach` reads every reply back to an older
 * one, a find's hit, in one read. Each read names the threads its page's
 * chips point to that are gone (`gone_threads`), and a thread once gone
 * stays gone, so the held page keeps every read's.
 *
 * A sweep keeps the earlier replies where the reader is and checks the
 * threads their chips name (review rounds 2 and 3, C3): each number once,
 * less the ones known gone, a hundred a `gone` call, one call after another,
 * which reaches replies on pages cut short by bytes and replies the core no
 * longer keeps alike. The newest reads do not end it; a failed call (a
 * socket that closed refuses it) leaves it pending, and the connection
 * coming back, the hook's next read or an earlier page read in resumes it,
 * one check at a time (review round 4, C3); a newer sweep starts it over and
 * another thread drops it. An earlier read asked before a sweep
 * is dropped when it answers after it, and the next scroll up asks again.
 */
export function useDeskThreadPage(thread: number, rev: number | null, sweep: number | null): ThreadPageState & { earlier: () => void; reach: (through: number) => void } {
  const [held, setHeld] = useState<ThreadPageState>({ page: null, state: "reading" });
  // Once earlier replies were loaded, a re-read keeps every item older than the new page, the ones that slid off the
  // newest page between two reads too.
  const earlierLoaded = useRef(false);
  const asked = useRef(0);
  const current = useRef(thread);
  // Which sweep the reads answer for: a read asked under an older one is dropped.
  const swept = useRef(sweep);
  const sweeps = useRef(0);
  // The page held, whose chips a sweep's check reads.
  const page = useRef<DeskThreadPage | null>(null);
  // The sweep whose check of the held chips is still to do, and the one whose check is on its way.
  const pending = useRef<number | null>(null);
  const checking = useRef<number | null>(null);
  useEffect(() => {
    current.current = thread;
    earlierLoaded.current = false;
    pending.current = null;
    checking.current = null;
    setHeld({ page: null, state: "reading" });
  }, [thread]);
  useEffect(() => {
    page.current = held.page;
  }, [held.page]);
  // A pending check resumes once nothing else runs it: on the hook's next read, an earlier page read in, or the
  // connection coming back, which a check's call failed on when the socket closed (review round 4, C3).
  const resume = () => {
    if (pending.current === sweeps.current && checking.current !== sweeps.current && page.current) check(sweeps.current, namedThreads(page.current));
  };
  const live = useShellStore((state) => state.connection === "live");
  useEffect(() => {
    if (live) resume();
  }, [live]);
  const check = (round: number, numbers: readonly number[]) => {
    if (numbers.length === 0) {
      pending.current = null;
      checking.current = null;
      return;
    }
    checking.current = round;
    void callDeskThreads({ gone: { threads: numbers.slice(0, DESK_THREAD_GONE_MAX) } }).then((answer) => {
      if (current.current !== thread || round !== sweeps.current) return;
      // Still to do: the hook's next read starts it again.
      if (!answer.ok) return void (checking.current = null);
      setHeld((now) => (now.page ? { ...now, page: { ...now.page, gone_threads: goneOf(now.page, { gone_threads: answer.value.gone }) } } : now));
      check(round, numbers.slice(DESK_THREAD_GONE_MAX));
    });
  };
  useEffect(() => {
    const call = ++asked.current;
    if (swept.current !== sweep) {
      swept.current = sweep;
      sweeps.current += 1;
      checking.current = null;
      if (earlierLoaded.current) pending.current = sweeps.current;
    }
    void callDeskThreads({ read: { thread } }).then((answer) => {
      if (call !== asked.current) return;
      if (!answer.ok) return setHeld((now) => ({ page: now.page, state: answer.code === "thread_not_found" ? "gone" : "failed" }));
      const first = answer.value.items[0]?.id ?? Infinity;
      setHeld((now) => {
        const kept = earlierLoaded.current && now.page ? now.page.items.filter((item) => item.id < first) : [];
        return { page: kept.length && now.page ? { ...answer.value, items: [...kept, ...answer.value.items], more: now.page.more, gone_threads: goneOf(now.page, answer.value) } : answer.value, state: "ready" };
      });
    });
    // The held earlier replies' chips, checked once a sweep whatever the newest reads do.
    resume();
  }, [thread, rev, sweep]);
  // The replies before the held ones, or every reply back to `through` (a find's hit on an older page) in one read.
  const readEarlier = useCallback((through?: number) => {
    const before = held.page?.items[0]?.id;
    if (before === undefined || (through !== undefined && through >= before)) return;
    const round = sweeps.current;
    void callDeskThreads({ read: through === undefined ? { thread, before } : { thread, before, through } }).then((answer) => {
      // Asked before a sweep, it may name a thread the sweep took as kept: the next scroll up asks again.
      if (!answer.ok || current.current !== thread || round !== sweeps.current) return;
      setHeld((now) => {
        // Another thread, or the same earlier replies already in front: this answer is for a page no longer drawn.
        if (!now.page || now.page.items[0]?.id !== before) return now;
        const page = now.page;
        earlierLoaded.current = true;
        return { state: now.state, page: { ...page, items: [...answer.value.items, ...page.items], more: answer.value.more, gone_threads: goneOf(page, answer.value) } };
      });
      // This page's chips are named by its own read; the ones held before it wait on the sweep's check.
      resume();
    });
  }, [held.page, thread]);
  const earlier = useCallback(() => readEarlier(), [readEarlier]);
  useEffect(() => {
    // The first post is the page's head, not an item; it names projects as a reply does.
    const head = held.page ? ({ kind: "user", id: 0, text: held.page.head.text, at_ms: held.page.head.at_unix_ms, mentions: held.page.head.mentions } as DeskItem) : null;
    noteShownThread(thread, held.page && head ? [head, ...held.page.items] : null);
    return () => noteShownThread(thread, null);
  }, [thread, held.page]);
  return { ...held, earlier, reach: readEarlier };
}

/** The threads the chips of a held page name, each once, less the ones it already knows are gone. */
function namedThreads(page: DeskThreadPage): number[] {
  const known = new Set(page.gone_threads);
  const named = new Set<number>();
  const take = (mentions: readonly { kind: string; id: string }[]) => {
    for (const mention of mentions) {
      const number = Number(mention.id);
      if (mention.kind === "thread" && Number.isInteger(number) && number > 0 && !known.has(number)) named.add(number);
    }
  };
  take(page.head.mentions);
  for (const item of page.items) if (item.kind === "user") take(item.mentions);
  for (const message of page.queued) take(message.mentions);
  return [...named];
}

/** The gone threads two reads of one thread name together, each once. */
function goneOf(held: { gone_threads: readonly number[] }, read: { gone_threads: readonly number[] }): number[] {
  return [...new Set([...held.gone_threads, ...read.gone_threads])];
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
      {/* The unread dot first, as a thread row's at its left edge; then a Workspace tab's mark (`TabMark`), its status and the
          mission mark or the agent's, then the title, with nothing after it (operator 2026-12-04). */}
      {card && !card.read && !ENDED.has(card.state) ? <span aria-hidden="true" className="size-(--size-tab-status-dot) rounded-full bg-primary" data-desk-thread-tab-new="true" /> : null}
      {card ? (
        <TabMark
          status={card.mark ? <StatusMark mark={card.mark} read={card.mark_read} /> : null}
          kind={card.agent_kind}
          lead={card.mission ? <WaypointsIcon aria-hidden="true" className="size-(--size-icon) text-muted-foreground" data-desk-thread-tab-mission={card.mission.id} /> : null}
        />
      ) : null}
      <span className="max-w-(--size-tab-preferred) truncate">{card?.title ?? tab.job}</span>
    </>
  );
}

/**
 * The status marks before `작업공간 ↗`: one per session standing in the thread's tab, the mark its session tab wears,
 * so how many run there and whose move is next read at a glance (Doop `Bot group tab 12-04` ④, the drawing's `●●○`).
 * One name says them all, the count and how many work, since a row of dots has no words of its own.
 */
function WorkspaceMarks({ sessions }: { sessions: readonly ThreadSessionTab[] }) {
  const { t } = useInterfaceTranslation();
  if (sessions.length === 0) return null;
  const working = sessions.filter((tab) => tab.card?.mark === "going").length;
  return (
    <span role="img" aria-label={t("desk.panel.workspaceSessions", { count: sessions.length, working })} className="inline-flex shrink-0 items-center pr-xxs" data-desk-thread-workspace-marks={sessions.length}>
      {sessions.map((tab) => <StatusMark key={tab.job} mark={tab.card?.mark ?? null} read={tab.card?.mark_read ?? false} data-desk-thread-workspace-mark={tab.job} />)}
    </span>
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

/** A project the thread's sessions went to, as the replies tab's `파일` lists it: its name and its home checkout's folder. */
export type ThreadFolder = { id: string; label: string; path: string };

/**
 * ⇧⌘E on a thread's replies tab (`deskFilesRequest`), pressed as its `파일` is: one project's folder toggles and several
 * open the pick (`picking`); with no project listed there is no `파일`, so the chord leaves a diagnostic, as
 * `deskToggleExplorer` does where it cannot act. Only a request made while the tab stands counts, not the count it
 * found when it came. The caller holds it above its own early return, so a row drawn empty still hears the chord.
 */
export function useThreadFilesRequest(request: number, folders: readonly ThreadFolder[], onToggle: (project: string) => void): { picking: boolean; onPicking: (open: boolean) => void } {
  const [picking, onPicking] = useState(false);
  const seen = useRef(request);
  const one = folders.length === 1 ? folders[0]!.id : null;
  const none = folders.length === 0;
  useEffect(() => {
    if (request === seen.current) return;
    seen.current = request;
    if (none) return useShellStore.getState().noteDiagnostic("desk files: the thread's replies list no project's folder");
    if (one) onToggle(one);
    else onPicking(true);
  }, [request, one, none, onToggle]);
  return { picking, onPicking };
}

/**
 * The replies tab's `파일` at its row's right end (Doop 12-04 ⑨, 3): the Explorer of the project the thread worked in on
 * Desk's desk, toggled by a press; with several projects a press first opens `파일 트리 열기`, one row per project, its
 * name and folder, `picking` saying it is open (`useThreadFilesRequest`, which ⇧⌘E opens too). `shown` is the project
 * whose folder the column lists now. The caller draws none for a thread with no listed project.
 */
export function ThreadFilesButton({ folders, shown, chord, picking, onPicking, onToggle }: { folders: readonly ThreadFolder[]; shown: string | null; chord: string | null; picking: boolean; onPicking: (open: boolean) => void; onToggle: (project: string) => void }) {
  const { t } = useInterfaceTranslation();
  const one = folders.length === 1 ? folders[0]! : null;
  if (one) {
    return (
      <Hint label={t("desk.room.files")} shortcut={chord ?? undefined}>
        <FilesButton open={shown === one.id} className="shrink-0" data-desk-thread-files="1" onClick={() => onToggle(one.id)} />
      </Hint>
    );
  }
  return (
    <DropdownMenu open={picking} onOpenChange={onPicking}>
      <Hint label={t("desk.room.files")} shortcut={chord ?? undefined}>
        <DropdownMenuTrigger asChild>
          <FilesButton open={shown !== null} menu className="shrink-0" data-desk-thread-files={String(folders.length)} />
        </DropdownMenuTrigger>
      </Hint>
      <DropdownMenuContent align="end" className="w-(--size-pr-popover)" data-desk-thread-folders={folders.length}>
        <DropdownMenuLabel>{t("desk.room.filesPick")}</DropdownMenuLabel>
        {folders.map((folder) => (
          <DropdownMenuItem key={folder.id} data-desk-thread-folder={folder.id} data-shown={shown === folder.id ? "true" : undefined} onSelect={() => onToggle(folder.id)}>
            <FolderIcon aria-hidden="true" />
            <span className="max-w-[50%] shrink-0 truncate text-foreground">{folder.label}</span>
            <span className="min-w-0 flex-1 truncate text-caption text-muted-foreground" title={folder.path}>{folder.path}</span>
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/**
 * The thread's top (Doop ThreadTab; PRD Hide Bot 2 D-37, B39, drawing tabs.html; Doop page `봇 스레드 위쪽 정리 (12-04)`,
 * frame ⑦): one tab strip, `답글 n` at the left and a tab per session the thread started after it, then, while the
 * thread has a tab in the Workspace, `작업공간 ↗` led by a status mark per session standing in that tab (Doop `Bot group
 * tab 12-04` ④, `WorkspaceButton`), and the thread's `✕`, which goes
 * back to 개요, at its right end. No line above it names the bot, its agent or its model: the reply box's agent
 * bar and a session's own name them. Past the strip's width the session tabs slide under `답글 n`, by two fingers or
 * the wheel, with no scrollbar, a fade at the edge that hides more, and the chosen tab sliding into sight by itself
 * (`revealedScroll`, as a work area's tab strip does). An ended session's tab stays, dimmed, and opens its record.
 */
export function ThreadTabStrip({ thread, replies, tabs, active, onReplies, onSession, onAction, onClose, workspace }: {
  /** The thread's number. */
  thread: number;
  replies: number;
  tabs: readonly ThreadSessionTab[];
  active: string | null;
  onReplies: () => void;
  onSession: (tab: ThreadSessionTab) => void;
  /**
   * `작업공간 ↗` at the strip's right end, which opens the thread's tab (Doop `Bot group tab 12-04` ④), and the sessions
   * standing in that tab, in the order the thread started them; absent while the thread has none.
   */
  workspace?: { sessions: readonly ThreadSessionTab[]; onOpen: () => void };
  /** A session tab's right-click (PRD Hide Bot 2 B12, drawing ⑥ `세션 탭`); absent, a tab has no menu. */
  onAction?: (tab: ThreadSessionTab, action: SessionTabAction) => void;
  onClose: () => void;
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
    <Tabs value={active ?? "replies"} className="min-w-0 shrink-0 flex-row items-center gap-xs border-b border-border bg-sidebar px-sm" data-desk-thread-top={thread} data-desk-thread-tabs={tabs.length}>
      <TabsList variant="folder" className="min-w-0 flex-1 self-end" aria-label={t("desk.panel.title")}>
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
      {workspace ? (
        <Button variant="secondary" size="sm" className="shrink-0 gap-xxs px-sm text-caption" data-desk-thread-workspace="true" onClick={workspace.onOpen}>
          <WorkspaceMarks sessions={workspace.sessions} />
          {t("desk.panel.workspace")}
          <ArrowUpRightIcon aria-hidden="true" className="size-(--size-icon-sm)" />
        </Button>
      ) : null}
      <Hint label={t("desk.panel.close")}>
        <Button variant="ghost" size="icon-xs" className="shrink-0 text-muted-foreground" aria-label={t("desk.panel.close")} data-desk-thread-close="true" onClick={onClose}><XIcon /></Button>
      </Hint>
    </Tabs>
  );
}
