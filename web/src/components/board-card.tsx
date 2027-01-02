// A card of the task board (docs/ui-behavior/task-board.md): one thing in
// flight in three lines, its title, why it stands there, and the project with
// the time, on the session row's own body (`SessionRowBody`), so a card and
// the row it widens from read alike. What ended well leads its line with a
// green check and what stopped with a red cross, and no other card wears
// either. A press anywhere but a control of its own is the card's.

import { CircleCheckIcon, CircleXIcon, StickyNoteIcon } from "lucide-react";
import type { DragEvent, ReactNode } from "react";
import type { Actions } from "../actions";
import { AgentMark } from "../AgentMark";
import { AgentRowMark } from "../AgentRowMark";
import { agentWithProfile } from "../agentRow";
import { LookLine } from "../automationMarks";
import { isOnce } from "../automationWords";
import { HIDE_FACE, rowBotFace } from "../deskBots";
import { useStartFailure } from "../BoardHandOver";
import { previewText, threadRowName, threadWorkWords } from "../deskThreads";
import { automationRun } from "../hideAiOrigin";
import { frontDeviceId } from "../devices";
import { useInterfaceTranslation } from "../i18n/client";
import { formatDateTime } from "../i18n/format";
import { requireInterfaceLanguage } from "../i18n/locale";
import { cn } from "../lib/utils";
import { botStarter } from "../bots";
import { deskAskLine, ownAskDevice, ownAskKey, ownAskSince, pressOwnAsk, type DeskAsk, type DeskThreadLine, type OwnAsk } from "../ownAsks";
import { machineName } from "../screenMachine";
import { useShellStore } from "../store";
import type { TaskEntry } from "../taskList";
import { groupLabel, heldWords, useTaskLines, waitedSince } from "../TaskLens";
import type { Todo } from "../todos";
import { AskPlace } from "./desk/bot-talk";
import { ThreadBotFace } from "./desk/thread-face";
import { AutomationMark } from "./automation-mark";
import { formatAgo, useClockText, useElapsed } from "./elapsed";
import { KindIcon } from "./kind-mark";
import { RowDevice, RowPlace, SessionRowBody } from "./session-row";
import { AutomationAskLine, AutomationLookAnswer } from "./sidebar-automation-row";
import { useAskBot } from "./sidebar-desk-ask-row";
import { MissionAskLine, useMissionPlace } from "./sidebar-mission-row";
import { SidebarPeerUpdateRow } from "./sidebar-peer-update-row";
import { RowOverlayButton } from "./ui/row-button";

/** A card's surface, which another machine's own rows take too (`TaskBoard`). */
export const CARD_SURFACE = "relative rounded-lg bg-card";

/** A to-do's card is dragged to a column that takes it (`boardDrop.ts`); only the board reads what it carries. */
export type CardDrag = { onDragStart: () => void; onDragEnd: () => void };
const DRAGGED = "application/x-hide-todo";

const dragProps = (drag: CardDrag | undefined) => (drag ? {
  draggable: true,
  onDragStart: (event: DragEvent) => { event.dataTransfer.effectAllowed = "move"; event.dataTransfer.setData(DRAGGED, "1"); drag.onDragStart(); },
  onDragEnd: drag.onDragEnd,
} : {});

function BoardCard({ mark, title, line, place, time, chips, label, selected = false, onOpen, drag, children, ...data }: {
  mark?: ReactNode;
  title: string;
  /** Why it stands here. */
  line?: ReactNode;
  place?: ReactNode;
  /** `30분 전`, `40분째` or `13:05`, after the project. */
  time?: string | null;
  chips?: ReactNode;
  /** What the card's press is called, when the title alone does not say it. */
  label?: string;
  /** The place at the right shows it. */
  selected?: boolean;
  onOpen: () => void;
  drag?: CardDrag;
  children?: ReactNode;
} & Record<`data-${string}`, string | undefined>) {
  return (
    <li className={cn(CARD_SURFACE, selected && "ring-2 ring-primary")} {...dragProps(drag)} data-board-card="true" data-selected={selected ? "true" : undefined} {...data}>
      <RowOverlayButton aria-label={label ?? title} aria-pressed={selected} onClick={onOpen} className="rounded-lg" data-board-card-open="true" />
      <SessionRowBody
        className="pointer-events-none relative gap-sm px-md py-sm [&_button]:pointer-events-auto"
        mark={mark}
        markClassName={mark ? undefined : "hidden"}
        head={<span className="min-w-0 truncate text-body font-semibold text-foreground" title={title}>{title}</span>}
        detail={line}
        foot={place || time || chips ? <>
          {place || time ? <span className="flex min-w-0 items-center">{place}{time ? <span className="shrink-0 tabular-nums" data-board-card-time="true">{place ? `, ${time}` : time}</span> : null}</span> : null}
          {chips}
        </> : null}
      >
        {children}
      </SessionRowBody>
    </li>
  );
}

/** What ended well leads its line with it: an agent's turn, a thread's, and an automation's run with its answer. */
function Finished() {
  return <CircleCheckIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-success" data-board-finished="true" />;
}

/** `30분 전`, counted on the window's clock. */
function useAgoOrNone(at: number | null | undefined): string | null {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  return useClockText((now) => (at ? formatAgo(language, t, at, now) : null));
}

/** `40분째`: how long it has been at it. */
function useLasting(since: number | null | undefined): string | null {
  const { t } = useInterfaceTranslation();
  const time = useElapsed(since);
  return time === null ? null : t("taskBoard.for", { time });
}

/** A to-do's end as its card says it: the clock today, the date before. */
export function useEndedAt(todo: Pick<Todo, "task" | "column">): string | null {
  const { i18n } = useInterfaceTranslation();
  const at = todo.task.since_unix_ms;
  if (at === null) return null;
  return formatDateTime(requireInterfaceLanguage(i18n.language), at, todo.column === "ended_today" ? { hour: "2-digit", minute: "2-digit", hourCycle: "h23" } : { month: "long", day: "numeric" });
}

/** A to-do's project, after the mark every to-do's card has. */
function TodoProject({ todo }: { todo: Todo }) {
  const { t } = useInterfaceTranslation();
  return <><StickyNoteIcon aria-hidden="true" className="mr-xs size-(--size-icon-sm) shrink-0" /><RowPlace data-board-card-place={todo.project?.id ?? ""}>{todo.project?.label ?? t("taskBoard.own")}</RowPlace></>;
}

/** Why the core stands a to-do where it does, in one line; none where its card says it already. */
function useTodoWhy(todo: Todo | null, handing: boolean): { text: string; tone: "calm" | "turn" | "stopped" } | null {
  const { t } = useInterfaceTranslation();
  const failure = useStartFailure();
  const why = todo?.task.why;
  if (handing) return { text: t("taskBoard.choosing"), tone: "calm" };
  switch (why?.kind) {
    case "starting": return { text: t("taskBoard.starting"), tone: "calm" };
    case "start_failed": return { text: (why.code && failure({ code: why.code })) || t("taskBoard.startFailed"), tone: "stopped" };
    case "agent_closed": return { text: t("taskBoard.agentClosed"), tone: "calm" };
    case "said": return { text: why.text, tone: "turn" };
    case "spec_changed": return { text: `${t("taskBoard.specChanged")} · ${t("taskBoard.readsFirst")}`, tone: "calm" };
    case "ended": return why.by.kind === "merge" ? { text: t("taskBoard.endedByMerge", { pr: why.text ?? "PR" }), tone: "calm" } : why.text ? { text: why.text, tone: "calm" } : null;
    default: return null;
  }
}

function WhyLine({ why }: { why: NonNullable<ReturnType<typeof useTodoWhy>> }) {
  return (
    <span className={cn("flex min-w-0 flex-1 items-center gap-xs", why.tone === "turn" ? "text-warning" : why.tone === "stopped" ? "text-destructive" : "text-subtle-foreground")} title={why.text} data-board-why={why.tone}>
      {why.tone === "stopped" ? <CircleXIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" data-board-stopped="true" /> : null}
      <span className="min-w-0 truncate">{why.text}</span>
    </span>
  );
}

/** The operator's own to-do with no agent's row: its title, its project and, where the core says why, that line; ended, a green check and when. */
export function TodoCard({ todo, handing = false, selected, onOpen, drag }: { todo: Todo; /** It is being handed over at the right. */ handing?: boolean; selected: boolean; onOpen: () => void; drag?: CardDrag }) {
  const { t } = useInterfaceTranslation();
  const ended = todo.column === "ended_today" || todo.column === "past";
  const at = useEndedAt(todo);
  const why = useTodoWhy(todo, handing);
  return (
    <BoardCard
      data-board-todo={todo.task.key}
      data-board-column={handing ? "working" : todo.column}
      mark={ended ? <CircleCheckIcon aria-hidden="true" className="size-(--size-icon) text-success" /> : undefined}
      title={todo.task.title}
      line={why ? <WhyLine why={why} /> : undefined}
      label={[todo.task.title, why?.text, todo.project?.label ?? t("taskBoard.own")].filter(Boolean).join(", ")}
      place={<TodoProject todo={todo} />}
      time={ended ? at : null}
      selected={selected}
      onOpen={onOpen}
      drag={drag}
    />
  );
}

/** An agent's task: its mark, its question, its result or what it does now, and since when. Of a `todo`, the one card of both. */
export function TaskCard({ entry, todo = null, selected, actions, onOpen, drag }: { entry: TaskEntry; todo?: Todo | null; selected: boolean; actions: Actions; onOpen: () => void; drag?: CardDrag }) {
  const { t } = useInterfaceTranslation();
  const { agent, card } = entry;
  const lines = useTaskLines(entry, true, actions);
  const working = card.group === "working";
  const since = waitedSince(entry);
  const ago = useAgoOrNone(working ? null : since);
  const lasting = useLasting(working ? since : null);
  const why = useTodoWhy(todo, false);
  const title = todo?.task.title ?? agent.identity_label;
  const state = card.state === "blocked" ? <CircleXIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-destructive" data-board-stopped="true" />
    : card.state === "done" ? <Finished /> : null;
  // A row at work draws no second line, and a card always says why it stands here: what it does now, or its group's own word.
  const said = lines.detail ?? <span className="min-w-0 truncate text-subtle-foreground">{heldWords(t, agent).split("\n")[0] || groupLabel(card.group === "done" ? "done" : working ? "working" : "needs_you", t)}</span>;
  return (
    <BoardCard
      data-board-task={agent.pane_id}
      data-board-group={card.group}
      data-board-todo={todo?.task.key}
      mark={<AgentMark kind={agent.agent_kind} automation={automationRun(agent)} bot={botStarter(agent)} profile={agent.profile} />}
      title={title}
      label={[title, why?.text, agentWithProfile(t, agent), entry.device, groupLabel(card.group === "done" ? "done" : working ? "working" : "needs_you", t)].filter(Boolean).join(", ")}
      line={why ? <WhyLine why={why} /> : state ? <span className="flex min-w-0 flex-1 items-center gap-xs">{state}{said}</span> : said}
      place={todo ? <TodoProject todo={todo} /> : lines.place}
      time={working ? lasting : ago}
      chips={lines.chips}
      selected={selected}
      onOpen={onOpen}
      drag={drag}
    >
      {lines.below}
    </BoardCard>
  );
}

/** An item of the list with no agent row: a mission's, an automation's, a Hide Bot thread's or a paired machine's update. Its press is its row's. */
export function OwnCard({ own, actions }: { own: OwnAsk; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const deviceId = ownAskDevice(own);
  const device = useShellStore((s) => (deviceId === frontDeviceId(s.rest) ? null : machineName(s.rest?.navigator?.devices, deviceId, t)));
  const ago = useAgoOrNone(ownAskSince(own));
  const shared = { time: ago, chips: device ? <RowDevice label={device} /> : null, onOpen: () => pressOwnAsk(actions, own), "data-board-own": ownAskKey(own) };
  switch (own.kind) {
    case "mission":
      return <MissionCard ask={own.ask} {...shared} />;
    case "automation":
      return <BoardCard {...shared} mark={<AutomationMark />} title={own.ask.automation.name} line={<AutomationAskLine ask={own.ask} />} />;
    case "automation_look":
    case "automation_rest":
      return <BoardCard {...shared} mark={<AgentRowMark kind={own.ask.automation.agent.kind} automation />} title={own.ask.automation.name} line={own.ask.run?.answer?.trim() ? <span className="flex min-w-0 flex-1 items-center gap-xs"><Finished /><AutomationLookAnswer look={own.ask} /></span> : <LookLine run={own.ask.run} once={isOnce(own.ask.automation)} />} />;
    case "desk":
      return <ThreadAskCard ask={own.ask} {...shared} />;
    case "desk_thread":
      return <ThreadCard line={own.ask} work={own.group === "working"} {...shared} />;
    case "peer_update":
      // Its row is the whole of it, in a card's surface.
      return <SidebarPeerUpdateRow ask={own.ask} inset="var(--spacing-md)" actions={actions} task />;
  }
}

type Shared = { time: string | null; chips: ReactNode; onOpen: () => void; "data-board-own": string };

function MissionCard({ ask, ...shared }: { ask: Extract<OwnAsk, { kind: "mission" }>["ask"] } & Shared) {
  const place = useMissionPlace(ask);
  return <BoardCard {...shared} mark={<KindIcon kind="mission" className="size-(--size-agent-badge-compact)" />} title={ask.mission.title} line={<MissionAskLine ask={ask} className="min-w-0 flex-1" />} place={place ? <RowPlace data-board-card-place={ask.mission.workspace_id}>{place}</RowPlace> : null} />;
}

function ThreadAskCard({ ask, ...shared }: { ask: DeskAsk } & Shared) {
  const { t } = useInterfaceTranslation();
  const { bot, line } = useAskBot(ask);
  // The face says which bot, as on its row; a thread's card names it in the project's place too, the bot's own talk in its title.
  const place = ask.device_bot ? <AskPlace bot={ask.device_bot} /> : bot && bot.name !== ask.title ? <RowPlace>{bot.name}</RowPlace> : null;
  return <BoardCard {...shared} mark={<ThreadBotFace thread={ask.thread} bot={bot ?? HIDE_FACE} />} title={ask.title} label={`${ask.title}, ${line}`} line={<span className="min-w-0 truncate text-warning">{deskAskLine(ask, t)}</span>} place={place} />;
}

function ThreadCard({ line, work, ...shared }: { line: DeskThreadLine; work: boolean } & Shared) {
  const { t } = useInterfaceTranslation();
  const { row } = line;
  const bot = useShellStore((s) => rowBotFace(row, s.desk));
  const lasting = useLasting(work ? line.since_unix_ms : null);
  const said = work ? threadWorkWords(row, t) : previewText(row, {}, t)?.text;
  return (
    <BoardCard
      {...shared}
      mark={<ThreadBotFace thread={line.thread} bot={bot ?? HIDE_FACE} />}
      title={threadRowName(row)}
      line={<span className="flex min-w-0 flex-1 items-center gap-xs">
        {work ? null : <Finished />}
        <span className="min-w-0 truncate text-subtle-foreground">{said || groupLabel(work ? "working" : "done", t)}</span>
      </span>}
      place={bot ? <RowPlace>{bot.name}</RowPlace> : null}
      time={work ? lasting : shared.time}
    />
  );
}
