import { ChevronDownIcon, ChevronRightIcon } from "lucide-react";
import { botStarter } from "../bots";
import { memo, useRef, type KeyboardEvent } from "react";
import { AgentRowMark } from "../AgentRowMark";
import { agentClosing, treeCloseProgress } from "../close";
import { useInterfaceTranslation } from "../i18n/client";
import { useShellStore } from "../store";
import { sleepWaitWords } from "../sleepWait";
import { branchChip, forkLabel, lineParts, lineTone, markTone, markWords, rowAccessibleName, rowDimmed, rowSentence, sidebarLine, projectTreeLine } from "../agentRow";
import { agentWithProfile, recordWords, withoutLook } from "../agentRow";
import { AgentRecordTitle } from "./agent-record-title";
import { SessionNameField, useSessionRename } from "./session-name-field";
import { sessionOfAgent } from "../sessionWork";
import { RowLineText } from "./row-line-text";
import { automationBadge, automationNames, automationRun, homeTurnLine, originLine } from "../hideAiOrigin";
import { AgentForkMark } from "./fork-mark";
import { RevisitStar, starred } from "./revisit-mark";
import { RowLetterMark } from "./letter-mark";
import { cn } from "../lib/utils";
import type { AgentRow } from "../snapshot";
import type { SessionRowMenuId } from "../sessionRowMenu";
import { AskLine, TreeChevron, TreeRails, type TreePlace } from "./agent-tree";
import { AgentPrHover, PrHoverCard } from "./pr-mark";
import { pullsStaleness, rowPulls } from "../prMark";
import type { SessionPull } from "../snapshot";
import { AgentTreePopover } from "./agent-tree-popover";
import { Elapsed, useMinuteClock } from "./elapsed";
import { MissionChip } from "./mission-chip";
import { EntryContextMenu, type MenuEntry } from "./entry-menu";
import { DeviceChip } from "./device-chip";
import { ToolLed } from "./tool-mark";
import { HumanTurnDone, HumanTurnLine } from "./human-turn";
import { LookChip } from "./linked-view";
import type { Actions } from "../actions";
import { PairMark } from "./pair-mark";
import { markedPairs } from "../pairView";
import { workspaceViewOf } from "../workspace";
import { SessionRowBody } from "./session-row";
import { StatusMark } from "./status-mark";
import { beginAgentDrag } from "../agentReference";
import { Badge } from "./ui/badge";
import { Keycap } from "./ui/keycap";
import { Hint } from "./ui/tooltip";
import { useUiStore } from "../ui";

/**
 * A control on the right of a sidebar row that waits for the pointer: its
 * slot is always there, so the title and the time never move, and it shows
 * under the pointer, while focus is anywhere inside the row, while the row's
 * menu is open, and always on an input with no hover (PRD sidebar-readability
 * D-3, B2, B3), as the Projects rows' `ROW_REVEALED` in sidebar.tsx does.
 */
export const REVEALED_CONTROL =
  "opacity-0 group-hover/row:opacity-100 group-focus-within/row:opacity-100 group-data-[state=open]/row:opacity-100 focus-visible:opacity-100 hoverless:opacity-100";

/**
 * An agent row's right-click menu, the one every list draws for a session
 * (`sessionRowMenu.ts`): its items are read when it opens, with whether the
 * row's device answers, and the choice names the row it was opened on. One
 * object serves every row of a list, so the rows stay memoized. `Rename…`
 * turns the row's title into a field, which saves through `rename`.
 */
export type AgentRowMenu = {
  items: (agent: AgentRow, disabled: boolean) => MenuEntry<SessionRowMenuId>[];
  onSelect: (agent: AgentRow, id: Exclude<SessionRowMenuId, "rename_session">) => void;
  rename: Actions["renameSession"];
};

/**
 * The fold slot of a sidebar row with nothing to fold. Every row, agent,
 * checkout or project, ends in its time and then this slot, so the times and
 * the chevrons of checkout and project rows stand in one column (D-3); an
 * agent root's chevron stands at its left instead, as a task's does.
 */
export function FoldLane() {
  return <span aria-hidden="true" data-fold-slot="true" className="w-(--size-lineage-chevron) shrink-0" />;
}

/** Where a sidebar row sits in a drawn tree, and how its chevron opens its children. */
export type SidebarTreeSlot = {
  place: TreePlace;
  /** Null for a row with no children; a grandchild's chevron opens the popover instead. */
  open: boolean | null;
  onToggle: () => void;
  /** Where a root's chevron centers, left of its mark: on its tab's guide, the column the checkout's own chevron and glyph share. */
  fold: string;
  /** Set on a grandchild with children: its chevron opens the tree popover rooted on it. */
  popover: { agents: AgentRow[]; onOpenChild: (paneId: string, label: string) => void; onTask: () => void; actions?: Pick<Actions, "finishHumanTurn" | "openStoreAsk" | "copyText"> } | null;
};

/**
 * One agent in the sidebar, in Agents and under a checkout in Projects (PRD
 * sidebar-readability D-2..D-6; agent-hierarchy-screens D-12, D-37 to D-40,
 * B10 to B17). Line one is the status mark, the provider mark, the stable
 * task name, a branch chip when a delegated row's checkout differs from its
 * parent's, the device chip, the row's own PR icon, the mission chip, and
 * the elapsed time; a raised descendant shows on the root's line, not as a
 * count (needs-you-cleanup B7). In a drawn tree (`tree`) the rails and
 * the chevrons stand left of the marks, a root's on its tab's guide, and a tree row is one line but
 * for a child on another device, whose second line names that device. A
 * Needs You row (`ask`) has no PR icon, and a mission chip only when its ask
 * is that mission's decision: its second line is the verb and what to do. Elsewhere a request or news takes the second line; a quiet
 * sentence is only in the tooltip. `place` is the Agents list's context
 * line; Projects passes none because the rows above say it.
 *
 * Nothing here grows or moves on hover, focus, selection or an open menu:
 * those change a fill, a ring and the chevron's opacity only. The title is
 * 12/400 in every state; attention and selection brighten it rather than
 * thicken it (PRD sidebar-typography D-02). `number` is the digit an ⌥ hold
 * shows at the row's top right (PRD electron-digit-shortcuts-hints B5).
 */
export const SidebarAgentRow = memo(function SidebarAgentRow({
  agent,
  device,
  place,
  placeInHead = false,
  depth,
  tree = null,
  ask = false,
  remote = null,
  selected,
  onOpen,
  onOpenPullRequest,
  inset,
  branchShown = true,
  number = null,
  menu,
  pulls: listed,
  onOpenMission,
  actions = null,
}: {
  agent: AgentRow;
  device: string | null;
  place: string | null;
  /** Names the place's project at the end of line one instead of a line of its own, for a list that keeps each row short. */
  placeInHead?: boolean;
  /** How deep under the root drawn above it; a root is 0. */
  depth: number;
  /** Set where the row is drawn in a tree with its rails and chevron. */
  tree?: SidebarTreeSlot | null;
  /** A Needs You row: its second line is the ask, with no PR or descendant mark (B2). */
  ask?: boolean;
  /** A child on another device than its parent: that device's name and whether it can be reached (B14). */
  remote?: { label: string; reachable: boolean } | null;
  selected: boolean;
  /** `how.tab` is a ⌘-click (Ctrl-click on Windows and Linux): the session's tab even while Desk is in front (PRD desk-2-ui B5). */
  onOpen: (paneId: string, how?: { tab: boolean }) => void;
  /** Opens a PR of the row's mark from its card or list; `external` asks for the default browser. */
  onOpenPullRequest: (pull: SessionPull, external: boolean) => void;
  /** Where a root's first column starts. */
  inset: string;
  /** False where the row above already names the row's checkout. */
  branchShown?: boolean;
  /** The digit a modifier hold shows on this row, or null while none shows. */
  number?: number | null;
  /** The row's right-click menu; the menu key or ⇧F10 on the focused row opens it too. */
  menu: AgentRowMenu;
  /** The PRs its mark draws (`rowPulls`): a 프로젝트 tree root's whole list, as the 태스크 row's; the row's own when absent. */
  pulls?: SessionPull[];
  /** Opens a mission's map from the Conductor's mark (PRD software-factory-conductor B14). */
  onOpenMission?: (missionId: string) => void;
  /** Done on the person's turn the row carries (PRD ask-human B19), and the chip of a View to look at on a raised row (operator decision 2026-11-23); without it the row draws neither. */
  actions?: Pick<Actions, "finishHumanTurn" | "openStoreAsk" | "copyText" | "openLook"> | null;
}) {
  const { t } = useInterfaceTranslation();
  const main = useRef<HTMLButtonElement>(null);
  // `Rename…` names the row's session in its title's place (docs/ui-behavior/sidebar.md).
  const session = sessionOfAgent(agent);
  const rename = useSessionRename(session, main);
  // Each row reads only the facts it draws, so a snapshot that moves nothing here renders nothing.
  const closing = useShellStore((s) => agentClosing(s.rest?.status?.async_operations, agent.pane_id));
  // The session open beside Desk reads as the selected row while Desk is in front, and its hint says where it is (PRD desk-2-ui B4).
  const beside = useBesideDesk(agent.pane_id);
  // The agent drawn in its tab's pair view wears the pair view mark (PRD lane-desk-pair-view B22).
  const paired = useShellStore((s) => markedPairs(workspaceViewOf(s.rest)).some((pair) => pair.pane_id === agent.pane_id));
  // The target of a close with its children counts the panes gone so far, so a long close shows it moves.
  const closingProgress = useShellStore((s) => treeCloseProgress(s.rest?.status?.async_operations, agent.pane_id));
  const pulls = listed ?? rowPulls(agent, "own");
  // The card and the list name a PR by its URL; the row hands on the PR its mark drew.
  const openPull = (url: string, external: boolean) => {
    const pull = pulls.find((entry) => entry.url === url);
    if (!pull) throw new Error("PR card names a pull request outside its row");
    onOpenPullRequest(pull, external);
  };
  const unreachable = remote !== null && !remote.reachable;
  // A raised row draws what its agent opened as a chip under its line, which then says the agent's own (operator decision
  // 2026-11-23); a tree row keeps to one line and draws none, its turn mark saying there is something to look at.
  const look = !tree && !unreachable && actions ? agent.look ?? null : null;
  const line = tree ? projectTreeLine(agent) : sidebarLine(agent, { lookChip: look !== null });
  const branch = branchShown ? branchChip(agent) : null;
  const attention = agent.state.attention;
  // A row on a device that is not connected shows what Hide last knew of it,
  // which may be long over: it draws no mark, and its line says why (status-marks B16).
  const offline = unreachable ? t("agents.line.disconnected", { device: remote.label }) : null;
  // Copy stands beside a person's turn's place wherever Done does (operator decision 2026-11-08).
  const humanActions = agent.human_turn && actions && !offline ? actions : null;
  const lookActions = look ? actions : null;
  const copy = humanActions?.copyText;
  const names = useShellStore((s) => automationNames(s.automations));
  // An automation run's row says which automation started it wherever it stands, its Needs You row too (PRD automations B15).
  const origin = agent.hide_ai && (tree || agent.hide_ai.home === "automations") ? originLine(t, agent.hide_ai, names) : null;
  const titleTone = agent.state.title_emphasized || (selected && agent.state.selection_emphasizes_title) ? "text-foreground" : "text-subtle-foreground";
  // The mark's state and word ride the row's hint, which the mark sits inside (B3).
  const title = device ? `${agent.identity_label} · ${device}` : agent.identity_label;
  // Only a root in the project tree draws a resolved row (it carries `tree`); the raised lists leave it out and a child keeps its own look.
  const resting = tree && depth === 0 && agent.resolved;
  const hint = [beside ? t("desk.room.besideHint") : null, resting ? t("sidebar.resolvedHint", { label: title }) : title, agentWithProfile(t, agent), recordWords(t, agent), agent.record_summary, offline ?? markWords(t, agent), offline ? null : rowSentence(t, agent), place ?? origin].filter(Boolean).join("\n");
  // The hint reads as a card: the title, one muted line of what and how it stands, the summary cut at three lines, and the place.
  // A project tree's row keeps to one line, so what it is waiting on is said here.
  const sentence = offline ? null : rowSentence(t, agent);
  const facts = [agentWithProfile(t, agent), recordWords(t, agent), offline ?? markWords(t, agent)].filter(Boolean).join(" · ");
  const hintBody = (
    <span className="flex flex-col gap-xxs text-left">
      {beside ? <DeskBesideHint /> : null}
      <span className="font-medium text-foreground">{resting ? t("sidebar.resolvedHint", { label: title }) : title}</span>
      {facts ? <span className="text-muted-foreground">{facts}</span> : null}
      {sentence ? <span className="text-muted-foreground">{sentence}</span> : null}
      {agent.record_summary ? <span className="line-clamp-3 text-muted-foreground">{agent.record_summary}</span> : null}
      {place ? <span className="text-micro text-subtle-foreground">{place}</span> : null}
    </span>
  );
  const staleness = ask ? undefined : pullsStaleness(pulls);
  // An agent asleep on its own wait says what it waits on under its title, the hours left under a day (PRD core-wait B18); awake, the line goes.
  const minute = useMinuteClock();
  const waiting = agent.status_code === "sleeping" && agent.sleep?.wait ? sleepWaitWords(agent.sleep.wait, minute, t) : null;
  // The row's line under its title.
  const detail = offline ? (
    <span aria-hidden="true" data-agent-line="disconnected" className="pointer-events-none truncate text-caption leading-(--size-sidebar-line-detail) text-subtle-foreground">
      {offline}
    </span>
  ) : ask && agent.state.ask ? <span className="pointer-events-none flex min-w-0 leading-(--size-sidebar-line-detail)"><AskLine ask={agent.state.ask} copy={copy} textHidden className="flex-1" /></span> : agent.human_turn ? (
    // A tree row's person's turn, its own or raised to it, says where in place of its line (PRD ask-human B14).
    <span className="pointer-events-none flex min-w-0 leading-(--size-sidebar-line-detail)"><HumanTurnLine turn={agent.human_turn} copy={copy} textHidden className="flex-1" /></span>
  ) : ask && agent.hide_ai?.turn && !(line && agent.status_code === "error") ? (
    // What the row's home waits for, after the agent's own ask or block cause (PRD hide-ai-work-home D-14, D-16).
    <span aria-hidden="true" data-agent-home-turn={agent.hide_ai.turn.kind} className="pointer-events-none truncate text-caption leading-(--size-sidebar-line-detail) text-warning">
      {homeTurnLine(t, agent.hide_ai.turn, agent.request?.pull_requests)}
    </span>
  ) : line ? (
    <RowLineText aria-hidden="true" data-agent-line={line.mode} parts={lineParts(t, look ? withoutLook(agent) : agent, line)} className={cn("pointer-events-none text-caption leading-(--size-sidebar-line-detail)", lineTone(line, agent))} />
  ) : waiting ? (
    <span aria-hidden="true" data-agent-line="wait" className="pointer-events-none truncate text-caption leading-(--size-sidebar-line-detail) text-muted-foreground">
      {waiting}
    </span>
  ) : null;
  const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (!tree || tree.open === null || event.metaKey || event.ctrlKey || event.altKey) return;
    if (tree.popover) {
      // A grandchild's children open in its popover: Right opens it as the chevron does (B13, B15).
      if (event.key !== "ArrowRight") return;
      event.preventDefault();
      event.currentTarget.closest("li")?.querySelector<HTMLButtonElement>("[data-tree-chevron]")?.click();
      return;
    }
    if ((event.key === "ArrowRight" && !tree.open) || (event.key === "ArrowLeft" && tree.open)) {
      event.preventDefault();
      tree.onToggle();
    }
  };
  return (
    <EntryContextMenu
      asChild
      label={t("common.entryActions", { name: agent.identity_label })}
      title={agent.identity_label}
      items={() => menu.items(agent, unreachable)}
      onSelect={(id) => (id === "rename_session" ? rename.start() : menu.onSelect(agent, id))}
      data-agent-menu={agent.pane_id}
    >
    <li
      data-pane={agent.pane_id}
      data-attention={attention ? "true" : "false"}
      data-delegated={agent.delegated ? "true" : "false"}
      data-waiting={agent.wait ?? "false"}
      data-agent-device={device ?? undefined}
      data-depth={depth}
      data-unreachable={unreachable ? "true" : undefined}
      className={cn("group/row group/turn relative flex rounded-sm text-body", tree ? "items-stretch pr-xs" : "items-start gap-xs py-xs pr-xs", selected || beside ? tree ? "bg-secondary" : "bg-selected" : "hover:bg-accent", (unreachable || rowDimmed(agent) || resting) && "opacity-(--opacity-dimmed)")}
      style={{ paddingLeft: inset }}
    >
      <Hint label={hint} content={hintBody} reveals>
        <button
          ref={main}
          type="button"
          disabled={unreachable}
          aria-label={[paired ? t("panes.pair.mark") : null, offline ? [agent.identity_label, remote?.label, agentWithProfile(t, agent), offline].filter(Boolean).join(", ") : rowAccessibleName(t, agent, device ?? remote?.label ?? null), forkLabel(t, agent), starred(agent) ? t("taskLens.revisit.starred") : null, closing ? t("agents.closingName") : null, place, waiting].filter(Boolean).join(", ")}
          aria-current={selected || beside ? "true" : undefined}
          data-desk-beside={beside ? "true" : undefined}
          aria-expanded={tree && tree.open !== null && !tree.popover ? tree.open : undefined}
          data-agent-open={agent.pane_id}
          className="absolute inset-0 rounded-sm outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring"
          onClick={(event) => onOpen(agent.pane_id, { tab: event.metaKey || event.ctrlKey })}
          onKeyDown={onKeyDown}
          draggable={!unreachable}
          onDragStart={(event) => beginAgentDrag(agent, event)}
        />
      </Hint>
      {tree ? <TreeRails place={tree.place} /> : null}
      {tree && tree.open !== null && depth > 0 ? <span className="absolute inset-y-0 flex w-(--size-agent-mark)" style={{ left: `calc(${inset} + var(--size-lineage-indent) * ${depth - 1})` }}><RowChevron agent={agent} tree={tree} returnFocus={() => main.current?.focus()} /></span> : null}
      <SessionRowBody
        className={cn(tree && "py-xs")}
        markClassName="pointer-events-none"
        mark={<>
          <StatusMark mark={unreachable ? null : agent.mark} human={agent.human_turn !== undefined} className={markTone(agent)} data-agent-status-mark={unreachable ? "none" : agent.mark} data-agent-status={agent.status_code} />
          {/* A Hide AI row is never in a tree; the Hide owl stands beside the status mark (PRD agent-mark-quiet D-04). The provider's logo follows the view mode or an ⌥ hold, with the owl as its badge (PRD agent-logo-view-mode D-04, D-09). An automation run's row wears the automation's repeat arrow or clock there instead (operator decisions 2026-11-21, 2026-12-02). */}
          <AgentRowMark kind={agent.agent_kind} automation={automationBadge(agent)} hideAi={agent.hide_ai && !tree && !automationRun(agent) ? "sidebar" : null} bot={botStarter(agent)} profile={agent.profile} />
        </>}
        head={<>
          {/* The row button's name already reads all of this out. */}
          {paired ? <PairMark className="pointer-events-none" data-pair-row={agent.pane_id} /> : null}
          {rename.renaming && session ? (
            <SessionNameField session={session} name={agent.identity_label} onRename={menu.rename} onDone={rename.end} />
          ) : (
            <AgentRecordTitle agent={agent} className={cn("pointer-events-none", titleTone)} />
          )}
          <AgentForkMark agent={agent} />
          {starred(agent) ? <RevisitStar /> : null}
          {closing ? (
            <span aria-hidden="true" className="pointer-events-none shrink-0 text-caption text-muted-foreground" data-agent-closing="true">
              {closingProgress ? t("agents.closingProgress", { progress: closingProgress }) : t("agents.closing")}
            </span>
          ) : null}
          {branch ? (
            <Badge aria-hidden="true" variant="secondary" className="pointer-events-none min-w-0 max-w-2/5 shrink font-mono" data-branch-chip={branch}>
              <span className="truncate">{branch}</span>
            </Badge>
          ) : null}
          {device ? (
            <DeviceChip label={device} className="pointer-events-none max-w-2/5" />
          ) : null}
          {placeInHead && place ? <span aria-hidden="true" data-agent-place-head={place} className="pointer-events-none min-w-0 max-w-2/5 shrink truncate text-caption text-muted-foreground">{place.split(" › ")[0]}</span> : null}
          {ask ? null : <AgentPrHover agent={agent} pulls={pulls} card={(icon) => <PrHoverCard agent={agent} pulls={pulls} staleness={staleness} onOpenPullRequest={openPull}>{icon}</PrHoverCard>} />}
          {agent.letters_waiting ? <RowLetterMark /> : null}
          {/* The row whose question is its mission's decision keeps the chip that says which mission (needs-you-cleanup D-12). */}
          {onOpenMission && (!ask || agent.state.ask?.subject?.cause === "mission_decision") ? <MissionChip agent={agent} onOpen={onOpenMission} /> : null}
          {/* A time the core never measured draws nothing, and nothing stands in for it. */}
          <Elapsed since={agent.last_prompt_at_unix_ms} aria-hidden="true" className="pointer-events-none shrink-0 font-mono text-caption text-muted-foreground" data-agent-elapsed="true" />
          {/* Every row ends in the fold slot, so every time ends on one column (sidebar-readability D-3). */}
          <FoldLane />
        </>}
      >
        {/* A bot in its own space leads its row's line with its owl and name, muted, since its first line has no room for it (operator decision 2026-11-14); a 전체 bot's row wears its owl on the mark instead. */}
        <ToolLed tool={offline || !agent.tool?.owns ? undefined : agent.tool} className="pointer-events-none text-caption leading-(--size-sidebar-line-detail)">{detail}</ToolLed>
        {origin ? (
          <span aria-hidden="true" data-agent-task={origin} className="pointer-events-none truncate text-caption leading-(--size-sidebar-line-detail) text-muted-foreground">
            {origin}
          </span>
        ) : null}
        {remote && !offline ? (
          <span aria-hidden="true" data-agent-remote={remote.label} className="pointer-events-none flex min-w-0 pt-xxs">
            <DeviceChip label={remote.label} />
          </span>
        ) : null}
        {agent.human_turn && humanActions ? <HumanTurnDone turn={agent.human_turn} actions={humanActions} className="mt-xxs" /> : null}
        {look && lookActions ? <span className="flex min-w-0 pt-xxs"><LookChip look={look} onOpen={() => lookActions.openLook(agent.pane_id, look)} /></span> : null}
        {place && !placeInHead ? (
          <span aria-hidden="true" data-agent-place={place} className="pointer-events-none truncate text-caption leading-(--size-sidebar-line-detail) text-muted-foreground">
            {place}
          </span>
        ) : null}
      </SessionRowBody>
      {tree && depth === 0 && tree.open !== null ? (
        // A root's chevron stands left of its mark, as a task's does in the 태스크 list; it sits on its tab's guide, so it masks the guide
        // with the row's own fill: the sidebar, then the row's hover or selection over it.
        <span className="absolute top-xs z-20 h-(--size-sidebar-line) w-(--size-lineage-chevron) -translate-x-1/2 bg-sidebar" style={{ left: tree.fold }}>
          <button type="button" tabIndex={-1} aria-expanded={tree.open} aria-label={t(tree.open ? "agentSessions.tree.collapse" : "agentSessions.tree.expand", { name: agent.identity_label })} data-tree-chevron={agent.pane_id} className={cn("flex size-full items-center justify-center text-muted-foreground outline-none hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring", selected ? "bg-secondary" : "group-hover/row:bg-accent")} onClick={tree.onToggle}>
            {tree.open ? <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm)" /> : <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" />}
          </button>
        </span>
      ) : null}
      {number !== null ? <Keycap number={number} /> : null}
    </li>
    </EntryContextMenu>
  );
});

/** A tree row's chevron: it folds the row's children in place, or on a grandchild opens the popover rooted on it (B13). */
function RowChevron({ agent, tree, returnFocus }: { agent: AgentRow; tree: SidebarTreeSlot; returnFocus: () => void }) {
  const { t } = useInterfaceTranslation();
  if (!tree.popover || tree.open === null) {
    return <TreeChevron name={agent.identity_label} open={tree.open} onToggle={tree.onToggle} hangs={tree.place.depth > 0} data-tree-chevron={agent.pane_id} />;
  }
  const { agents, onOpenChild, onTask, actions } = tree.popover;
  const label = t("agentSessions.tree.expand", { name: agent.identity_label });
  return (
    <span className="relative w-(--size-lineage-chevron) shrink-0 self-stretch">
      <span aria-hidden="true" className="absolute top-(--size-lineage-elbow-y) right-xxs left-none h-(--size-hairline) bg-lineage-rail" />
      <AgentTreePopover
        parent={agent}
        agents={agents}
        onOpenChild={onOpenChild}
        onTask={onTask}
        actions={actions}
        returnFocus={returnFocus}
        triggerLabel={label}
        trigger={
          <button type="button" tabIndex={-1} aria-label={label} aria-haspopup="dialog" data-tree-chevron={agent.pane_id} className="relative z-10 mt-xs flex h-(--size-sidebar-line) w-full items-center justify-center rounded-xs bg-sidebar text-muted-foreground outline-none hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring">
            <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" />
          </button>
        }
      />
    </span>
  );
}

/** Whether the session of `paneId` is open beside Desk, which is in front (PRD desk-2-ui B4): its rows read as selected and say so. */
export function useBesideDesk(paneId: string): boolean {
  return useUiStore((s) => s.screen?.kind === "desk" && s.deskRoom.session === paneId);
}

/** The first line of a row's hint while its session is open beside Desk (B4). */
export function DeskBesideHint() {
  const { t } = useInterfaceTranslation();
  return <span className="text-micro text-primary" data-desk-beside-hint="true">{t("desk.room.besideHint")}</span>;
}
