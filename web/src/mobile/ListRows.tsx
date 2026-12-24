// The phone list's rows (PRD mobile-companion-ui B1-B7): a group's top rows,
// each a two-line row (Doop 01), a parent's children under it with a rail,
// opened by the children chip, and the folds. hided decides the
// tree and the order (`hide-core` `phone/tree.rs`); this draws it and
// keeps only which parents and folds this phone opened, 쉬는 중 among them.

import { pullLabel } from "../codeHost";
import { useContext, useMemo, useState, type ReactNode } from "react";
import { ChevronDownIcon } from "lucide-react";
import { CLOSED_DIM, PR_LOOK, prCountsSummary, prMarkParts } from "../prMark";
import { cn } from "../lib/utils";
import { agentLinks, type AgentLinks } from "./missionModel";
import { OtherComputers } from "./rowMissions";
import type { PhoneMission } from "./protocol";
import { useElapsed } from "../components/elapsed";
import { StatusMark } from "../components/status-mark";
import { SubagentLine, SubagentMoreLine, subagentsOf } from "../components/subagent-row";
import { Button } from "../components/ui/button";
import { RowButton, RowOverlayButton } from "../components/ui/row-button";
import { agentProductName } from "../agentAdapters";
import { TOLD_LINE_TONE, detailLine, lineText, markWords, rowDimmed } from "../agentRow";
import { AgentMark } from "../AgentMark";
import { motionKey } from "../components/list-motion";
import { SessionRowBody } from "../components/session-row";
import type { SessionFace } from "../components/desk/thread-asks";
import { useInterfaceTranslation } from "../i18n/translator";
import { sleepingCaption } from "../sleeping-session";
import { actOnSleepingSession, openAddress, openDetail } from "./connection";
import { groupLines, ownRunKey, rowsShown, type GatheredRow, type KindRows } from "./gather";
import { toggleRestFold, useRestFold } from "./keptFold";
import { SectionHead } from "./layout";
import { OwnRows } from "./OwnRows";
import { hostLink } from "./hosts";
import { AgentLead, AgentTitle, DeviceTag, MissionRowChip, PhoneChip, PhoneHumanTurn, PlaceParts, useOpensBot } from "./parts";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "../components/ui/sheet";
import { TreeChipFace } from "../components/tree-chip";
import { agentSince, agentWorking, GROUP_TITLE, keyTag, rowOpens, type AgentGroup, type AgentKey, type GroupId, type GroupRow, type PhoneAgent, type PhoneSleepingSession } from "./protocol";
import { foldKey, openFold, openThread, outOfReach, setChildrenOpen, usePhone } from "./store";

/** The name a row slides under (`ListMotion`), the same in every group and on 모든 기기; `room` is another computer's, whose rows may have the open one's ids. */
export function rowMotion(row: ({ kind: "agent" } & AgentKey) | Extract<GroupRow, { kind: "sleeping" }>, room = ""): string {
  return motionKey("row", room, row.kind === "agent" ? keyTag(row) : row.sleep_id);
}

/**
 * A group's title and count, on one computer's list and 모든 기기 alike; 쉬는 중's folds and unfolds the group (`useRestFold`), and folded
 * it stands for the rows it `holds`, so one that starts working slides out from it.
 */
export function GroupHead({ group, count, holds }: { group: GroupId; count: number; holds: readonly string[] }) {
  const { t } = useInterfaceTranslation();
  const open = useRestFold((s) => s.open);
  return (
    <div data-motion-key={motionKey("head", group)} data-motion-holds={group === "seen" && !open ? holds.join(" ") : undefined}>
      <SectionHead title={t(GROUP_TITLE[group])} count={count} warning={group === "needs_you"} fold={group === "seen" ? { open, onToggle: toggleRestFold, tag: "resting" } : undefined} />
    </div>
  );
}

/**
 * A group's rows, with this computer's own lines (`own`) stood among them as the desktop's 태스크 list stands them, an own line among
 * folded rows folded with them (`groupLines`); which rows stand open is `rowsShown`'s.
 */
export function GroupRows({ group, own = [] }: { group: AgentGroup; own?: readonly KindRows[] }) {
  const { t } = useInterfaceTranslation();
  const key = foldKey.group(group.group);
  const opened = usePhone((s) => s.foldsOpen[key] === true);
  const rest = useRestFold((s) => s.open);
  const { runs, folded } = groupLines(group.group, [...group.rows, ...(group.more ?? [])], own.map((rows) => ({ own: rows })), (row) => row, rowsShown(group, rest, opened));
  return (
    <>
      {runs.map((run) => ("rows" in run ? (
        <ul key={rowKey(run.rows[0]!)}>{run.rows.map((row) => <TopRow key={rowKey(row)} row={row} />)}</ul>
      ) : <OwnRows key={ownRunKey(run.own.own)} own={run.own.own} />))}
      {folded > 0 && group.group !== "seen" ? (
        <FoldButton
          label={t("mobile.more", { count: folded })}
          note={group.more_asleep ? t("mobile.moreAsleep", { count: group.more_asleep }) : null}
          data-phone-fold={key}
          onOpen={() => openFold(key)}
        />
      ) : null}
    </>
  );
}

function rowKey(row: GroupRow): string {
  return row.kind === "agent" ? keyTag(row) : row.sleep_id;
}

function TopRow({ row }: { row: GroupRow }) {
  return row.kind === "agent" ? <AgentItem agent={row} /> : <SleepingRow session={row} />;
}

/** "더 보기 N", opened in place; the note says how many of the folded rows sleep. */
export function FoldButton({ label, note, onOpen, ...rest }: { label: string; note: string | null; onOpen: () => void } & Record<`data-${string}`, string>) {
  return (
    <Button variant="text" size="inline" className="min-h-(--size-touch-target) w-full justify-start gap-sm text-body" onClick={onOpen} {...rest}>
      <ChevronDownIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-muted-foreground" />
      <span>{label}</span>
      {note ? <span className="text-muted-foreground">· {note}</span> : null}
    </Button>
  );
}

/**
 * An agent's row with its children under it, opened as the core chose until
 * this phone chose otherwise (B2, B3), and after them the subagents its agent
 * runs inside its own session, as the desktop's opened row lists them: the
 * first five, dimmed and with nothing to press, and the rest as one line
 * (docs/UI_BEHAVIOR.md, Subagents). `nested` is a child's row, whose project
 * is its parent's.
 */
function AgentItem({ agent, nested = false }: { agent: PhoneAgent; nested?: boolean }) {
  const tag = keyTag(agent);
  const opens = opensChildren(agent);
  const open = usePhone((s) => s.childrenOpen[tag]) ?? agent.children_open === true;
  return (
    <li data-phone-item={tag}>
      {/* Only the row itself dims: its children keep their own state. */}
      <div className={rowDimmed(agent) ? "opacity-(--opacity-dimmed)" : undefined} data-phone-row={tag} data-motion-key={rowMotion({ kind: "agent", ...agent })}>
        <AgentRow agent={agent} nested={nested} chip={<TreeChip agent={agent} open={open} onPress={opens ? () => setChildrenOpen(agent, !open) : null} />} />
      </div>
      {opens && open ? <ChildrenList agent={agent} rail /> : null}
    </li>
  );
}

/**
 * What works under an agent: its children as rows (the first five, the rest behind `더 보기 N`), then its subagents as dimmed
 * lines. The list hangs it under the parent's row on a rail; the detail's children chip opens it in a sheet.
 */
function ChildrenList({ agent, rail }: { agent: PhoneAgent; rail: boolean }) {
  const { t } = useInterfaceTranslation();
  const tag = keyTag(agent);
  const kids = agent.children ?? [];
  const more = agent.more_children ?? [];
  const subagents = subagentsOf(agent);
  const foldKeyOf = foldKey.children(tag);
  const moreOpened = usePhone((s) => s.foldsOpen[foldKeyOf] === true);
  return (
    <ul className={rail ? "ml-[calc(var(--size-agent-mark)/2)] border-l border-border pl-md" : undefined} data-phone-children={tag}>
      {[...kids, ...(moreOpened ? more : [])].map((child) => <AgentItem key={keyTag(child)} agent={child} nested />)}
      {more.length > 0 && !moreOpened ? (
        <li><FoldButton label={t("mobile.more", { count: more.length })} note={null} data-phone-fold={foldKeyOf} onOpen={() => openFold(foldKeyOf)} /></li>
      ) : null}
      {subagents.rows.map((row) => <li key={row.id} data-phone-subagent={row.id} data-motion-key={motionKey("subagent", tag, row.id)}><SubagentLine row={row} size="body" /></li>)}
      {subagents.more > 0 ? <li data-phone-subagent-more="" data-motion-key={motionKey("subagent-more", tag)}><SubagentMoreLine count={subagents.more} listed={subagents.rows.length} size="body" /></li> : null}
    </ul>
  );
}

/** Whether an agent has anything the children chip can open: children listed under it, or subagents. */
function opensChildren(agent: PhoneAgent): boolean {
  return (agent.children?.length ?? 0) + (agent.more_children?.length ?? 0) + (agent.subagents ?? 0) > 0;
}

/**
 * The children chip at the head of the detail's state strip, where the desktop pane header's turn row draws it: pressed, it
 * opens the agent's children and subagents in a sheet from the bottom, as the desktop chip opens its tree, and a child's row
 * there opens that child's detail. A detail opened on another agent draws a new chip, so the sheet never outlives its agent.
 */
export function DetailChildrenChip({ agent }: { agent: PhoneAgent }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const listed = (agent.children?.length ?? 0) + (agent.more_children?.length ?? 0);
  const title = listed > 0 ? t("agentSessions.tree.children", { count: listed }) : t("agents.subagents.working", { count: agent.subagents ?? 0 });
  return (
    <>
      <TreeChip agent={agent} open={open} onPress={opensChildren(agent) ? () => setOpen(true) : null} />
      <Sheet open={open} onOpenChange={setOpen}>
        <SheetContent side="bottom" data-phone-children-sheet={keyTag(agent)}>
          <SheetHeader><SheetTitle>{title}</SheetTitle></SheetHeader>
          <SheetDescription className="sr-only">{agent.title}</SheetDescription>
          <ChildrenList agent={agent} rail={false} />
        </SheetContent>
      </Sheet>
    </>
  );
}

/**
 * The desktop pane header's children chip at the head of a parent's second line (`≡ ● 2 · • 3 ⌄`, operator decision 2026-11-22,
 * D), on the list's row and the detail's state strip alike: the first child's mark, how many children, the subagents after a dot.
 * It opens the children and the subagents (B2), under the row or in the detail's sheet, and its name spells out every count; a
 * parent whose children the phone cannot open shows the chip with nothing to press.
 */
function TreeChip({ agent, open, onPress }: { agent: PhoneAgent; open: boolean; onPress: (() => void) | null }) {
  const { t } = useInterfaceTranslation();
  const kids = agent.children ?? [];
  const listed = kids.length + (agent.more_children?.length ?? 0);
  const subagents = agent.subagents ?? 0;
  const counts = agent.descendants;
  // A row whose children the list does not hang under it (a second level folded flat, `tree.rs`) still counts its descendants.
  const count = listed > 0 ? listed : counts ? counts.asking + counts.working + counts.done : 0;
  if (count === 0 && subagents === 0) return null;
  const first = kids.find((child) => child.mark !== "unknown") ?? null;
  const label = [
    listed > 0 ? t("agentSessions.tree.children", { count: listed }) : null,
    counts?.asking ? t("mobile.descendants.asking", { count: counts.asking }) : null,
    counts?.working ? t("mobile.descendants.working", { count: counts.working }) : null,
    counts?.done ? t("mobile.descendants.done", { count: counts.done }) : null,
    subagents > 0 ? t("agents.subagents.working", { count: subagents }) : null,
  ].filter(Boolean).join(" · ");
  const face = (
    <PhoneChip raised={!!counts?.asking} className="text-subtle-foreground">
      <TreeChipFace mark={first ? <StatusMark mark={first.mark} human={first.human_turn != null} data-phone-tree-mark={first.mark} /> : null} count={count} subagents={subagents} icon="size-(--size-icon-sm)" chevron={onPress !== null} />
    </PhoneChip>
  );
  if (!onPress) return <span role="img" aria-label={label} className="flex shrink-0" data-phone-tree-chip={keyTag(agent)}>{face}</span>;
  return (
    <Button
      variant="ghost"
      aria-label={label}
      aria-expanded={open}
      className="pointer-events-auto -my-sm h-auto min-h-(--size-touch-target) shrink-0 px-none py-none text-body hover:bg-transparent"
      data-phone-children-toggle={keyTag(agent)}
      onClick={onPress}
    >
      {face}
    </Button>
  );
}

/** The open missions this agent conducts (a step's worker gets none, as on the desktop) and the pull requests that name it. */
function conductorLinks(agent: PhoneAgent, missions: readonly PhoneMission[] | null, prs: Parameters<typeof agentLinks>[2], notices: Parameters<typeof agentLinks>[3]): AgentLinks {
  const links = agentLinks({ device_id: agent.device_id, pane_id: agent.pane_id }, missions, prs, notices);
  return { ...links, missions: links.missions.filter((link) => link.node === null) };
}

/** What the row's marks show, from the open computer's missions and pull requests. */
function useRowLinks(agent: PhoneAgent): AgentLinks {
  const missions = usePhone((s) => s.missions);
  const prs = usePhone((s) => s.prs?.items ?? null);
  const notices = usePhone((s) => s.notices);
  return useMemo(() => conductorLinks(agent, missions, prs, notices), [agent, missions, prs, notices]);
}


/**
 * The desktop row's marks after the title (`sidebar-agent-row.tsx`): the pull requests, one as its state's mark and `#number`,
 * several as one mark and how many are still open. They never shrink, so a narrow phone cuts the title first; the row opens the
 * detail, whose chips open the pages.
 */
function RowMarks({ links }: { links: AgentLinks }) {
  const parts = prMarkParts(links.prs);
  if (!parts) return null;
  return (
    <span aria-hidden="true" className="flex shrink-0 items-center gap-sm font-mono text-body" data-phone-row-marks="true">
      {parts && "counts" in parts ? (() => {
        const { state, left } = prCountsSummary(parts.counts);
        const { icon: Icon, tone } = PR_LOOK[state];
        return <span className={cn("inline-flex items-center gap-xxs", tone, state === "closed" && CLOSED_DIM)} data-phone-row-pr={state}><Icon className="size-(--size-pr-icon) shrink-0" />{left > 0 ? left : null}</span>;
      })() : parts ? (() => {
        const { icon: Icon, tone } = PR_LOOK[parts.state];
        return <span className={cn("inline-flex items-center gap-xxs text-subtle-foreground", parts.state === "closed" && CLOSED_DIM)} data-phone-row-pr={parts.state}><Icon className={cn("size-(--size-pr-icon) shrink-0", tone)} />{parts.label}</span>;
      })() : null}
    </span>
  );
}

/** The mission chips of the missions the row's agent conducts, with `!` for the operator's turn and `k/n`, on line one before the time as on the desktop. */
function RowMissions({ links }: { links: AgentLinks }) {
  return links.missions.map(({ mission, turn }) => <MissionRowChip key={mission.id} mission={mission} turn={turn} />);
}

/**
 * An agent's row on the desktop's row part (`SessionRowBody`, mission-131), so it reads as the sidebar's row: the status mark and
 * the agent's logo, then the title, the desktop row's marks (its pull requests and the mission chip) and the time on line one; the
 * question or the result on line two, by the desktop's rule (`detailLine`), so a working row has none; and on line three the
 * computer's letters in a list that mixes computers, the children chip, the project and the SSH device. A person's turn says itself under the lines,
 * with Done (PRD ask-human B19), in place of line two. The row's press opens the agent; the chip, in front of it, only opens its
 * children (B2).
 */
function AgentRow({ agent, nested, chip }: { agent: PhoneAgent; nested: boolean; chip: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const elapsed = useElapsed(agentSince(agent));
  // Opening a row on the phone does not wake it, so the desktop's "wakes when opened" is not said here.
  const words = agent.status_code === "sleeping" && agent.mark === "asleep" ? t("panes.sleep.sleeping") : markWords(t, agent);
  const links = useRowLinks(agent);
  const marks = [
    agent.starred ? t("taskLens.revisit.starred") : null,
    ...links.prs.map((pr) => pullLabel(pr)),
    ...links.missions.map(({ mission }) => `${t("mobile.tab.missions")} ${mission.title}`),
  ];
  const label = [words, agent.title, ...marks, agentProductName(agent.agent_kind), agent.tool, agent.place, agent.device_label, elapsed].filter(Boolean).join(", ");
  const conductor = useOpensBot(agent);
  const opens = rowOpens(agent);
  return (
    <div className="relative">
      <RowOverlayButton
        aria-label={label}
        hover={false}
        data-phone-agent={`${agent.device_id}|${agent.pane_id}`}
        // A `look` row opens on 볼 것; a question, an approval or any other row on the conversation as before (B11); a row the
        // computer laid a thread for (`rowOpens`, a Conductor a bot's thread handed off), that thread (operator 2026-12-10).
        onClick={() => (conductor && opens ? openThread(conductor.id, opens.thread) : openDetail({ device_id: agent.device_id, pane_id: agent.pane_id }, agent.mark === "look" ? "looks" : "conversation"))}
      />
      <div className="pointer-events-none relative flex">
        <AgentRowBody
          agent={agent}
          links={links}
          elapsed={elapsed}
          // A person's turn says itself under the lines, with Done (PRD ask-human B19).
          detail={agent.human_turn ? null : agentDetail(t, agent)}
          foot={
            <>
              {chip}
              <PlaceParts agent={nested ? { ...agent, place: null, project: undefined } : agent} project />
            </>
          }
        >
          <PhoneHumanTurn agent={agent} row />
        </AgentRowBody>
      </div>
    </div>
  );
}

/** The phone's agent row on `SessionRowBody`: the marks and the first line, which the list's and the gathered view's rows share. */
function AgentRowBody({ agent, here = true, links, elapsed, detail, foot, children }: { agent: PhoneAgent; here?: boolean; links: AgentLinks; elapsed: string | null; detail: ReactNode; foot: ReactNode; children?: ReactNode }) {
  return (
    <SessionRowBody
      size="phone"
      mark={<AgentLead agent={agent} here={here} />}
      head={<>
        <span className="flex min-w-0 flex-1 items-center gap-xs"><AgentTitle agent={agent} /></span>
        <RowMarks links={links} />
        <RowMissions links={links} />
        {elapsed ? <span className="shrink-0 font-mono text-body text-muted-foreground" data-phone-row-time="">{elapsed}</span> : null}
      </>}
      detail={detail}
      foot={foot}
    >
      {children}
    </SessionRowBody>
  );
}

/**
 * How the tray over a conversation's box draws a running child on the phone (mission-135 tray-phone): the phone's own agent row
 * (`AgentRowBody`), its name, logo and line two, a press opening that agent's detail.
 */
export const PHONE_FACE: SessionFace<PhoneAgent> = {
  name: (agent) => agent.title,
  logo: (agent) => <AgentMark kind={agent.agent_kind} />,
  detail: agentDetail,
  row: (agent) => <RunningAgentRow agent={agent} />,
  ref: (agent) => ({ name: agent.title, mark: agent.mark, agent_kind: agent.agent_kind, pane_id: agent.pane_id }),
};

/** A running child as the tray's unfolded list draws it: the phone's agent row, with its marks, title, time and line two. */
function RunningAgentRow({ agent }: { agent: PhoneAgent }) {
  const { t } = useInterfaceTranslation();
  const elapsed = useElapsed(agentSince(agent));
  const links = useRowLinks(agent);
  return <AgentRowBody agent={agent} links={links} elapsed={elapsed} detail={agentDetail(t, agent)} foot={null} />;
}

/**
 * An agent row's line two, by the desktop row's rule (`detailLine`): the question while it asks, the result while it waits to be
 * read and works no more, its state's line while it wakes or failed to; nothing otherwise, what it works on being its detail's.
 */
function agentDetail(t: ReturnType<typeof useInterfaceTranslation>["t"], agent: PhoneAgent): ReactNode {
  const line = detailLine({ status_code: agent.status_code, mark: agent.mark, state: { working: agentWorking(agent) } }, agent.line);
  if (!line) return null;
  return (
    <span className={cn("min-w-0 flex-1 truncate", TOLD_LINE_TONE[line.tone])} data-phone-line={line.mode}>
      {/* A Mac that predates wait counts sends no `wait_count`; its working descendants are the children count. */}
      {lineText(t, agent.wait === "children" && agent.wait_count === undefined ? { ...agent, wait_count: agent.descendants_working } : agent, line)}
    </span>
  );
}

/** `computer` is the gathered view's: the open computer's name, under the row while the list mixes computers (`computerChip`). */
export function SleepingRow({ session, computer }: { session: PhoneSleepingSession; computer?: string }) {
  const { t } = useInterfaceTranslation();
  const away = usePhone(outOfReach);
  const action = usePhone((state) => state.sleepAction);
  const pending = action?.sleepId === session.sleep_id && !!action.requestId;
  const uncertain = session.phase === "close_unknown" || session.phase === "wake_unknown";
  const failed = (action?.sleepId === session.sleep_id && action.error) || session.attention;
  const caption = t(sleepingCaption(session));
  const lineShown = failed || session.phase !== "sleeping" || session.checking;
  return (
    <li className="flex min-w-0 items-start gap-sm" data-phone-sleeping={session.sleep_id} data-motion-key={rowMotion({ kind: "sleeping", ...session })}>
      {/* A grey moon at full strength beside the agent's logo, as the desktop's sleeping row (status-marks D-21, B31); sleeping says
          itself there, waking or failing on line two. */}
      <SessionRowBody
        size="phone"
        mark={<><StatusMark mark="asleep" data-phone-mark="asleep" /><AgentMark kind={session.agent_kind} /></>}
        head={<span className="min-w-0 flex-1 truncate text-title text-subtle-foreground">{session.title}<span className="sr-only">, {agentProductName(session.agent_kind)}{lineShown ? null : `, ${caption}`}</span></span>}
        detail={lineShown ? (
          <span className="min-w-0 break-words text-muted-foreground" role={failed ? "status" : undefined} data-phone-sleeping-line="">
            {failed ? t("panes.sleep.requestFailed") : caption}
          </span>
        ) : null}
        foot={computer ? <DeviceTag label={computer} computer /> : null}
      />
      {session.wake_available || uncertain ? (
        <Button
          variant="ghost"
          className="my-xxs min-h-(--size-touch-target) shrink-0 text-body"
          disabled={away || !!action?.requestId || session.checking}
          data-phone-sleep-action={session.wake_available ? "wake" : "check"}
          onClick={() => actOnSleepingSession(session.sleep_id, session.wake_available ? "wake_sleeping_session" : "check_sleeping_session")}
        >
          {session.checking ? t("agents.checking") : pending ? t(session.wake_available ? "panes.sleep.waking" : "agents.checking") : session.wake_available ? t("panes.sleep.wake") : t("workspace.checkStatus")}
        </Button>
      ) : null}
    </li>
  );
}

/**
 * A row of the gathered view (`gather.ts`, PRD device-connect-iroh B55): the row's head, the computer it came from and its line. A
 * press opens it where it lives: the open computer's detail here, another computer's through the start page, which opens that
 * computer's bundle on the agent as a notification does; a person's turn has its Copy and Done here, which reaches the row's own
 * computer (`finishTurn`). A sleeping conversation of another computer opens that computer's own list, where its wake is. `dim` while
 * the row's own computer is out of reach.
 */
export function GatheredRowItem({ item, dim, computer }: { item: GatheredRow; dim: boolean; computer: string | undefined }) {
  const { row } = item;
  if (row.kind === "sleeping" && item.here) return <SleepingRow session={row} computer={computer} />;
  return (
    <li className={dim ? "opacity-(--opacity-dimmed)" : undefined} data-phone-gathered={`${item.host.room}|${rowKey(row)}`} data-motion-key={rowMotion(row, item.here ? "" : item.host.room)}>
      {row.kind === "agent" ? <GatheredAgentRow agent={row} item={item} computer={computer} dim={dim} /> : <GatheredSleepingRow session={row} item={item} computer={computer} />}
    </li>
  );
}

function GatheredAgentRow({ agent, item, computer, dim }: { agent: PhoneAgent; item: GatheredRow; computer: string | undefined; dim: boolean }) {
  const { t } = useInterfaceTranslation();
  const elapsed = useElapsed(agentSince(agent));
  const words = agent.status_code === "sleeping" && agent.mark === "asleep" ? t("panes.sleep.sleeping") : markWords(t, agent);
  // Every row carries its marks as on its computer's own list, from that computer's missions: the open computer's from this
  // page, another's from its own missions frame. Pull requests are watched on the open computer only, so another's rows show none.
  const own = useRowLinks(agent);
  const other = useContext(OtherComputers)[item.host.room];
  const otherLinks = useMemo(() => (item.here ? null : conductorLinks(agent, other?.missions ?? null, null, other?.notices ?? null)), [item.here, agent, other]);
  const links = otherLinks ?? own;
  const marks = [...links.prs.map((pr) => pullLabel(pr)), ...links.missions.map(({ mission }) => `${t("mobile.tab.missions")} ${mission.title}`)];
  const label = [words, agent.title, ...marks, item.host.name, agentProductName(agent.agent_kind), agent.tool, agent.place, agent.device_label, elapsed].filter(Boolean).join(", ");
  const conductor = useOpensBot(agent, item.here);
  const opens = rowOpens(agent);
  const open = () => {
    if (item.here && conductor && opens) openThread(conductor.id, opens.thread);
    else if (item.here) openDetail({ device_id: agent.device_id, pane_id: agent.pane_id }, agent.mark === "look" ? "looks" : "conversation");
    else openAddress(hostLink(item.host, keyTag(agent)));
  };
  return (
    <div className={cn("relative", rowDimmed(agent) && "opacity-(--opacity-dimmed)")}>
      <RowOverlayButton aria-label={label} hover={false} data-phone-agent={`${agent.device_id}|${agent.pane_id}`} onClick={open} />
      <div className="pointer-events-none relative flex">
        <GatheredAgentFace agent={agent} links={links} elapsed={elapsed} computer={computer} here={item.here}>
          <PhoneHumanTurn agent={agent} row elsewhere={item.here ? undefined : { away: dim, devices: other?.devices ?? [], finish: other?.finishTurn }} />
        </GatheredAgentFace>
      </div>
    </div>
  );
}

/**
 * A gathered agent row's face from its values alone: the marks, the title and its time, what it asks or did, its computer's letters
 * before its project, and `children` under them. The gathered list draws it over its press; a scene that shows the phone (What's new)
 * draws it with no links and no press.
 */
export function GatheredAgentFace({ agent, links = NO_LINKS, elapsed, computer, here = true, children }: { agent: PhoneAgent; links?: AgentLinks; elapsed: string | null; computer: string | undefined; /** The open computer's row, whose bot a Conductor's face is read from. */ here?: boolean; children?: ReactNode }) {
  const { t } = useInterfaceTranslation();
  return (
    <AgentRowBody
      agent={agent}
      here={here}
      links={links}
      elapsed={elapsed}
      detail={agent.human_turn ? null : agentDetail(t, agent)}
      foot={
        <>
          {computer ? <DeviceTag label={computer} computer /> : null}
          <PlaceParts agent={agent} project />
        </>
      }
    >
      {children}
    </AgentRowBody>
  );
}

const NO_LINKS: AgentLinks = { missions: [], prs: [] };

function GatheredSleepingRow({ session, item, computer }: { session: PhoneSleepingSession; item: GatheredRow; computer: string | undefined }) {
  const { t } = useInterfaceTranslation();
  const caption = t(sleepingCaption(session));
  return (
    <RowButton
      aria-label={[session.title, item.host.name, agentProductName(session.agent_kind), caption].join(", ")}
      className="rounded-none px-none py-none hover:bg-transparent"
      onClick={() => openAddress(hostLink(item.host, undefined, true))}
    >
      <SessionRowBody
        size="phone"
        mark={<><StatusMark mark="asleep" data-phone-mark="asleep" /><AgentMark kind={session.agent_kind} /></>}
        head={<span className="min-w-0 flex-1 truncate text-title text-subtle-foreground">{session.title}</span>}
        // Sleeping says itself in the moon, as on the desktop's row; waking or failing says so here.
        detail={session.phase !== "sleeping" || session.checking ? <span className="min-w-0 truncate text-muted-foreground">{caption}</span> : null}
        foot={computer ? <DeviceTag label={computer} computer /> : null}
      />
    </RowButton>
  );
}
