// A Hide Bot thread at the room's right (PRD hide-bot-threads D-15, B11-B16,
// B21, B31, B52; final.html ⑥⑦, operator 2026-12-05; operator decision
// 2026-12-09, thread #66): its head, one row in the window, which opens the
// left with the thread's list and leads to the Workspace where its sessions
// live, and under it the replies with
// the thread's own box. The thread's body is read by
// `desk_thread_call` `read`, again whenever its row's `rev` moves; the reply
// being written comes through `desk_live`.

import { headFaceBot, headWords } from "../../botTalk";
import { TalkFace, useTalkNames } from "./bot-talk";
import { ThreadPostHint } from "./thread-post-hint";
import { ArrowUpRightIcon, ChevronLeftIcon, EllipsisIcon, FolderIcon, PanelLeftCloseIcon, PanelLeftOpenIcon } from "lucide-react";
import { memo, useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { ENDED_JOB_STATES, textMentions } from "../../desk";
import { forgetThread, keepThread, keptThread, keptUnder, linkedCore } from "../../keptThreads";
import { keepThreadWindow } from "../../threadHistory";
import { callDeskThreads, DESK_THREAD_GONE_MAX } from "../../deskThreadCall";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { DeskItem, DeskJob, DeskThreadPage, DeskThreadRow } from "../../snapshot";
import { useShellStore } from "../../store";
import { useUiStore } from "../../ui";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuTrigger } from "../ui/dropdown-menu";
import { FilesButton } from "./desk-session";
import { UnseenMark } from "./desk-job-card";
import { MarkWithCornerDot } from "../bot-mark";
import { RowButton } from "../ui/row-button";
import { Hint, Tooltip, TooltipContent, TooltipTrigger } from "../ui/tooltip";
import { threadTabName } from "../../threadTabs";
import { AgentMark } from "../../AgentMark";
import { EntryDropdown, type MenuEntry } from "../entry-menu";
import { ThreadMark } from "./thread-mark";
import { threadRowMenu, type ThreadRowAction } from "./thread-row-menu";
import { ThreadAutoMark } from "./thread-face";

/** What the window holds of a thread's body: being read, with the page it was left on when that was kept, read, refused as gone (B45), or not read. */
export type ThreadPageState = { page: DeskThreadPage | null; state: "reading" | "ready" | "gone" | "failed"; /** Why it could not be read. */ code?: string };

/** The pages this window draws now, the conversation's in the centre and the thread's at the right: ⌘P reads the project one named last. */
const shown = new Map<number, readonly DeskItem[]>();

/** `thread`'s page items as the window shows them now; null when it leaves. */
export function noteShownThread(thread: number, items: readonly DeskItem[] | null): void {
  if (items) shown.set(thread, items);
  else shown.delete(thread);
}

/** The items of `thread`'s page while it is shown, else none. */
export function shownThreadItems(thread: number | null): readonly DeskItem[] {
  return thread === null ? [] : (shown.get(thread) ?? []);
}

/** The hook's own copy of `thread`'s page: the core run it is from, what it was read under (`keptUnder`), and whether earlier replies were loaded into it: a re-read then keeps every item older than the new page, the ones that slid off the newest page between two reads too. */
type Held = ThreadPageState & { of: number | null; core: string | null; under: string | null; earlier: boolean };

/** `thread` before its first read: its kept page when `keep` and one may be drawn, else nothing. */
function opened(thread: number | null, keep: boolean): Held {
  const kept = keep && thread !== null ? keptThread(thread) : null;
  return { of: thread, page: kept?.page ?? null, state: "reading", core: linkedCore(useShellStore.getState()), under: null, earlier: kept?.earlier ?? false };
}

/** Whether a page read from core run `held` is one `asked` answers on; one read while no run was known is. */
const sameRun = (held: string | null, asked: string | null): boolean => held === null || asked === null || held === asked;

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
 * is dropped when it answers after it, and the next scroll up asks again. With no thread (a bot never talked to, a new
 * thread not sent yet) it holds and reads nothing.
 *
 * With `keep`, a thread left and come back to stands on the page it was left on from the first paint (`keptThreads.ts`),
 * `state` saying `reading` until the read behind it answers; one refused or not read takes the kept page off the screen.
 * The link to the core coming back reads again, and a page another core run answered is replaced whole.
 */
export function useDeskThreadPage(thread: number | null, rev: number | null, sweep: number | null, keep = false): ThreadPageState & { earlier: () => void; later: () => void; reach: (through: number) => void } {
  const [last, setHeld] = useState<Held>(() => opened(thread, keep));
  let held = last;
  // Another thread starts from its own page before anything of the one before it is drawn.
  if (held.of !== thread) setHeld((held = opened(thread, keep)));
  const asked = useRef(0);
  const paging = useRef<string | null>(null);
  const current = useRef(thread);
  // Which sweep the reads answer for: a read asked under an older one is dropped.
  const swept = useRef(sweep);
  const sweeps = useRef(0);
  // What is held, whose chips a sweep's check reads and which is kept when the thread is left.
  const latest = useRef(held);
  // The sweep whose check of the held chips is still to do, and the one whose check is on its way.
  const pending = useRef<number | null>(null);
  const checking = useRef<number | null>(null);
  useEffect(() => {
    current.current = thread;
    paging.current = null;
    pending.current = null;
    checking.current = null;
    return () => {
      const left = latest.current;
      // One whose chips a sweep's check has not gone through would come back with a gone thread's chip undimmed.
      if (keep && thread !== null && left.of === thread && left.state === "ready" && left.page && pending.current === null) keepThread(thread, left.under, left.page, left.earlier);
    };
  }, [thread]);
  useEffect(() => {
    latest.current = held;
  }, [held]);
  // A pending check resumes once nothing else runs it: on the hook's next read, an earlier page read in, or the
  // connection coming back, which a check's call failed on when the socket closed (review round 4, C3).
  const resume = () => {
    if (pending.current === sweeps.current && checking.current !== sweeps.current && latest.current.page) check(sweeps.current, namedThreads(latest.current.page));
  };
  const live = useShellStore((state) => state.connection === "live");
  const core = useShellStore(linkedCore);
  const linked = useRef(core);
  useEffect(() => {
    if (live) resume();
  }, [live]);
  const check = (round: number, numbers: readonly number[]) => {
    if (numbers.length === 0 || thread === null) {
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
    const dropped = linked.current !== null && core === null;
    linked.current = core;
    if (thread === null) return;
    if (swept.current !== sweep) {
      swept.current = sweep;
      sweeps.current += 1;
      checking.current = null;
      if (latest.current.earlier) pending.current = sweeps.current;
    }
    // Nothing can be asked now; the link coming back reads it again.
    if (dropped) return;
    const under = keptUnder();
    void callDeskThreads({ read: { thread } }).then((answer) => {
      if (call !== asked.current) return;
      if (!answer.ok) {
        forgetThread(thread);
        // A kept page no read has confirmed goes with the refusal, and so does another core run's; one read from this core stays under it.
        return setHeld((now) => ({ ...now, page: now.state === "reading" || !sameRun(now.core, core) ? null : now.page, state: answer.code === "thread_not_found" ? "gone" : "failed", code: answer.code }));
      }
      const first = answer.value.items[0]?.id;
      const carried = new Set(answer.value.items.map((item) => item.id));
      setHeld((now) => {
        // Another core run's page, or none, has nothing to join: this one stands alone.
        const before = sameRun(now.core, core) ? now.page : null;
        const ready = { of: thread, state: "ready", core: core ?? now.core, under, earlier: before !== null && now.earlier } as const;
        // The earlier items kept are those held before the newest page's first, by where they stand: a message keeps the number it was taken with, so the order of the numbers is not the thread's.
        // A refresh while reading away from the end must not join two disjoint pages.
        if (before?.newer) return { ...ready, page: { ...answer.value, items: before.items, more: before.more, newer: true, gone_threads: goneOf(before, answer.value) } };
        const shown = before?.items ?? [];
        const at = shown.findIndex((item) => item.id === first);
        const kept = now.earlier ? (at >= 0 ? shown.slice(0, at) : shown.filter((item) => !carried.has(item.id))) : [];
        if (!kept.length || !before || (at < 0 && answer.value.more)) return { ...ready, page: answer.value };
        const items = keepThreadWindow([...kept, ...answer.value.items], true);
        return { ...ready, page: { ...answer.value, items, more: before.more || items.length < kept.length + answer.value.items.length, gone_threads: goneOf(before, answer.value) } };
      });
    });
    // The held earlier replies' chips, checked once a sweep whatever the newest reads do.
    resume();
  }, [thread, rev, sweep, core]);
  // Read one adjacent page, or jump directly to the page of a find hit.
  const move = useCallback((way: "before" | "after" | "through", through?: number) => {
    const shown = held.page;
    if (!shown || thread === null || (through !== undefined && shown.items.some((item) => item.id === through))) return;
    const cursor = way === "through" ? through : way === "after" ? shown.items.at(-1)?.id : shown.items[0]?.id;
    const round = sweeps.current;
    const key = `${thread}:${round}:${way}:${cursor}`;
    if (cursor === undefined || paging.current === key) return;
    paging.current = key;
    void callDeskThreads({ read: { thread, [way]: cursor } }).then((answer) => {
      if (paging.current !== key) return;
      paging.current = null;
      if (!answer.ok || current.current !== thread || round !== sweeps.current) return;
      const incoming = answer.value;
      setHeld((now) => {
        const page = now.page;
        if (!page) return now;
        if (way === "through") return { ...now, earlier: true, page: incoming };
        const forward = way === "after";
        if ((forward ? page.items.at(-1)?.id : page.items[0]?.id) !== cursor) return now;
        const joined = forward ? [...page.items, ...incoming.items] : [...incoming.items, ...page.items];
        const items = keepThreadWindow(joined, forward);
        const cut = items.length < joined.length;
        const more = forward ? page.more || cut : incoming.more;
        const newer = forward ? incoming.newer : page.newer || cut;
        const gone = goneOf(page, incoming);
        const visible = cut ? new Set(namedThreads({ ...page, items, gone_threads: [] })) : null;
        return { ...now, earlier: true, page: { ...page, items, more, newer, threads: incoming.threads, gone_threads: visible ? gone.filter((id) => visible.has(id)) : gone } };
      });
      resume();
    });
  }, [held.page, thread]);
  const earlier = useCallback(() => move("before"), [move]);
  const later = useCallback(() => move("after"), [move]);
  const reach = useCallback((id: number) => move("through", id), [move]);
  useEffect(() => {
    // The first post is the page's head, not an item; it names projects as a reply does, and a thread can start from it.
    const head: DeskItem | null = held.page ? { kind: "user", id: held.page.head.item, text: held.page.head.text, at_ms: held.page.head.at_unix_ms, mentions: held.page.head.mentions, attachments: held.page.head.attachments, author: held.page.head.author } : null;
    if (thread === null) return;
    noteShownThread(thread, held.page && head ? [head, ...held.page.items] : null);
    return () => noteShownThread(thread, null);
  }, [thread, held.page]);
  return { page: held.page, state: held.state, code: held.code, earlier, later, reach };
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
  for (const item of page.items) {
    if (item.kind === "user") take(item.mentions);
    // A reply names threads in its words alone (`@thread(<n> <title>)`, mission-132).
    else if (item.kind === "reply") take(textMentions(item.text, []));
  }
  for (const message of page.queued) take(message.mentions);
  return [...named];
}

/** The gone threads two reads of one thread name together, each once. */
function goneOf(held: { gone_threads: readonly number[] }, read: { gone_threads: readonly number[] }): number[] {
  return [...new Set([...held.gone_threads, ...read.gone_threads])];
}

/** A session the thread started (D-15, D-28): its card, its pane once it has one, ended or not. */
export type ThreadSession = { job: string; pane: string | null; card: DeskJob | null };

/** Every session the thread started, in the order it started them (D-15, D-28). */
export function threadSessions(page: DeskThreadPage | null, cards: Readonly<Record<string, DeskJob>>): ThreadSession[] {
  return (page?.spawned ?? []).map((one) => ({ job: one.job_id, pane: cards[one.job_id]?.pane_id ?? one.pane_id, card: cards[one.job_id] ?? one.card }));
}

/** The sessions of the thread still standing somewhere, awake or asleep, each of which `작업공간 ↗` wears a status mark for. */
export function standingSessions(sessions: readonly ThreadSession[]): ThreadSession[] {
  return sessions.filter((one) => one.pane !== null && one.card !== null && !ENDED_JOB_STATES.has(one.card.state));
}

/** A session in the list under the workspace marks: its mark, its name and its state in the task list's words. */
export type ThreadSessionLine = { session: ThreadSession; name: string; words: string };

/** A project the thread's sessions went to, as the replies tab's `파일` lists it: its name and its home checkout's folder. */
export type ThreadFolder = { id: string; label: string; path: string };

/**
 * ⇧⌘E on a thread's replies tab (`deskFilesRequest`), pressed as its `파일` is (`onPress`, `threadFilesPress`): a project
 * opens or closes at once, and several with none remembered open the pick (`picking`); with no project listed there is
 * no `파일`, so the chord leaves a diagnostic, as `deskToggleExplorer` does where it cannot act. Only a request made while
 * the tab stands counts, not the count it found when it came. The caller holds it above its own early return, so a row
 * drawn empty still hears the chord.
 */
export function useThreadFilesRequest(request: number, onPress: () => boolean): { picking: boolean; onPicking: (open: boolean) => void } {
  const [picking, onPicking] = useState(false);
  const seen = useRef(request);
  useEffect(() => {
    if (request === seen.current) return;
    seen.current = request;
    if (onPress()) onPicking(true);
  }, [request, onPress]);
  return { picking, onPicking };
}

/**
 * A thread's `파일` at the right end of its list column's head (`ListHead`; mission-152, design.md settled 2): the file
 * tree of the project the thread worked in, in the left's column; its head's `⋯` holds the same (`ThreadMoreMenu`). A
 * press is the thread's one rule (`onPress`, `threadFilesPress`), true when it asks for the pick: with several projects
 * and none remembered the press opens `파일 트리 열기`, one row per project, its name and folder, `picking` saying it is
 * open, and a row opens that project (`onPick`). Its hint names the project a press opens, `파일` alone while none is
 * decided. `shown` is the project whose folder the column lists now, the list icon standing for it while the tree does;
 * dimmed, pressing nothing, for a thread with no project listed.
 */
export function ThreadFilesButton({ folders, shown, remembered = null, chord, picking, onPicking, onPress, onPick, ...data }: { folders: readonly ThreadFolder[]; shown: string | null; /** The project this thread remembers opening, still listed. */ remembered?: string | null; chord: string | null; picking: boolean; onPicking: (open: boolean) => void; onPress: () => boolean; onPick: (project: string) => void } & { [mark: `data-${string}`]: string | undefined }) {
  const { t } = useInterfaceTranslation();
  const target = folders.length === 1 ? folders[0]! : folders.find((folder) => folder.id === remembered) ?? null;
  const hint = shown !== null ? t("panes.lane.toList") : target ? `${t("desk.room.files")} · ${target.label}` : t("desk.room.files");
  const marks = { "data-desk-thread-files": String(folders.length), ...data };
  if (folders.length <= 1) {
    return (
      <Hint label={hint} shortcut={chord ?? undefined}>
        <FilesButton open={shown !== null} back disabled={folders.length === 0} size="icon" className="shrink-0" onClick={() => onPress()} {...marks} />
      </Hint>
    );
  }
  return (
    <DropdownMenu open={picking} onOpenChange={(open) => (open ? onPress() && onPicking(true) : onPicking(false))}>
      <Hint label={hint} shortcut={chord ?? undefined}>
        <DropdownMenuTrigger asChild>
          <FilesButton open={shown !== null} back menu size="icon" className="shrink-0" {...marks} />
        </DropdownMenuTrigger>
      </Hint>
      <ThreadFolderPick folders={folders} shown={shown} onPick={onPick} />
    </DropdownMenu>
  );
}

/** `파일 트리 열기`: one row per project the thread worked in, its name and folder, the one shown marked; a row opens it. */
export function ThreadFolderPick({ folders, shown, onPick }: { folders: readonly ThreadFolder[]; shown: string | null; onPick: (project: string) => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <DropdownMenuContent align="end" className="w-(--size-pr-popover)" data-desk-thread-folders={folders.length}>
      <DropdownMenuLabel>{t("desk.room.filesPick")}</DropdownMenuLabel>
      {folders.map((folder) => (
        <DropdownMenuItem key={folder.id} data-desk-thread-folder={folder.id} data-shown={shown === folder.id ? "true" : undefined} onSelect={() => onPick(folder.id)}>
          <FolderIcon aria-hidden="true" />
          <span className="max-w-[50%] shrink-0 truncate text-foreground">{folder.label}</span>
          <span className="min-w-0 flex-1 truncate text-caption text-muted-foreground" title={folder.path}>{folder.path}</span>
        </DropdownMenuItem>
      ))}
    </DropdownMenuContent>
  );
}

/** What the thread's head carries. */
type ThreadHeadProps = {
  thread: number;
  /** Its title: Hide AI's, else its first post's first line (PRD bot-thread-analysis D-05, B1, B3). */
  title: string;
  /** Its row, whose status dot and agent logo lead the title; none while the window holds none. */
  row: DeskThreadRow | null;
  /** `작업공간 ↗` and the sessions it marks; null while the thread has no session standing anywhere and no tab. */
  workspace: WorkspaceChipProps | null;
  /** `‹`: the 스레드 tab's list stands again where it was left. */
  onBack: () => void;
  /** Its first post as the title's hover shows it (`threadPost`, B2); null for none. */
  post?: string | null;
  /** The title pressed: the conversation goes to the message the thread started from (contract B23); null for one that started from none. */
  onStart?: (() => void) | null;
  /** The left's toggle with its count and dot (`ThreadPanelToggle`). */
  panel: ReactNode;
  /** The mission chips and the PR chip, each opening the left's list at its item. */
  chips: ReactNode;
  /** `⋯`: the thread's `파일` (⇧⌘E) and its menu (`ThreadMoreMenu`). */
  more: ReactNode;
};

/**
 * The thread's head in the 스레드 tab, one row (mission-168 frame 1, design.md settled 2): `‹`, which gives the tab's list
 * back, the thread's status dot and its agent's logo, `<its title> #n`, its first post on hover; then the mission and PR
 * chips, which open the left at their line of the list, `작업공간 ↗`, the left's toggle with the list's count and dot, and
 * `⋯`, which holds the thread's `파일` and its menu. The phone's is its page head (`PageHead`). A session's pane head starts
 * its second row with `#n`, back here (`PaneThreadChip`), so the two heads point at each other.
 */
export function ThreadHead({ thread, title, row, workspace, onBack, post = null, onStart = null, panel, chips, more }: ThreadHeadProps) {
  const name = threadTabName(thread, title);
  return (
    <header className="@container/pane flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border pl-xs pr-xs text-caption" data-desk-thread-top={thread} data-desk-thread-head-row="1">
      <BackButton onBack={onBack} />
      {row ? <HeadMarks row={row} /> : null}
      <ThreadPostHint post={post} label={name} reveals>
        <h2 className="flex min-w-0 flex-1 gap-xs truncate text-body font-semibold text-foreground" data-desk-thread-title={thread}>
          <StartPress onPress={onStart}><ThreadAutoMark thread={thread} /><span className="min-w-0 truncate">{title}</span><span className="shrink-0 font-normal text-muted-foreground">#{thread}</span></StartPress>
          {row ? <TalkHeadWords row={row} /> : null}
        </h2>
      </ThreadPostHint>
      {/* The chips give way before the title: past their share a mission chip's name is cut short, its whole in its hint. */}
      <div className="flex min-w-0 max-w-[45%] shrink items-center gap-xs overflow-hidden text-muted-foreground" data-desk-thread-chips="true">{chips}</div>
      {workspace ? <WorkspaceChip {...workspace} /> : null}
      {panel}
      {more}
    </header>
  );
}

/** The thread's status dot and its agent's logo, drawn again only when its row changes, not as its box is typed in. */
const HeadMarks = memo(function HeadMarks({ row }: { row: DeskThreadRow }) {
  // While more than its room's bot takes part, the face of the bot that takes its messages stands for its agent (PRD bot-to-bot-talk 3).
  const face = headFaceBot(row);
  return <span className="flex shrink-0 items-center gap-xs" data-desk-thread-head-marks="true"><ThreadMark row={row} />{face !== null ? <TalkFace bot={face} row={row} size="line" /> : row.agent ? <AgentMark kind={row.agent} /> : null}</span>;
});

/** `· 마케팅이 답해요`, `· Hide가 불렀어요`, `· 마케팅도 함께해요` after a head's number (frames 2, 3, 7); nothing for its room's bot alone. */
function TalkHeadWords({ row }: { row: DeskThreadRow }) {
  const { t, i18n } = useInterfaceTranslation();
  const names = useTalkNames(row, true);
  const words = headWords(row, names, t, i18n.language);
  return words ? <span className="min-w-0 shrink truncate text-caption font-normal text-muted-foreground" data-desk-thread-with="true">· {words}</span> : null;
}

/** `‹` at a thread's head: the 스레드 tab's list again. */
function BackButton({ onBack }: { onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <Hint label={t("desk.panel.back")}>
      <Button variant="ghost" size="icon" className="shrink-0 text-muted-foreground" aria-label={t("desk.panel.back")} data-desk-thread-back="true" onClick={onBack}><ChevronLeftIcon /></Button>
    </Hint>
  );
}

/** A head's title as a press back to the message its thread started from, or as words for a thread that started from none. */
function StartPress({ onPress, children }: { onPress: (() => void) | null; children: ReactNode }) {
  return onPress ? <Button variant="text" size="inline" className="min-w-0 justify-start gap-xs font-semibold text-foreground" onClick={onPress} data-desk-thread-start="title">{children}</Button> : <>{children}</>;
}

/** The head of a new thread not sent yet (contract B6, drawing 07): `‹` back to the tab's list, and `새 스레드`, with no number, panel or project until its first message. */
export function StartHead({ onBack }: { onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <header className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-xs text-caption" data-desk-start-head="true">
      <BackButton onBack={onBack} />
      <h2 className="min-w-0 flex-1 truncate text-body font-semibold text-foreground">{t("desk.talk.new")}</h2>
    </header>
  );
}

/** What a thread's `⋯` picks: its `파일`, one project's when it worked in several, or an action of its menu. */
export type ThreadMoreId = "files" | `files:${string}` | "automation" | Exclude<ThreadRowAction, "open">;

/**
 * A thread's `⋯` (design.md settled 2): its `파일`, the file tree of the project it worked in at the left (⇧⌘E, one rule
 * with the left's explorer, `threadFilesPress`), one item per project when it worked in several, dimmed with its reason
 * when in none; then its menu as its row's (`threadRowMenu`), but `열기`. ⇧⌘E asking which project opens it (`picking`).
 * An automation's thread starts it with `자동화 보기` (`onAutomation`, the operator's 자동화 ⇄ 스레드 mockup), before `반복하기`.
 */
export function ThreadMoreMenu({ row, folders, chord, picking, onPicking, onFiles, onPick, onMenu, onAutomation = null }: { row: DeskThreadRow | null; folders: readonly ThreadFolder[]; chord: string | null; picking: boolean; onPicking: (open: boolean) => void; onFiles: () => void; onPick: (project: string) => void; onMenu: (action: Exclude<ThreadRowAction, "open">) => void; onAutomation?: (() => void) | null }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const files: MenuEntry<ThreadMoreId>[] = folders.length > 1
    ? folders.map((folder) => ({ id: `files:${folder.id}`, label: `${t("desk.room.files")} · ${folder.label}`, unavailable: null }))
    : [{ id: "files", label: folders.length === 1 ? `${t("desk.room.files")} · ${folders[0]!.label}` : t("desk.room.files"), unavailable: folders.length === 0 ? t("desk.panel.filesNone") : null, shortcut: chord ?? undefined }];
  const menu = row ? threadRowMenu(row, t).filter((entry): entry is MenuEntry<Exclude<ThreadRowAction, "open">> => entry.id !== "open") : [];
  // `반복하기` heads the menu over `파일` (round-3 정한 것 4).
  const repeat = menu.filter((entry) => entry.id === "repeat");
  const rest = menu.filter((entry) => entry.id !== "repeat");
  const automation: MenuEntry<ThreadMoreId>[] = onAutomation ? [{ id: "automation", label: t("autoCard.automationOpen"), icon: "automation", unavailable: null }] : [];
  const items: MenuEntry<ThreadMoreId>[] = [...automation, ...repeat, ...files.map((entry, index) => (index === 0 && repeat.length + automation.length > 0 ? { ...entry, separated: true } : entry)), ...rest.map((entry, index) => (index === 0 ? { ...entry, separated: true } : entry))];
  const label = t("desk.panel.menu");
  return (
    <EntryDropdown
      label={label}
      items={items}
      open={open || picking}
      onOpenChange={(next) => { setOpen(next); if (!next) onPicking(false); }}
      onSelect={(id) => (id === "automation" ? onAutomation?.() : id === "files" ? onFiles() : id.startsWith("files:") ? onPick(id.slice("files:".length)) : onMenu(id as Exclude<ThreadRowAction, "open">))}
      data-desk-thread-more-menu={String(row?.number ?? "")}
      trigger={<Button variant="ghost" size="icon" className="shrink-0 text-muted-foreground" aria-label={label} data-desk-thread-more="true" data-desk-thread-files={String(folders.length)}><EllipsisIcon /></Button>}
    />
  );
}

/**
 * The head's panel toggle (operator decision 2026-12-09, thread #66, frame 1): `PanelLeftOpen` while the left is folded,
 * `PanelLeftClose` while it shows, and how many lines the thread's list holds; an orange dot while the thread waits on
 * the operator (its row's mark, as its line in 내 차례 reads it), else a green one while a View it opened is not looked at.
 * Its hint ends in ⌘E as this system writes it (`chord`), which does what the press does (operator, thread #94,
 * 2026-12-11).
 */
export function ThreadPanelToggle({ open, count, asks, unseen, chord, onToggle }: { open: boolean; count: number; asks: boolean; unseen: boolean; chord: string | null; onToggle: () => void }) {
  const { t } = useInterfaceTranslation();
  const Icon = open ? PanelLeftCloseIcon : PanelLeftOpenIcon;
  const label = [t(open ? "desk.opened.shut" : "desk.opened.open"), asks ? t("desk.opened.waits") : unseen ? t("desk.outputs.unseen") : null].filter(Boolean).join(" · ");
  return (
    <Hint label={label} shortcut={chord ?? undefined}>
      <Button variant={open ? "tint" : "ghost"} size="sm" className="relative h-(--size-control) shrink-0 gap-xxs px-xs font-mono text-body tabular-nums" aria-label={`${label} · ${count}`} aria-expanded={open} onClick={onToggle} data-desk-thread-toggle={open ? "open" : "closed"} data-desk-thread-toggle-dot={asks ? "turn" : unseen ? "look" : undefined}>
        <MarkWithCornerDot dot={asks ? <StatusMark mark="turn" /> : unseen ? <UnseenMark /> : null}>
          <Icon aria-hidden="true" className="size-(--size-icon)" />
        </MarkWithCornerDot>
        {count}
      </Button>
    </Hint>
  );
}

type WorkspaceChipProps = {
  /** The sessions standing somewhere, in the order the thread started them, each with its name and state. */
  lines: readonly ThreadSessionLine[];
  /** `작업공간 ↗`: the thread's tab in front, else its first session's pane. */
  onOpen: () => void;
  /** A session's mark or its line pressed: that session's pane. */
  onSession: (session: ThreadSession) => void;
};

/**
 * `작업공간 ↗`, led by one status mark per session of the thread standing somewhere (final.html ⑦), the mark its sidebar
 * row wears (`StatusMark`), so how many run and whose move is next read at a glance. The marks under the pointer list
 * each session's name and state in the task list's words (쉬는 중, 내 차례, 잠듦), a line pressed going to that session's pane, and a press
 * on the marks themselves goes to the one session there is, or opens that list. The words go to the Workspace.
 */
function WorkspaceChip({ lines, onOpen, onSession }: WorkspaceChipProps) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (!open) return;
    return useUiStore.getState().pushTooltip(() => setOpen(false));
  }, [open]);
  const working = lines.filter((line) => line.session.card?.mark === "going").length;
  const names = lines.map((line) => (line.words ? `${line.name} · ${line.words}` : line.name)).join(", ");
  return (
    <span className="flex h-(--size-sidebar-line) shrink-0 items-center rounded-sm bg-secondary" data-desk-thread-workspace="true">
      {lines.length > 0 ? (
        <Tooltip open={open} onOpenChange={setOpen} disableHoverableContent={false}>
          <TooltipTrigger asChild>
            <Button
              variant="text"
              size="inline"
              aria-label={`${t("desk.panel.workspaceSessions", { count: lines.length, working })}: ${names}`}
              className="h-full shrink-0 gap-xxs rounded-none rounded-l-sm pl-xs hover:fill-hovered"
              data-desk-thread-workspace-marks={lines.length}
              onClick={() => (lines.length === 1 ? onSession(lines[0]!.session) : setOpen(true))}
            >
              {lines.map((line) => <StatusMark key={line.session.job} mark={line.session.card?.mark ?? null} read={line.session.card?.mark_read ?? false} className="size-(--size-status-mark)" data-desk-thread-workspace-mark={line.session.job} />)}
            </Button>
          </TooltipTrigger>
          <TooltipContent side="bottom" align="start" className="pointer-events-auto w-(--size-pr-popover) max-w-(--size-pr-popover) p-xxs text-left" data-desk-thread-sessions={lines.length}>
            {lines.map((line) => (
              <RowButton key={line.session.job} className="gap-sm text-caption" data-desk-thread-session={line.session.job} onClick={() => { setOpen(false); onSession(line.session); }}>
                <StatusMark mark={line.session.card?.mark ?? null} read={line.session.card?.mark_read ?? false} />
                <span className="min-w-0 flex-1 truncate text-foreground">{line.name}</span>
                {line.words ? <span className="shrink-0 text-muted-foreground">{line.words}</span> : null}
              </RowButton>
            ))}
          </TooltipContent>
        </Tooltip>
      ) : null}
      <Button variant="text" size="inline" className={cn("h-full gap-xxs pr-xs text-caption text-foreground", lines.length > 0 ? "pl-xxs" : "pl-xs")} data-desk-thread-workspace-open="true" onClick={onOpen}>
        {t("desk.panel.workspace")}
        <ArrowUpRightIcon aria-hidden="true" className="size-(--size-icon-sm)" />
      </Button>
    </span>
  );
}
