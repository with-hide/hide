import { Fragment, useMemo, type CSSProperties } from "react";
import type { Actions } from "./actions";
import { DeviceChip } from "./components/device-chip";
import { FoldRow } from "./components/fold-row";
import { StatusMark } from "./components/status-mark";
import { RowButton } from "./components/ui/row-button";
import { AgentRowMark } from "./AgentRowMark";
import { QUIET_LINE_TONE, TOLD_LINE_TONE, detailLine, lineText, taskLineTone, turnWorks } from "./agentRow";
import { lineKindWord } from "./agentNotices";
import type { AgentStatusCode, RowMark } from "./snapshot";
import { Elapsed } from "./components/elapsed";
import { RowDevice, RowPlace, SessionRowBody } from "./components/session-row";
import { GuestMark, useGuestPanes } from "./GuestPaneScreen";
import { AutomationMark } from "./components/automation-mark";
import { KindIcon } from "./components/kind-mark";
import { HideBotFace } from "./components/bot-mark";
import { MissionAskLine } from "./components/sidebar-mission-row";
import { AskLine } from "./components/agent-tree";
import { missionAskMore, missionAskText } from "./missionList";
import { missionAsks } from "./missions";
import { missionsOnWire } from "./mobile/protocol";
import { byMachine, guestHead, guestPlaces, guestsOutside, markOf, peerMachines, peerOrder, peerReasonKey, withoutToldShapes, type GuestHeadFolds, type GuestLayout, type GuestPane, type PeerEntry, type PeerLine, type PeerMachine, type PeerRow, type PeerWorkRow } from "./guestWork";
import { OWN_LINE_KINDS, type OwnLine } from "./remoteView";
import { previewText } from "./deskThreads";
import { LookLine } from "./automationMarks";
import { deskAskLine, quotedAnswer } from "./ownAsks";
import { ownWindow } from "./pairing";
import { RenderBoundary } from "./RenderBoundary";
import { useInterfaceTranslation } from "./i18n/client";
import { cn } from "./lib/utils";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

/**
 * One pane of another machine's work on this computer (PRD
 * device-connect-iroh B10), drawn as this computer's own rows are: the mark
 * its machine draws it with, its agent's logo while rows draw logos, and the
 * name its machine calls it by. Its machine is named once by the head it
 * stands under (`GuestMachineRows`); `inset` is where its mark starts. It
 * opens the pane in the center. A
 * machine that told no mark leaves the mark's slot empty, so names line up.
 */
function GuestPaneRow({ pane, actions, inset }: { pane: GuestPane; actions: Actions; inset: string }) {
  const { t } = useInterfaceTranslation();
  const selected = useUiStore((s) => s.screen?.kind === "guest" && s.screen.paneId === pane.id);
  return (
    <li>
      <RowButton
        aria-label={t("pairing.work.rowAria", { label: pane.label, name: pane.machine })}
        aria-current={selected ? "true" : undefined}
        data-guest-row={pane.id}
        data-task-focus="row"
        className={cn("items-start rounded-sm py-0 pr-sm text-caption", selected ? "bg-secondary text-foreground hover:bg-secondary" : "text-subtle-foreground hover:text-foreground")}
        style={{ paddingLeft: inset }}
        onClick={() => actions.openGuestPane(pane.id)}
      >
        {/* The sidebar's one session row (mission-132 ②): its machine is the head above it, so it has no third line. */}
        <SessionRowBody
          mark={<>
            <StatusMark mark={pane.status} data-guest-row-status={pane.status ?? undefined} />
            {pane.agent ? <AgentRowMark kind={pane.agent} /> : null}
          </>}
          head={<span className="min-w-0 flex-1 truncate">{pane.label}</span>}
        />
      </RowButton>
    </li>
  );
}

const NO_FOLDS: GuestHeadFolds = [];

/**
 * Where a place's heads and rows stand: where the head starts, where the
 * rows' marks start (the column of the place's own rows), and the column
 * whose center the rail left of the rows runs down (the glyph column a
 * tab's guide hangs from).
 */
export type GuestColumns = { head: string; rows: string; rail: string };

/**
 * Other machines' work in one place, one head per machine (operator review
 * 2026-11-25): a fold row with the machine's letters once,
 * `<machine>에서 시킨 일` and how many, then its rows, whose marks stand on
 * the column of the place's own rows, with a tree rail down their left that
 * ties them to the head.
 * A head folds as the list's other folds do, and the core keeps it by the
 * machine and `folder`, the place's folder (`""` outside every project);
 * folded, it shows its count and nothing more, and is marked while it holds
 * the pane the center shows (`guestHead`).
 */
function GuestMachineRows({ panes, folder, columns, actions }: { panes: readonly GuestPane[]; folder: string; columns: GuestColumns; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const machines = useMemo(() => byMachine(panes), [panes]);
  const folds = useShellStore((s) => s.rest?.ui_state?.folded_guest_work ?? NO_FOLDS);
  const inFront = useUiStore((s) => (s.screen?.kind === "guest" ? s.screen.paneId : null));
  return (
    <ul data-guest-machines={folder === "" ? "outside" : "project"}>
      {machines.map((group) => {
        const { open, current } = guestHead(folds, group, folder, inFront);
        return (
          <li key={group.deviceId} data-guest-group={group.deviceId}>
            <FoldRow
              label={t("pairing.work.group", { name: group.machine })}
              count={group.panes.length}
              expanded={open}
              current={current}
              lead={<GuestMark pane={group} named={false} />}
              inset={columns.head}
              onToggle={() => actions.toggleGuestWorkFold(group.deviceId, folder)}
              data-guest-head={group.deviceId}
            />
            {open ? (
              // The rail is drawn by the list itself, so the list holds only its rows.
              <ul
                className="relative before:pointer-events-none before:absolute before:inset-y-xxs before:left-(--guest-rail) before:w-(--size-hairline) before:bg-lineage-rail before:content-['']"
                style={{ "--guest-rail": `calc(${columns.rail} - var(--size-hairline) / 2)` } as CSSProperties}
                aria-label={t("pairing.work.groupAria", { name: group.machine })}
                data-guest-rail={group.deviceId}
              >
                {group.panes.map((pane) => (
                  <GuestPaneRow key={pane.id} pane={pane} actions={actions} inset={columns.rows} />
                ))}
              </ul>
            ) : null}
          </li>
        );
      })}
    </ul>
  );
}

const NO_CHECKOUTS: ReadonlySet<string> = new Set();

/**
 * The panes of other machines' work started in one of `projectId`'s folders
 * that stand at the project's end, inside it (B10): those whose checkout the
 * tree, as `layout` says it is drawn, draws no row for and no fold keeps
 * (`guestPlaces`); `folder` is the project's.
 */
export function GuestProjectRows({ projectId, folder, layout, columns, actions }: { projectId: string; folder: string; layout: GuestLayout; columns: GuestColumns; actions: Actions }) {
  const panes = useGuestPanes();
  const atEnd = useMemo(() => guestPlaces(panes, projectId, layout).atEnd, [panes, projectId, layout]);
  if (atEnd.length === 0) return null;
  return (
    <li data-project-guests={projectId}>
      <GuestMachineRows panes={atEnd} folder={folder} columns={columns} actions={actions} />
    </li>
  );
}

/** The panes of other machines' work started in `checkoutId`'s folder, after that checkout's own rows (B10); `folder` is the checkout's. */
export function GuestCheckoutRows({ projectId, checkoutId, folder, columns, actions }: { projectId: string; checkoutId: string; folder: string; columns: GuestColumns; actions: Actions }) {
  const panes = useGuestPanes();
  const mine = useMemo(() => guestPlaces(panes, projectId, { open: true, rows: new Set([checkoutId]), folded: NO_CHECKOUTS }).byCheckout.get(checkoutId) ?? NO_PANES, [panes, projectId, checkoutId]);
  if (mine.length === 0) return null;
  return <GuestMachineRows panes={mine} folder={folder} columns={columns} actions={actions} />;
}

const NO_PANES: GuestPane[] = [];

/** The panes of other machines' work and the one the center shows, for `guestFoldInFront` to say which fold holds it. */
export function useGuestInFront(): { panes: readonly GuestPane[]; inFront: string | null } {
  const inFront = useUiStore((s) => (s.screen?.kind === "guest" ? s.screen.paneId : null));
  const panes = useGuestPanes();
  return useMemo(() => ({ panes, inFront }), [panes, inFront]);
}

/**
 * The panes of other machines' work that stand under no project of this
 * computer, one head per machine that asked for them, worded as every
 * other head is (B10). `projects` are the projects whose rows draw their
 * own.
 */
export function GuestMachineGroups({ actions, projects, columns }: { actions: Actions; projects: ReadonlySet<string>; columns: GuestColumns }) {
  const panes = useGuestPanes();
  const outside = useMemo(() => guestsOutside(panes, projects), [panes, projects]);
  if (outside.length === 0) return null;
  return (
    <li className="mt-xs" data-guest-outside="true">
      <GuestMachineRows panes={outside} folder="" columns={columns} actions={actions} />
    </li>
  );
}

/**
 * A connected machine's own rows in `group`, as that machine told them, on
 * this computer's own window only: another computer showing this one's
 * screen shows this computer's work and nobody else's.
 */
export function usePeerRows(group: "needs_you" | "done"): PeerRow[] {
  const machines = usePeerMachines(group);
  return useMemo(() => machines.flatMap(({ rows }) => rows), [machines]);
}

/**
 * Each connected machine's own rows and lines in `group` with how many it
 * counts there (`peerMachines`), on this computer's own window only: what a
 * list draws, and what its head counts (`peerCount`).
 */
export function usePeerMachines(group: "needs_you" | "done"): PeerMachine[] {
  const own = useShellStore((s) => ownWindow(s.pairing));
  const work = useShellStore((s) => s.rest?.navigator?.peer_work);
  const peers = useShellStore((s) => s.rest?.navigator?.peers);
  const notices = useShellStore((s) => s.rest?.navigator?.notices);
  return useMemo(() => (own ? peerMachines(useShellStore.getState().rest, group) : NO_PEERS), [own, work, peers, notices, group]);
}

const NO_PEERS: PeerMachine[] = [];

/**
 * The line another machine told, when it has the words and the mode a line has here; a line of a shape this build does not
 * know is read as none, so the row says what a build before lines says.
 */
function toldLine(row: PeerWorkRow) {
  const line = row.line;
  return line && typeof line.text === "string" && typeof line.mode === "string" ? line : null;
}

/**
 * The second line another machine's row draws, by the rule this computer's rows draw theirs (`detailLine`) over the line and the
 * facts it told; null when it told them and the rule draws none, or when it told none this build can read (`toldLine`).
 */
function peerLine(row: PeerWorkRow) {
  const line = toldLine(row);
  if (!line) return null;
  const status_code = row.status_code as AgentStatusCode;
  return detailLine({ status_code, mark: row.mark as RowMark, state: { working: turnWorks({ turn: row.turn, status_code }) } }, line);
}

/** The mark a line of `kind` wears where an agent row wears its logo: the mission's, an automation's, Hide Bot's. */
function PeerLineMark({ kind }: { kind: string }) {
  if (kind === "mission") return <KindIcon kind="mission" className="size-(--size-agent-badge-compact)" />;
  if (kind === "automation") return <AutomationMark />;
  if (kind === "bot") return <HideBotFace className="size-(--size-agent-badge-compact)" />;
  return null;
}

/** The line as the machine's own notice opens it, when this build knows its kind. */
function ownLine(line: PeerLine["line"]): OwnLine | null {
  const kind = OWN_LINE_KINDS.find((one) => one === line.kind);
  return kind ? { kind, id: line.id } : null;
}

const NO_JOBS: Readonly<Record<string, never>> = {};

/**
 * The second line of a line to read, in the words and the tone this computer's own row of it has: a run's answer quoted
 * and muted (`AutomationLookAnswer`), a thread's last reply bright (`previewText`); a session it started came named, so it
 * needs none of that machine's jobs.
 */
function doneLine(line: PeerLine["line"], t: ReturnType<typeof useInterfaceTranslation>["t"]): { text: string; tone: string } | null {
  if (line.reply) {
    const reply = previewText(line.reply, NO_JOBS, t);
    return reply && { text: reply.text, tone: "text-foreground" };
  }
  return line.detail ? { text: line.kind === "automation" ? quotedAnswer(line.detail) : line.detail, tone: QUIET_LINE_TONE } : null;
}

/**
 * Another machine's own mission, automation or Hide Bot line in 내 차례 or
 * 읽을 것 (mission-135 peer, mission-181), drawn as this computer's own lines
 * of that group are: the turn mark, or the mark to read its machine draws, and
 * the kind's mark, the title and the time since it asked or its result came,
 * why it asks (a mission's and a bot's in the words this computer's own rows of
 * them use, read from the mission and the ask it carried, `MissionAskLine`,
 * `deskAskLine`) or what it said
 * (`doneLine`), then the project, the bot or how the run ended (`LookLine`), and
 * that machine's chip. It opens on that
 * machine's screen as its notice does (`openComputerLine`), or that machine's
 * tile.
 */
function PeerLineRow({ entry, actions, treeIndent }: { entry: PeerLine; actions: Actions; treeIndent: boolean }) {
  const { t } = useInterfaceTranslation();
  const { line, group, deviceId, machine } = entry;
  const kindWord = lineKindWord(t, line.kind);
  const [ask] = useMemo(() => (line.kind === "mission" && line.mission ? missionAsks(missionsOnWire([line.mission]), [line.id]) : []), [line.kind, line.mission, line.id]);
  const done = group === "done" ? doneLine(line, t) : null;
  const reason = ask ? [missionAskText(ask, t), missionAskMore(ask, t)].filter(Boolean).join(" · ") : (done ? done.text : group === "done" && line.run ? null : ((line.ask ? deskAskLine(line.ask, t) : line.detail) || kindWord));
  // Where a project stands: the bot that asks, on its own device's name when it is another device's, as this computer's row has it.
  const from = line.ask?.device_bot;
  const place = from ? `${from.name} · ${from.device}` : (line.ask?.bot ?? line.place);
  const tone = group === "done" ? (done?.tone ?? QUIET_LINE_TONE) : "text-warning";
  const open = ownLine(line);
  return (
    <li data-peer-machine={deviceId}>
      <RowButton
        aria-label={[t("pairing.work.peerRowAria", { title: line.title, name: machine }), reason, place].filter(Boolean).join(", ")}
        data-peer-line={`${deviceId}:${line.kind}:${line.id}`}
        data-peer-group={group}
        data-task-focus="row"
        className={cn("items-start py-0 text-caption text-subtle-foreground hover:text-foreground", treeIndent ? "rounded-xs pr-xs pl-none" : "rounded-sm px-sm")}
        onClick={() => (open ? actions.openComputerLine(deviceId, open) : actions.focusDevice(deviceId))}
      >
        {treeIndent ? <span aria-hidden="true" className="w-(--size-lineage-chevron) shrink-0" /> : null}
        <SessionRowBody
          mark={<>
            <StatusMark mark={group === "done" ? (markOf(line.mark) ?? "done") : "turn"} />
            <PeerLineMark kind={line.kind} />
          </>}
          head={<>
            <span className={cn("min-w-0 flex-1 truncate text-foreground", treeIndent && "font-medium")}>{line.title}</span>
            <Elapsed since={line.changed_at_unix_ms} aria-hidden="true" className="shrink-0 font-mono text-caption text-muted-foreground" data-peer-elapsed="true" />
          </>}
          detail={ask
            ? <span aria-hidden="true" className="flex min-w-0 flex-1" data-peer-reason="true"><MissionAskLine ask={ask} className="min-w-0 flex-1" /></span>
            : reason ? <span aria-hidden="true" className={cn("min-w-0 truncate", tone)} data-peer-reason="true">{reason}</span> : null}
          foot={<>
            {place ? <RowPlace data-peer-place={place}>{place}</RowPlace> : null}
            {line.run ? <span aria-hidden="true" className="flex min-w-0 shrink"><LookLine run={line.run} /></span> : null}
            <RowDevice label={machine} aria-hidden="true" />
          </>}
        />
      </RowButton>
    </li>
  );
}

/**
 * Another machine's own Needs You or Done rows (D-50, B49), after this
 * computer's, one machine's rows together in the order its own list of that
 * name stands them (`peerOrder`), then `More N` for the ones it counts past
 * those it told, whose press opens that machine's screen. Each row is drawn as this computer's own are: the status mark and the
 * agent's logo as the logo view mode says, the title and the time since it
 * changed, then why it waits on its second line, and where it runs and the
 * machine's chip, the one another device's row in 내 차례 wears (operator
 * review 2026-11-23), on its third (mission-132 ②). This computer rings nothing for them; the machine that
 * owns the work picks where its notice goes.
 */
export function PeerWorkRows({ group, list, actions, treeIndent = false }: {
  group: "needs_you" | "done";
  /**
   * The list it stands in, whose own rows' line colour it takes: the task list's by the group (`taskLineTone`), the
   * sidebar's by the line its machine told (`TOLD_LINE_TONE`, the rule `lineTone` draws there).
   */
  list: "tasks" | "sidebar";
  actions: Actions;
  /** Leave the tree chevron's room, so the rows line up under a list whose rows have one. */
  treeIndent?: boolean;
}) {
  const { t } = useInterfaceTranslation();
  const machines = usePeerMachines(group);
  const stood = useMemo(() => machines.map((machine) => ({ ...machine, entries: peerOrder(machine, group, list) })), [machines, group, list]);
  return stood.map(({ deviceId, machine, entries, count }) => (
    <Fragment key={deviceId}>
      {entries.map((entry) => {
        const key = "row" in entry ? `${entry.deviceId}:${entry.row.id}` : `${entry.deviceId}:${entry.line.kind}:${entry.line.id}`;
        const draw = (one: PeerEntry) => ("row" in one
          ? <PeerAgentRow entry={one} group={group} list={list} actions={actions} treeIndent={treeIndent} />
          : <PeerLineRow entry={one} actions={actions} treeIndent={treeIndent} />);
        // What it told past its words is shaped by that machine's phone frames, which a later build may change: a shape this
        // build cannot draw is recorded once and the entry is drawn as from a build that told none (`withoutToldShapes`).
        return <RenderBoundary key={key} region="peer_row" fallback={draw(withoutToldShapes(entry))}>{draw(entry)}</RenderBoundary>;
      })}
      {count > entries.length ? (
        <li data-peer-machine={deviceId}>
          <FoldRow
            label={t("sidebar.raisedMore")}
            count={count - entries.length}
            expanded={null}
            badge={<DeviceChip label={machine} />}
            inset={treeIndent ? "calc(var(--size-lineage-chevron) + var(--spacing-xs))" : undefined}
            onToggle={() => actions.focusDevice(deviceId)}
            data-peer-more={deviceId}
          />
        </li>
      ) : null}
    </Fragment>
  ));
}

/** One of another machine's agent rows, as `PeerWorkRows` draws it. */
function PeerAgentRow({ entry, group, list, actions, treeIndent }: { entry: PeerRow; group: "needs_you" | "done"; list: "tasks" | "sidebar"; actions: Actions; treeIndent: boolean }) {
  const { t } = useInterfaceTranslation();
  const { row, deviceId, machine } = entry;
  const reasonKey = peerReasonKey(row);
  const said = peerLine(row);
  const reason = said ? lineText(t, { ...row, status_code: row.status_code as AgentStatusCode }, said) : toldLine(row) ? null : (row.detail ?? (reasonKey ? t(reasonKey) : null));
  const tone = said && list === "sidebar" ? TOLD_LINE_TONE[said.tone ?? "subtle"] : taskLineTone(group);
  return (
          <li data-peer-machine={deviceId}>
            <RowButton
              aria-label={[t("pairing.work.peerRowAria", { title: row.title, name: machine }), row.place, reason].filter(Boolean).join(", ")}
              data-peer-row={`${deviceId}:${row.id}`}
              data-peer-group={group}
              data-task-focus="row"
              className={cn("items-start py-0 text-caption text-subtle-foreground hover:text-foreground", treeIndent ? "rounded-xs pr-xs pl-none" : "rounded-sm px-sm")}
              // That computer's work opens on its own screen with the work chosen (D-78, D-81); without a desktop to draw it, its tile.
              onClick={() => actions.openComputerAgent(deviceId, row.id)}
            >
              {treeIndent ? <span aria-hidden="true" className="w-(--size-lineage-chevron) shrink-0" /> : null}
              <SessionRowBody
                mark={<>
                  <StatusMark mark={markOf(row.mark)} read={row.read === true} />
                  <AgentRowMark kind={row.agent_kind} />
                </>}
                head={<>
                  <span className={cn("min-w-0 flex-1 truncate text-foreground", treeIndent && "font-medium")}>{row.title}</span>
                  <Elapsed since={row.changed_at_unix_ms} aria-hidden="true" className="shrink-0 font-mono text-caption text-muted-foreground" data-peer-elapsed="true" />
                </>}
                // Why it waits is its question or its result; where it runs and the machine's chip stand on line three.
                // What it asks leads its line in 내 차례, as this computer's raised rows draw it (`AskLine`).
                detail={group === "needs_you" && row.ask
                  ? <span aria-hidden="true" className="flex min-w-0 flex-1" data-peer-reason="true"><AskLine ask={row.ask} textHidden className="flex-1" /></span>
                  : reason ? <span aria-hidden="true" className={cn("min-w-0 truncate", tone)} data-peer-reason="true" data-peer-line-mode={said?.mode}>{reason}</span> : null}
                foot={<>
                  {row.place ? <RowPlace>{row.place}</RowPlace> : null}
                  <RowDevice label={machine} aria-hidden="true" />
                </>}
              />
            </RowButton>
          </li>
  );
}
