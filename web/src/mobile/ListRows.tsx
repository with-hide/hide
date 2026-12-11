// The phone list's rows (PRD mobile-companion-ui B1-B7): a group's top rows,
// each a two-line row (Doop 01), a parent's children under it with a rail,
// opened by the children chip, and the folds. hided decides the
// tree, the order and what is folded (`hide-core` `phone/tree.rs`); this
// draws it and keeps only which parents and folds this phone opened.

import { pullLabel } from "../codeHost";
import { createContext, useContext, useMemo, useState, type ReactNode } from "react";
import { ChevronDownIcon } from "lucide-react";
import { MissionChipFace, TONE_TEXT } from "../components/mission-tone";
import { chipWords, missionStalled, missionToneOf } from "../missions";
import { CLOSED_DIM, PR_LOOK, prCountsSummary, prMarkParts } from "../prMark";
import { cn } from "../lib/utils";
import { agentLinks, type AgentLinks } from "./missionModel";
import type { PhoneMission } from "./protocol";
import { useElapsed } from "../components/elapsed";
import { StatusMark } from "../components/status-mark";
import { SubagentLine, SubagentMoreLine, subagentsOf } from "../components/subagent-row";
import { Button } from "../components/ui/button";
import { RowButton, RowOverlayButton } from "../components/ui/row-button";
import { agentProductName } from "../agentAdapters";
import { TOLD_LINE_TONE, detailLine, lineText, markWords, rowDimmed } from "../agentRow";
import { AgentMark } from "../AgentMark";
import { SessionRowBody } from "../components/session-row";
import type { SessionFace } from "../components/desk/thread-asks";
import { useInterfaceTranslation } from "../i18n/translator";
import { sleepingCaption } from "../sleeping-session";
import { actOnSleepingSession, openAddress, openDetail } from "./connection";
import { groupFolds, groupLines, ownRunKey, type GatheredRow, type KindRows } from "./gather";
import { OwnRows } from "./OwnRows";
import { hostLink } from "./hosts";
import { humanTurnText } from "../humanTurn";
import { AgentLead, AgentTitle, DeviceTag, PhoneChip, PhoneHumanTurn, PlaceParts, useConductorBot } from "./parts";
import { Sheet, SheetContent, SheetDescription, SheetTitle } from "../components/ui/sheet";
import { TreeChipFace } from "../components/tree-chip";
import { agentSince, agentWorking, keyTag, type AgentGroup, type GroupRow, type PhoneAgent, type PhoneSleepingSession } from "./protocol";
import { foldKey, openFold, openThread, setChildrenOpen, usePhone } from "./store";

/**
 * A group's rows: the first few, then the folded ones once "더 보기" opened them (B7), with this computer's own lines (`own`) stood
 * among them as the desktop's 태스크 list stands them, an own line among the folded rows folded with them (`groupLines`).
 */
export function GroupRows({ group, own = [] }: { group: AgentGroup; own?: readonly KindRows[] }) {
  const { t } = useInterfaceTranslation();
  const key = foldKey.group(group.group);
  const opened = usePhone((s) => s.foldsOpen[key] === true);
  const more = group.more ?? [];
  const { runs, folded } = groupLines(group.group, [...group.rows, ...more], own.map((rows) => ({ own: rows })), (row) => row, !opened && groupFolds(group.group, more) ? group.rows.length : undefined);
  return (
    <>
      {runs.map((run) => ("rows" in run ? (
        <ul key={rowKey(run.rows[0]!)}>{run.rows.map((row) => <TopRow key={rowKey(row)} row={row} />)}</ul>
      ) : <OwnRows key={ownRunKey(run.own.own)} own={run.own.own} />))}
      {folded > 0 ? (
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
      <div className={rowDimmed(agent) ? "opacity-(--opacity-dimmed)" : undefined} data-phone-row={tag}>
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
      {subagents.rows.map((row) => <li key={row.id} data-phone-subagent={row.id}><SubagentLine row={row} size="body" /></li>)}
      {subagents.more > 0 ? <li data-phone-subagent-more=""><SubagentMoreLine count={subagents.more} listed={subagents.rows.length} size="body" /></li> : null}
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
        <SheetContent side="bottom" className="phone-safe-bottom max-h-full gap-md overflow-y-auto rounded-t-xl px-lg pt-lg pb-lg" data-phone-children-sheet={keyTag(agent)}>
          <SheetTitle className="text-headline">{title}</SheetTitle>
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
 * Each other computer's missions and notice list by its room, from its own frames (`Presence.frames`, `Presence.notices`), which the
 * gathered view gives its rows: a row's pane ids are its computer's, so it takes its mission chips, and whether one waits on the
 * operator, from that computer's only.
 */
export const OtherRowMissions = createContext<Readonly<Record<string, { missions: readonly PhoneMission[]; notices: Parameters<typeof agentLinks>[3] }>>>({});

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
  return links.missions.map(({ mission, turn }) => (
    <PhoneChip key={mission.id} aria-hidden="true" className={cn("shrink-0 font-mono", TONE_TEXT[missionToneOf(mission.status, turn, missionStalled(mission))])} data-phone-row-mission={mission.id}>
      <MissionChipFace turn={turn} delay={false} status={mission.status} counts={chipWords(mission).counts} icon="size-(--size-icon)" />
    </PhoneChip>
  ));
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
  const conductor = useConductorBot(agent);
  return (
    <div className="relative">
      <RowOverlayButton
        aria-label={label}
        hover={false}
        data-phone-agent={`${agent.device_id}|${agent.pane_id}`}
        className="active:bg-accent"
        // A `look` row opens on 볼 것; a question, an approval or any other row on the conversation as before (B11); a
        // Conductor a bot's thread handed off, that thread (operator 2026-12-10).
        onClick={() => (conductor && agent.bot_conductor ? openThread(conductor.id, agent.bot_conductor.thread) : openDetail({ device_id: agent.device_id, pane_id: agent.pane_id }, agent.mark === "look" ? "looks" : "conversation"))}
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
          <PhoneHumanTurn agent={agent} inset="pointer-events-auto mt-xs" />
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
  const connected = usePhone((state) => state.connected);
  const action = usePhone((state) => state.sleepAction);
  const pending = action?.sleepId === session.sleep_id && !!action.requestId;
  const uncertain = session.phase === "close_unknown" || session.phase === "wake_unknown";
  const failed = (action?.sleepId === session.sleep_id && action.error) || session.attention;
  const caption = t(sleepingCaption(session));
  const lineShown = failed || session.phase !== "sleeping" || session.checking;
  return (
    <li className="flex min-w-0 items-start gap-sm" data-phone-sleeping={session.sleep_id}>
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
          disabled={!connected || !!action?.requestId || session.checking}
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
 * A row of the gathered view (`gather.ts`, PRD device-connect-iroh B55): the row's head, the computer it came from and its line,
 * read-only. A press opens it where it lives: the open computer's detail here, another computer's through the start page, which
 * opens that computer's bundle on the agent as a notification does. A sleeping conversation of another computer opens that
 * computer's own list, where its wake is. `dim` is the open computer's unreachable list, which dims only its own rows.
 */
export function GatheredRowItem({ item, dim, computer }: { item: GatheredRow; dim: boolean; computer: string | undefined }) {
  const { row } = item;
  if (row.kind === "sleeping" && item.here) return <SleepingRow session={row} computer={computer} />;
  return (
    <li className={item.here && dim ? "opacity-(--opacity-dimmed)" : undefined} data-phone-gathered={`${item.host.room}|${rowKey(row)}`}>
      {row.kind === "agent" ? <GatheredAgentRow agent={row} item={item} computer={computer} /> : <GatheredSleepingRow session={row} item={item} computer={computer} />}
    </li>
  );
}

function GatheredAgentRow({ agent, item, computer }: { agent: PhoneAgent; item: GatheredRow; computer: string | undefined }) {
  const { t } = useInterfaceTranslation();
  const elapsed = useElapsed(agentSince(agent));
  const words = agent.status_code === "sleeping" && agent.mark === "asleep" ? t("panes.sleep.sleeping") : markWords(t, agent);
  const turn = agent.human_turn ? humanTurnText(t, agent.human_turn) : null;
  // Every row carries its marks as on its computer's own list, from that computer's missions: the open computer's from this
  // page, another's from its own missions frame. Pull requests are watched on the open computer only, so another's rows show none.
  const own = useRowLinks(agent);
  const others = useContext(OtherRowMissions)[item.host.room];
  const otherLinks = useMemo(() => (item.here ? null : conductorLinks(agent, others?.missions ?? null, null, others?.notices ?? null)), [item.here, agent, others]);
  const links = otherLinks ?? own;
  const marks = [...links.prs.map((pr) => pullLabel(pr)), ...links.missions.map(({ mission }) => `${t("mobile.tab.missions")} ${mission.title}`)];
  const label = [words, agent.title, ...marks, item.host.name, agentProductName(agent.agent_kind), agent.tool, agent.place, agent.device_label, elapsed].filter(Boolean).join(", ");
  const conductor = useConductorBot(agent, item.here);
  const open = () => {
    if (item.here && conductor && agent.bot_conductor) openThread(conductor.id, agent.bot_conductor.thread);
    else if (item.here) openDetail({ device_id: agent.device_id, pane_id: agent.pane_id }, agent.mark === "look" ? "looks" : "conversation");
    else openAddress(hostLink(item.host, keyTag(agent)));
  };
  return (
    <RowButton
      aria-label={label}
      data-phone-agent={`${agent.device_id}|${agent.pane_id}`}
      className={cn("rounded-none px-none py-none hover:bg-transparent active:bg-accent", rowDimmed(agent) && "opacity-(--opacity-dimmed)")}
      onClick={open}
    >
      <GatheredAgentFace agent={agent} links={links} elapsed={elapsed} turn={turn} computer={computer} here={item.here} />
    </RowButton>
  );
}

/**
 * A gathered agent row's face from its values alone: the marks, the title and its time, what it asks or did, and its computer's
 * letters before its project. The gathered list draws it inside its press; a scene that shows the phone (What's new) draws it
 * with no links and no press.
 */
export function GatheredAgentFace({ agent, links = NO_LINKS, elapsed, turn, computer, here = true }: { agent: PhoneAgent; links?: AgentLinks; elapsed: string | null; turn: string | null; computer: string | undefined; /** The open computer's row, whose bot a Conductor's face is read from. */ here?: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <AgentRowBody
      agent={agent}
      here={here}
      links={links}
      elapsed={elapsed}
      detail={
        /* A person's turn says what it waits on; its Done is on the row's own computer. */
        turn ? <span className="min-w-0 flex-1 truncate text-warning" data-phone-line="human_turn">{turn}</span> : agentDetail(t, agent)
      }
      foot={
        <>
          {computer ? <DeviceTag label={computer} computer /> : null}
          <PlaceParts agent={agent} project />
        </>
      }
    />
  );
}

const NO_LINKS: AgentLinks = { missions: [], prs: [] };

function GatheredSleepingRow({ session, item, computer }: { session: PhoneSleepingSession; item: GatheredRow; computer: string | undefined }) {
  const { t } = useInterfaceTranslation();
  const caption = t(sleepingCaption(session));
  return (
    <RowButton
      aria-label={[session.title, item.host.name, agentProductName(session.agent_kind), caption].join(", ")}
      className="rounded-none px-none py-none hover:bg-transparent active:bg-accent"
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
