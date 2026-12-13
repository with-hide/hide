// The list column of a Hide Bot thread's left (operator decision 2026-12-09, thread #66; Doop IU3tK-WzHi page
// rDxwRPDU0I, frames 1, 4, 5; mission-141 decisions D-A, D-B, D-C; operator, thread #94, 2026-12-11): 볼 것, 미션, 작업,
// PR, 브라우저, 파일 as `threadList` placed them, each line opening what it names in the left's content, and the line
// the content shows drawn picked. A Workspace's desk draws the same list for the session in use (`DeskPaneList`,
// operator decision 2026-12-11, mockup ②-b), handing in its own Views as lines and leaving out what only a thread has.
// It decides nothing about a session's state: a row draws the mark and the words its line carries.

import { ChevronRightIcon, EllipsisIcon, GlobeIcon, XIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import type { DeskOutput } from "../../desk";
import { fileIcon } from "../../fileIcons";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { missionCounts, missionNumber } from "../../missions";
import { pullLabel } from "../../codeHost";
import type { RowMark, SessionPull, ViewDisplaySnapshot } from "../../snapshot";
import { FIRST_LINES, listPullRepo, pickKey, type ListMission, type ListSession, type ThreadListModel } from "../../threadList";
import { displayName } from "../../viewLayout";
import { ViewKindMark } from "../../viewMark";
import { FileMark } from "../file-mark";
import { PrMark } from "../pr-mark";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "../ui/dropdown-menu";
import { RowButton, RowOverlayButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { AgentMark } from "../../AgentMark";
import { KindIcon } from "../kind-mark";
import { outputLines, type ViewLine as ViewLineValue } from "./output-shelf";

/** What a line of the list does when pressed. A Workspace's desk has no `×` and no `⋯` on a session's row. */
export type ListActions = {
  /** A mission's line: its map in the content. */
  onMission: (mission: string) => void;
  /** A session's row: it in the content, its record when its pane is gone. */
  onSession: (pane: string) => void;
  /** `×` on an ended session's row (decision D-C). */
  onClear?: (pane: string) => void;
  /** `⋯ › 작업공간에서 크게 보기`. */
  onWorkspace?: (pane: string) => void;
  /** `⋯ › 세션 끝내기…`, the row menus' close with its confirmation. */
  onEnd?: (pane: string) => void;
  onPull: (pull: SessionPull) => void;
  /** A browser or file tab of the desk: that tab in front. */
  onTab: (display: ViewDisplaySnapshot) => void;
};

/** A thread's list's presses, its 볼 것 lines' among them (`threadViews`). */
export type ThreadListActions = ListActions & {
  /** A 볼 것 line: that View in the content (`openOutput`), which the core then counts as looked at. */
  onView: (output: DeskOutput) => void;
  /** `×` on a 볼 것 line: its View closes, which takes it off every list; the file stays (decision D-C). */
  onViewClose: (output: DeskOutput) => void;
  /** `볼 것 N` or `이전 N개 ›`: 볼 것 all in the content. */
  onViewsAll: () => void;
};

/**
 * 볼 것 as the list draws it, in the line every list of Views shares (`ViewLine`), so a thread's Views and a pane's,
 * which the core sends in two shapes, stand in one group: its first lines, how many it holds, whether any is not looked
 * at, and `more` when the core's record left older ones out.
 */
export type ListViews = {
  lines: ViewLineValue[];
  total: number;
  older: number;
  more: boolean;
  unseen: boolean;
  /** `볼 것 N` and `이전 N개 ›`: every View in the content; absent where there is no such page, `이전 N개` then showing `rest` in place. */
  onAll?: () => void;
  /** The lines past the first, drawn in place where there is no `onAll`. */
  rest?: ViewLineValue[];
  /** `×` on a line: it leaves this list alone (decision D-C); absent where the tab's `✕` closes a View. */
  onClose?: (id: string) => void;
  /** The key a line is picked by (`pickKey.view`), where the list knows the tab in front. */
  pick?: (id: string) => string;
};

/** A thread's 볼 것 from its list: each line opens its View, its `×` clears it, and `볼 것 N` shows them all. */
export function threadViews(model: ThreadListModel, actions: Pick<ThreadListActions, "onView" | "onViewClose" | "onViewsAll">): ListViews | null {
  const views = model.views;
  if (!views) return null;
  const output = (id: string) => views.lines.find((one) => one.id === id);
  return {
    lines: outputLines(views.lines, actions.onView),
    total: views.total,
    older: views.older,
    more: views.more,
    unseen: views.all.some((one) => !one.seen),
    onAll: actions.onViewsAll,
    onClose: (id) => {
      const one = output(id);
      if (one) actions.onViewClose(one);
    },
    pick: (id) => {
      const one = output(id);
      return one ? pickKey.view(one) : "";
    },
  };
}

/**
 * What the content shows, so its line reads as picked: a session, 볼 것 all, or the line of the desk's tab in front
 * (`shownLine`, keyed as `pickKey` keys a line).
 */
export type ListPicked = { session: string | null; views: boolean; line: string | null };

const GROUP_HEAD = "flex h-(--size-sidebar-line) min-w-0 items-center gap-xs px-xs text-caption text-muted-foreground";
const LINE = "h-(--size-sidebar-line) rounded-sm text-caption";
const TAB_MARK = "size-(--size-icon-sm) shrink-0 text-muted-foreground";
/** A line the content shows, as a sidebar row the Workspace shows is drawn: the selection's fill, which a hover does not change. */
export const PICKED = "bg-selected hover:bg-selected";

/**
 * The list's left column, the same on every line (operator 2026-12-10): the mark of what waits on the operator there, a
 * session's state, a View's 볼 것 dot (`look`) until it is looked at, or nothing, in the one size and colours every
 * status mark has; the line's own mark and words stand after it, so the dots and the marks each make one column.
 */
export function LineMark({ mark = null, read = false }: { mark?: RowMark | null; read?: boolean }) {
  return <span className="pointer-events-none relative flex w-(--size-icon) shrink-0 justify-center" data-thread-list-mark={mark ?? "none"}><StatusMark mark={mark} read={read} /></span>;
}

export function ThreadList({ model, views, picked, actions, label }: { model: ThreadListModel; views: ListViews | null; picked: ListPicked; actions: ListActions; /** Its name for a reader, a thread's by default. */ label?: string }) {
  const { t } = useInterfaceTranslation();
  const [allViews, setAllViews] = useState(false);
  return (
    // The sidebar's list padding and its selected row (`bg-selected`, rounded), as every sidebar list draws a pick.
    <nav aria-label={label ?? t("desk.opened.label")} className="flex min-h-0 min-w-0 flex-1 flex-col gap-sm overflow-y-auto px-sm py-sm" data-thread-list={model.count}>
      {views ? (
        <section className="flex flex-col" data-thread-list-group="views">
          {views.onAll ? (
            <RowButton className={cn(GROUP_HEAD, "rounded-sm", picked.views && PICKED)} aria-pressed={picked.views} onClick={views.onAll} data-thread-list-views-all={views.total}>
              <span className="min-w-0 flex-1 truncate">{t("desk.opened.views")}</span>
              <span className="shrink-0 font-mono tabular-nums">{views.more ? `${views.total}+` : views.total}</span>
            </RowButton>
          ) : (
            <p className={GROUP_HEAD} data-thread-list-views-all={views.total}>
              <span className="min-w-0 flex-1 truncate">{t("desk.opened.views")}</span>
              <span className="shrink-0 font-mono tabular-nums">{views.total}</span>
            </p>
          )}
          {/* Each line is the one every list of Views draws (`ViewLine`); the list adds its place and, in a thread, its ×. */}
          {(allViews ? [...views.lines, ...(views.rest ?? [])] : views.lines).map((line) => <ViewLine key={line.id} line={line} picked={picked.line !== null && views.pick?.(line.id) === picked.line} onClose={views.onClose ? () => views.onClose!(line.id) : undefined} />)}
          {!allViews && (views.older > 0 || views.more) ? (
            <RowButton className={cn(LINE, "pl-xs text-muted-foreground")} onClick={views.onAll ?? (() => setAllViews(true))} data-thread-list-older={views.older}>
              <LineMark />
              {views.more ? `${t("desk.opened.older", { count: views.older })}+` : t("desk.opened.older", { count: views.older })}
              <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" />
            </RowButton>
          ) : null}
        </section>
      ) : null}
      {model.missions.length > 0 ? (
        <section className="flex flex-col" data-thread-list-group="missions">
          <p className={GROUP_HEAD}>{t("desk.opened.missions")}</p>
          {model.missions.map((one) => <MissionLines key={one.mission.id} entry={one} picked={picked} actions={actions} />)}
        </section>
      ) : null}
      {model.work.length > 0 ? (
        // Its first lines like PR's, standing open while the session the content shows is past them (operator, 2026-12-11).
        <Group group="work" label={t("desk.opened.work")} items={model.work} open={model.work.findIndex((session) => session.pane === picked.session) >= FIRST_LINES}>
          {(session) => <SessionLine key={session.pane} session={session} picked={picked.session === session.pane} actions={actions} />}
        </Group>
      ) : null}
      {model.pulls.length > 0 ? (
        // A pull request never carries a dot, so its line starts at the column's edge (operator, 2026-12-11, mockup B).
        <Group group="pulls" label={t("desk.opened.pulls")} items={model.pulls} flush>
          {(pull) => {
            const repo = listPullRepo(model.missions, pull);
            return (
              <RowButton key={pull.url} className={cn(LINE, "pl-xs", picked.line === pickKey.pull(pull) && PICKED)} aria-current={picked.line === pickKey.pull(pull) ? "true" : undefined} onClick={() => actions.onPull(pull)} data-thread-list-pull={pull.number}>
                {repo && <span className="min-w-0 truncate text-muted-foreground" title={repo}>{repo}</span>}
                <PrMark state={pull.state} label={pullLabel(pull)} stale={pull.stale} />
                <span className="min-w-0 flex-1 truncate text-foreground">{pull.title}</span>
              </RowButton>
            );
          }}
        </Group>
      ) : null}
      {model.browser.length > 0 ? (
        <Group group="browser" label={t("desk.opened.browser")} items={model.browser}>
          {(display) => (
            <TabLine key={display.id} label={display.title || display.label} title={display.url ?? display.label} picked={picked.line === pickKey.tab(display)} onOpen={() => actions.onTab(display)} data-thread-list-browser={display.id}>
              <GlobeIcon aria-hidden="true" className={TAB_MARK} />
            </TabLine>
          )}
        </Group>
      ) : null}
      {model.files.length > 0 ? (
        <Group group="files" label={t("desk.opened.files")} items={model.files}>
          {(display) => (
            <TabLine key={display.id} label={displayName(display, t)} title={display.path || display.label} picked={picked.line === pickKey.tab(display)} onOpen={() => actions.onTab(display)} data-thread-list-file={display.id} data-thread-list-file-kind={display.kind}>
              {/* A file's type, or the mark its tab wears on the strip for its changes (`±`) or an outside file. */}
              {display.kind === "file" ? <FileMark icon={fileIcon(display.label)} className={TAB_MARK} /> : <ViewKindMark kind={display.kind} label={display.label} />}
            </TabLine>
          )}
        </Group>
      ) : null}
    </nav>
  );
}

/**
 * A group that grows long, 작업, PR, 브라우저 or 파일, drawn open (operator, thread #94, 2026-12-11, which took back
 * thread #66's one folded line; 작업 joined them the same day): its name and count, its first `FIRST_LINES` lines, then
 * `모두 보기` for the rest. `open` shows every line, for a line the content shows that would be past the first.
 */
function Group<T>({ group, label, items, open = false, flush = false, children }: { group: string; label: string; items: readonly T[]; open?: boolean; /** Its lines have no dot column, so `모두 보기` lines up with their marks. */ flush?: boolean; children: (item: T) => ReactNode }) {
  const { t } = useInterfaceTranslation();
  const [pressed, setAll] = useState(false);
  const all = pressed || open;
  return (
    <section className="flex flex-col" data-thread-list-group={group}>
      <p className={GROUP_HEAD}>
        <span className="min-w-0 flex-1 truncate">{label}</span>
        <span className="shrink-0 font-mono tabular-nums">{items.length}</span>
      </p>
      {(all ? items : items.slice(0, FIRST_LINES)).map(children)}
      {!all && items.length > FIRST_LINES ? (
        <Button variant="text" size="inline" className={cn("self-start py-xxs text-caption", flush ? "pl-xs" : "pl-lg")} onClick={() => setAll(true)} data-thread-list-more={group}>{t("desk.opened.more")}</Button>
      ) : null}
    </section>
  );
}

/** A tab of the thread's desk, a browser's or a file's: its kind's mark and its name, pressed bringing that tab to the front. */
function TabLine({ label, title, picked, onOpen, children, ...data }: { label: string; title: string; picked: boolean; onOpen: () => void; children: ReactNode } & Record<`data-${string}`, string>) {
  return (
    <RowButton className={cn(LINE, "pl-xs", picked && PICKED)} aria-current={picked ? "true" : undefined} onClick={onOpen} {...data}>
      <LineMark />
      {children}
      <span className="min-w-0 flex-1 truncate text-foreground" title={title}>{label}</span>
    </RowButton>
  );
}

/**
 * A 볼 것 line as `outputLines` makes it: the 볼 것 dot in the list's left column while not looked at (`LineMark`,
 * operator 2026-12-10), its kind's mark, its name dimmed once looked at, and `×`, which takes it off the list (decision D-C).
 */
function ViewLine({ line, picked, onClose }: { line: ViewLineValue; picked: boolean; /** Absent where the tab's `✕` closes the View. */ onClose?: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className={cn("group relative flex min-w-0 items-center gap-xs pr-xxs pl-xs", LINE, picked && PICKED)} data-thread-list-view={line.id} data-thread-list-view-unseen={line.unseen ? "true" : undefined}>
      <RowOverlayButton className="rounded-sm" hover={!picked} aria-label={line.unseen ? `${line.label} · ${t("desk.outputs.unseen")}` : line.label} aria-current={picked ? "true" : undefined} onClick={line.open} />
      <LineMark mark={line.unseen ? "look" : null} />
      <span className="pointer-events-none relative flex shrink-0 items-center">{line.mark}</span>
      <span className={cn("pointer-events-none relative min-w-0 flex-1 truncate", line.unseen ? "text-foreground" : "text-muted-foreground")}>{line.label}</span>
      {onClose ? (
        <Hint label={t("desk.opened.close")}>
          <Button variant="row-action" size="icon-xs" className="relative opacity-0 group-hover:opacity-100 focus-visible:opacity-100" aria-label={`${t("desk.opened.close")}: ${line.label}`} onClick={onClose} data-thread-list-view-close={line.id}><XIcon /></Button>
        </Hint>
      ) : null}
    </div>
  );
}

/**
 * A mission's line (the mission's mark and `M141 · 1/3`, its map in the content, picked while the map stands in front),
 * its left column empty, and under it its Conductor and the workers opened here, their dots in the same column and the
 * rest indented (D-A, D-B).
 */
function MissionLines({ entry, picked, actions }: { entry: ListMission; picked: ListPicked; actions: ListActions }) {
  const { mission, sessions } = entry;
  const { done, total } = missionCounts(mission);
  const number = missionNumber(mission.id);
  const shown = picked.line === pickKey.mission(mission.id);
  return (
    <>
      <RowButton className={cn(LINE, "pl-xs", shown && PICKED)} title={mission.title} aria-current={shown ? "true" : undefined} onClick={() => actions.onMission(mission.id)} data-thread-list-mission={mission.id}>
        <LineMark />
        <KindIcon kind="mission" className="size-(--size-icon)" />
        <span className="shrink-0 font-mono text-foreground">{number ?? mission.title}</span>
        <span aria-hidden="true" className="text-muted-foreground">·</span>
        <span className="shrink-0 font-mono tabular-nums text-subtle-foreground">{done}/{total}</span>
        {number ? <span className="min-w-0 flex-1 truncate text-muted-foreground">{mission.title}</span> : null}
      </RowButton>
      {sessions.map((session) => <SessionLine key={session.pane} session={session} picked={picked.session === session.pane} indent conductor={session.pane === mission.conductor.pane_id} actions={actions} />)}
    </>
  );
}

/**
 * A session's row (frame 5): its mark, its agent's logo (operator, mission-141 gate d1) and its name, and its state in the task list's words at the right. A session that
 * runs has no close; `⋯` holds `작업공간에서 크게 보기` and `세션 끝내기…`. An ended one is dimmed, its press opening
 * its record, and `×` clears it from this list. A mission's Conductor keeps its name, `Conductor` after it one grey step
 * under it, as the session's head beside the thread says it, so the Conductors of two missions still read apart.
 */
function SessionLine({ session, picked, indent = false, conductor = false, actions }: { session: ListSession; picked: boolean; indent?: boolean; conductor?: boolean; actions: ListActions }) {
  const { t } = useInterfaceTranslation();
  const name = session.name;
  const { onClear, onWorkspace, onEnd } = actions;
  return (
    <div className={cn("group relative flex min-w-0 items-center gap-xs pr-xxs pl-xs", LINE, picked && PICKED, session.ended && "opacity-(--opacity-dimmed)")} data-thread-list-session={session.pane} data-thread-list-session-ended={session.ended ? "true" : undefined} data-thread-list-session-mark={session.mark ?? "none"} data-thread-list-conductor={conductor ? "true" : undefined}>
      <RowOverlayButton className="rounded-sm" hover={!picked} aria-label={[name, conductor ? t("mission.conductor") : null, session.words].filter(Boolean).join(" · ")} aria-current={picked ? "true" : undefined} onClick={() => actions.onSession(session.pane)} />
      <LineMark mark={session.mark} read={session.read} />
      {/* After the state's dot, the agent's mark, as a session reads everywhere in Desk (DESIGN_GUIDE, Desk; operator, mission-141 gate d1);
          under a mission the session steps in after the dot, the dots keeping one column. */}
      {indent ? <span aria-hidden="true" className="w-(--size-icon) shrink-0" /> : null}
      {session.agent ? <span className="pointer-events-none relative flex shrink-0" data-thread-list-session-agent={session.agent}><AgentMark kind={session.agent} /></span> : null}
      <span className="pointer-events-none relative flex min-w-0 flex-1 items-baseline gap-xs">
        <span className="min-w-0 truncate text-foreground">{name}</span>
        {conductor ? <span className="shrink-0 text-subtle-foreground" data-thread-list-conductor-word="true">{t("mission.conductor")}</span> : null}
      </span>
      {/* The dot says a standing session's state, so its words stay in its name for a reader alone; an ended row has no
          dot and keeps them (operator, 2026-12-11). */}
      {session.ended && session.words ? <span className="pointer-events-none relative shrink-0 truncate text-micro text-muted-foreground" data-thread-list-session-words="true">{session.words}</span> : null}
      {session.ended && onClear ? (
        <Hint label={t("desk.opened.clear")}>
          <Button variant="row-action" size="icon-xs" className="relative" aria-label={`${t("desk.opened.clear")}: ${name}`} onClick={() => onClear(session.pane)} data-thread-list-clear={session.pane}><XIcon /></Button>
        </Hint>
      ) : onWorkspace && onEnd ? (
        <DropdownMenu>
          <Hint label={t("desk.opened.menu")}>
            <DropdownMenuTrigger asChild>
              <Button variant="row-action" size="icon-xs" className="relative opacity-0 group-hover:opacity-100 focus-visible:opacity-100 data-[state=open]:opacity-100" aria-label={`${t("desk.opened.menu")}: ${name}`} data-thread-list-menu={session.pane}><EllipsisIcon /></Button>
            </DropdownMenuTrigger>
          </Hint>
          <DropdownMenuContent align="end">
            <DropdownMenuItem onSelect={() => onWorkspace(session.pane)} data-thread-list-workspace={session.pane}>{t("desk.opened.big")}</DropdownMenuItem>
            <DropdownMenuItem onSelect={() => onEnd(session.pane)} data-thread-list-end={session.pane}>{t("desk.opened.end")}</DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      ) : null}
    </div>
  );
}
