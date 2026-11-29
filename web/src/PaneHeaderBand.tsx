import { GitForkIcon } from "lucide-react";
import { useMemo, type ReactNode } from "react";
import type { TFunction } from "i18next";
import type { Actions } from "./actions";
import { agentProductName } from "./agentAdapters";
import { askWhat } from "./components/agent-tree";
import { AgentPrMark } from "./components/pr-mark";
import { rowPulls } from "./prMark";
import { AgentTreePopover } from "./components/agent-tree-popover";
import { Elapsed } from "./components/elapsed";
import { Hint } from "./components/ui/tooltip";
import { useInterfaceTranslation } from "./i18n/client";
import { cn } from "./lib/utils";
import { type PaneBand, type PaneHeader, type PaneRow, type SnapshotRest, type AgentRow } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { relationState } from "./lineage";
import { notConnectedText, useUnreachable } from "./deviceReach";
import { useRelationProgress } from "./PaneRelations";
import { markTone, markWords, recordWords, waitWord } from "./agentRow";
import { allAgents, agentsByPane } from "./paneAgents";
import { paneChildren, type PaneChildren } from "./paneChildren";
import { sessionOfAgent } from "./sessionWork";
import { statusText } from "./agentStatus";
import { StatusMark } from "./components/status-mark";
import { TreeChipFace } from "./components/tree-chip";
import { PaneTurnCard, requestWords, type TurnCardTrigger } from "./PaneTurnCard";
import { planOfPane, planWorkLine } from "./plans";
import { missionOfPane, missionWorkLine } from "./missions";
import { usePaneTurnRowMode } from "./drawnDisplay";
import { Button } from "./components/ui/button";
import { RowOverlayButton } from "./components/ui/row-button";
import { HumanTurnDone, type HumanTurnTarget } from "./components/human-turn";
import { HumanTurnCopy } from "./components/human-turn-copy";

/**
 * Marks the pane Fork agent made (PRD fork-operator-root B8, B9): a quiet icon after
 * the title whose name says where it was forked from. While the source still runs
 * that conversation the mark is a button that opens it; once the source closed or
 * moved on it names no pane and opens nothing. Only the core's fork fact draws it.
 */
export function PaneForkMark({ pane, actions }: { pane: PaneRow; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const source = pane.fork?.forked_from;
  if (!source) return null;
  if (source.pane_id && source.label) return <ForkSourceButton paneId={pane.id} source={{ paneId: source.pane_id, name: source.label }} actions={actions} />;
  const label = t("panes.fork.forked");
  return (
    <Hint label={label}>
      <span className="flex shrink-0 items-center text-subtle-foreground" role="img" aria-label={label} data-pane-fork="">
        <GitForkIcon className="size-(--size-icon-sm)" aria-hidden="true" />
      </span>
    </Hint>
  );
}

/** The mark of a fork whose source still runs its conversation: it opens the source. */
function ForkSourceButton({ paneId, source, actions }: { paneId: string; source: { paneId: string; name: string }; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const progress = useRelationProgress(paneId, source.paneId);
  const label = t("panes.fork.forkedFrom", { name: source.name });
  const pending = progress?.phase === "pending";
  const failed = progress?.phase === "failed";
  return (
    <Hint label={failed ? progress.message : label}>
      <button
        type="button"
        className={cn("flex shrink-0 items-center rounded-xs text-subtle-foreground outline-none hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring disabled:opacity-50", failed && "text-destructive")}
        aria-label={label}
        aria-busy={pending}
        data-pane-fork={source.paneId}
        disabled={pending || (failed && !progress.retryable)}
        onClick={() => actions.followRelation(paneId, source.paneId, source.name)}
      >
        <GitForkIcon className="size-(--size-icon-sm)" aria-hidden="true" />
      </button>
    </Hint>
  );
}

/**
 * The pane's second row over its terminal (docs/UI_BEHAVIOR.md, Agent panes and
 * the Agents explorer): the child-tree entry, then the turn the core selects,
 * `<request> → <answer>`, where the answer is an ask, the pane agent's own
 * progress or a finished turn's result. A working turn with nothing beyond
 * its request shows the request alone: the status mark and the working line
 * already say it works. The View menu's mode shapes it: one line cuts the
 * request and the answer, an ask included, on one row, two lines give the
 * request its own row, and off draws no row: the children button stands on
 * the head (`PaneHeadChildren`) and the pane's own ask rides it as
 * `PaneAskMark`. Neither the terminal viewport nor its PTY grid moves for it.
 */
export function PaneHeaderBand({ paneId, header, actions, flow = false }: {
  paneId: string;
  header: PaneHeader | undefined;
  actions: Actions;
  /** The row takes its own height and the body starts under it (the conversation mode); without it the row overlays the terminal without changing its grid. */
  flow?: boolean;
}) {
  const { t } = useInterfaceTranslation();
  const relation = useUiStore((state) => state.relation);
  const outcome = useShellStore((state) => state.rest?.status?.pane_focus_request);
  const agents = usePaneAgents();
  const { children, devices } = usePaneChildren(paneId, agents);
  const self = agentsByPane(agents).get(paneId);
  const childConnection = children?.unavailableDevice ? notConnectedText(devices?.status?.remote, devices?.navigator?.devices, children.unavailableDevice, t) : null;
  const mode = usePaneTurnRowMode();
  const off = mode === "off";
  // A Conductor's pane says its waiting decision, else the nodes a worker is
  // at, and nothing when no node runs: the mission line owns the place, so
  // the Conductor's own plan or progress does not stand in (PRD
  // mission-plan-visibility B9, D-21).
  const mission = useShellStore((state) => missionOfPane(state.rest, allAgents(state.agents, state.rest?.status?.remote), paneId));
  const missionLine = mission ? missionWorkLine(mission, t) : null;
  // Off draws no row; a raised descendant's ask stays on the head's children
  // button's warning border. A waiting decision is the operator's to answer and
  // the Conductor's own work left is not, so the decision takes its place.
  const ownBand = off ? null : header?.band ?? null;
  const band = ownBand?.kind === "stopped" && !ownBand.raised && missionLine?.decision ? null : ownBand;
  // A running plan's current step and its line take the progress place (PRD hide-plan B7).
  const planLine = useShellStore((state) => {
    const plan = planOfPane(state.rest, paneId);
    return plan ? planWorkLine(plan) : null;
  });
  const ownProgress = band || off ? null : mission ? missionLine?.text ?? null : planLine ?? header?.progress ?? null;
  const request = off ? null : header?.request ?? null;
  const finished = !band && !off && (header?.finished ?? false);
  // A Conductor's mission line already names the work its children do.
  const waitingOnChildren = band || off || missionLine ? null : header?.waiting_on_children ?? null;
  const waitingOnSubagents = band || off ? null : header?.waiting_on_subagents ?? null;
  const waiting = waitingOnChildren || waitingOnSubagents ? waitWord(t, waitingOnChildren ? { wait: "children", wait_count: waitingOnChildren, wait_subagents: waitingOnSubagents } : { wait: "subagents", wait_count: waitingOnSubagents }) : null;
  // Background tasks the ended turn left running, in the words and the count its sidebar row says.
  const waitingOnBackground = band || off ? null : header?.waiting_on_background ?? null;
  const background = waitingOnBackground ? waitWord(t, { wait: "background", wait_count: waitingOnBackground }) : null;
  // Before any early return: a hook runs on every render.
  // A raised ask names the device its pane is on; any other band's pane is looked up in the rows.
  const unreachable = useUnreachable(band?.raised ? { device: band.raised.open_device_id ?? null } : band?.action ? { pane: band.action.pane_id } : null);
  const humanTurn = band ? bandHumanTurn(band, self) : null;
  const workingLine = header?.working ? <div className="pointer-events-none absolute inset-x-0 top-0 z-10 h-[calc(2*var(--size-hairline))] bg-agent-working" data-pane-working-line={paneId} /> : null;
  const below = self && (children || self.subagents) ? self : null;
  // The questions still waiting are the turn's tail, `· 질문 N`, and draw the row when nothing else would.
  const openAsks = useOpenAsks(paneId);
  if (off || (!band && !below && !ownProgress && !request && !finished && !waiting && !background && openAsks.length === 0)) return workingLine;
  // An own question on the row is one of them already, so beside it the tail counts the rest, `· 외 N건`.
  const restAsks = otherAsks(openAsks, band);
  const asks = (tail: boolean) => (restAsks.length === 0 ? null
    : <OpenAsksButton paneId={paneId} count={restAsks.length} label={ownQuestion(band) ? t("agentSessions.moreAsks", { count: restAsks.length }) : t("openAsks.count", { count: restAsks.length })} actions={actions} tail={tail} />);
  // A sentence the tail follows keeps its own width, so the tail stands right after it and not at the row's end.
  const sentence = restAsks.length > 0 || background ? "min-w-0 truncate" : "min-w-0 flex-1 truncate";
  const tracked = band?.action && relation?.sourcePaneId === paneId && relation.targetPaneId === band.action.pane_id ? relation : null;
  const progress = relationState(tracked, outcome, t);
  const navigation = progress?.phase === "failed" ? progress.message : progress?.phase === "pending" ? t("panes.relation.opening", { name: tracked!.label }) : null;
  const tree = below ? <PaneTreeButton paneId={paneId} parent={below} children={children} agents={agents} actions={actions} connection={childConnection} /> : null;
  const answer = <>
    {band ? <AskBand paneId={paneId} band={band} navigation={navigation} unreachable={unreachable} failed={progress?.phase === "failed"} actions={actions} hasTree={tree !== null} tail={asks(true)} /> : <>
      {finished ? <span className="shrink-0 font-medium text-success" data-pane-finished={paneId}>{t("paneTurn.finished")}</span> : null}
      {waiting ? <span className={sentence} data-pane-children-wait={waitingOnChildren ? paneId : undefined} data-pane-subagents-wait={waitingOnChildren ? undefined : paneId}>{waiting}</span> : null}
      {ownProgress ? <Hint label={ownProgress}><span className={cn(sentence, missionLine?.decision && "text-mission-hold")} data-pane-own-progress={paneId} data-pane-mission-line={missionLine ? (missionLine.decision ? "decision" : "running") : undefined}>{ownProgress}</span></Hint> : null}
      {background ? <>
        {finished || waiting || ownProgress ? <span aria-hidden="true" className="shrink-0 text-subtle-foreground">·</span> : null}
        <span className={sentence} title={background} data-pane-background-wait={paneId}>{background}</span>
      </> : null}
      {childConnection ? <span className={cn("min-w-0 truncate", ownProgress ? "max-w-1/4 shrink" : "flex-1")} title={childConnection} data-pane-child-connection={paneId}>{childConnection}</span> : null}
      {asks(true)}
    </>}
    {band?.action ? <button type="button" data-pane-band-open={paneId} disabled={unreachable !== null || progress?.phase === "pending" || (progress?.phase === "failed" && !progress.retryable)} aria-busy={progress?.phase === "pending"} className="shrink-0 rounded-xs border border-border bg-background px-xs py-xxs text-micro text-foreground outline-none hover:brightness-95 focus-visible:ring-1 focus-visible:ring-ring disabled:opacity-50" onClick={() => actions.followRelation(paneId, band.action!.pane_id, band.action!.label)}>{progress?.phase === "failed" && progress.retryable ? t("common.retry") : t("common.open")}</button> : null}
    {humanTurn ? <HumanTurnDone turn={humanTurn} actions={actions} variant="outline" reason={unreachable === null} className="shrink-0" /> : null}
  </>;
  const kind = band?.kind ?? (finished ? "finished" : ownProgress ? "progress" : waiting || background ? "waiting" : request ? "request" : below ? "children" : "open_asks");
  // A working turn with no word beyond its request, or a parent with no turn
  // to show, draws no answer at all, so two lines never add an empty one.
  const answered = (kind !== "request" && kind !== "children" && kind !== "open_asks") || childConnection !== null;
  // An ask is the one row the operator acts on, so it keeps the raised
  // surface; work left and a quiet turn sit in the head's surface.
  const tone = band && !unfinished(band) ? "bg-secondary border-l-2 border-warning text-foreground" : "bg-card border-t border-border text-muted-foreground";
  const twoLines = mode === "two_lines";
  // With a request the whole `<request> → <answer>` is the turn card's one
  // trigger: its button lies behind the row, the words let a press through
  // to it, and every control in the row (the children button, Open, Done,
  // copy) keeps its own press above it.
  const through = request ? "pointer-events-none relative [&_button]:pointer-events-auto [&_[data-human-turn-place]]:pointer-events-auto [&_[data-pane-band-who]]:pointer-events-auto" : null;
  return <div className={cn("z-10 bg-background", flow ? "relative shrink-0" : "absolute inset-x-0 top-0")} data-pane-turn-row-place={flow ? "flow" : "overlay"}>
    {/* One row whether or not it leads with a request, so the tree's
        popover stays open when the request comes or goes. One line caps the
        request at two fifths when an answer follows and cuts each part, so
        no turn grows over the terminal; two lines stack the parts, each cut. */}
    <div className={cn("relative flex min-w-0 gap-x-xs px-sm text-caption", twoLines ? "flex-col items-stretch" : "flex-nowrap items-center", tone)} data-pane-header-band={kind} data-pane-turn={request ? paneId : undefined} data-pane-turn-row-mode={mode}>
      {request ? <PaneTurnCard paneId={paneId} actions={actions} anchorClassName="peer/turn absolute inset-0" trigger={(state) => <TurnRowButton paneId={paneId} request={request} state={state} />} /> : null}
      {tree || request || (openAsks.length > 0 && !answered) ? (
        <div key="request" className={cn("flex h-(--size-pane-header) min-w-0 shrink items-center gap-xs", !twoLines && answered ? "max-w-2/5" : "max-w-full", through, request && "text-subtle-foreground", request && TURN_LIT)} data-pane-turn-part="request">
          {tree}
          {request ? <span className="min-w-0 truncate" data-pane-turn-request-text="true">{requestWords(t, request)}</span> : null}
          {/* With no answer the questions end the request; with no request either, the oldest question says what waits. */}
          {answered ? null : asks(request !== null)}
          {openAsks.length > 0 && !request && !answered ? <span className="min-w-0 truncate" data-pane-open-ask-text={paneId}>{openAsks[0]!.text}</span> : null}
        </div>
      ) : null}
      {answered ? (
        <div key="answer" className={cn("flex h-(--size-pane-header) min-w-0 max-w-full items-center gap-xs", !twoLines && "grow", !twoLines && !request && "basis-0", through, request && TURN_LIT)} data-pane-turn-part="answer">
          {request ? <span aria-hidden="true" className="shrink-0 text-subtle-foreground">→</span> : null}
          {answer}
        </div>
      ) : null}
    </div>
    {workingLine}
  </div>;
}

/** The turn's words brightened together while the pointer is on the row or its card is open; a word in its own colour keeps it. */
const TURN_LIT = "peer-hover/turn:text-foreground peer-has-[[data-state=open]]/turn:text-foreground";

/**
 * The turn card's trigger: the whole `<request> → <answer>` row, a button
 * behind its words that lights the row under the pointer, named `요청: …`
 * with no word before the request on screen, and one stop for the keyboard.
 * A press or focus on it opens the turn card, the pointer passing over does
 * not; it never takes the keyboard from the terminal.
 */
function TurnRowButton({ paneId, request, state }: { paneId: string; request: NonNullable<PaneHeader["request"]>; state: TurnCardTrigger }) {
  const { t } = useInterfaceTranslation();
  return (
    <RowOverlayButton
      aria-label={`${t("paneTurn.request")}: ${requestWords(t, request)}`}
      aria-expanded={state.open}
      data-pane-turn-request={paneId}
      data-pinned={state.pinned || undefined}
      data-state={state.open ? "open" : "closed"}
      className="rounded-none"
      onMouseDown={(event) => event.preventDefault()}
      onClick={state.onToggle}
      onFocus={state.onFocus}
      onBlur={state.onBlur}
      onKeyDown={state.onKeyDown}
    />
  );
}

/**
 * The children button on the pane's head while the View menu turns the turn
 * row off, before the head's tools, so a parent adds no row over the terminal
 * in that mode; one line and two lines keep it at their row's left.
 */
export function PaneHeadChildren({ paneId, actions }: { paneId: string; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const mode = usePaneTurnRowMode();
  const agents = usePaneAgents();
  const { children, devices } = usePaneChildren(paneId, agents);
  const self = agentsByPane(agents).get(paneId);
  if (mode !== "off" || !self || (!children && !self.subagents)) return null;
  const connection = children?.unavailableDevice ? notConnectedText(devices?.status?.remote, devices?.navigator?.devices, children.unavailableDevice, t) : null;
  return <PaneTreeButton paneId={paneId} parent={self} children={children} agents={agents} actions={actions} connection={connection} />;
}

/**
 * The pane's own ask on its head while the View menu turns the turn row off:
 * its verb and wait, a trigger of the turn card as the request is, so a
 * question is never hidden by the mode. A raised descendant's ask stays on the
 * children button's warning border, whose tree opens on it.
 */
export function PaneAskMark({ paneId, header, actions }: { paneId: string; header: PaneHeader | undefined; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const mode = usePaneTurnRowMode();
  const band = header?.band ?? null;
  const rest = otherAsks(useOpenAsks(paneId), band).length;
  if (mode !== "off" || !band || band.raised || band.kind === "raised") return null;
  const what = band.kind === "approval" || band.kind === "answer" ? askWhat(t, band.kind, band.reason, band.subject) : band.reason;
  const verb = bandVerbWords(t, band.kind);
  // A question counts the others that wait with it, `질문 3`, so the head holds one mark and not two.
  const words = ownQuestion(band) && rest > 0 ? t("openAsks.count", { count: rest + 1 }) : verb;
  return <PaneTurnCard paneId={paneId} actions={actions} trigger={(state) => (
    <button
      type="button"
      aria-label={what ? `${verb}: ${what}` : verb}
      aria-expanded={state.open}
      data-pane-ask-mark={paneId}
      data-state={state.open ? "open" : "closed"}
      className={cn("flex shrink-0 items-center rounded-xs text-caption font-semibold whitespace-nowrap tabular-nums outline-none hover:underline focus-visible:ring-1 focus-visible:ring-ring", unfinished(band) ? "text-foreground" : "text-warning", band.read && "opacity-(--opacity-read-status)")}
      onMouseDown={(event) => event.preventDefault()}
      onClick={state.onToggle}
      onFocus={state.onFocus}
      onBlur={state.onBlur}
      onKeyDown={state.onKeyDown}
    >
      <span data-verb={band.kind}>{words}</span>
    </button>
  )} />;
}

type OpenAsk = NonNullable<AgentRow["open_asks"]>["items"][number];
const NO_ASKS: OpenAsk[] = [];

/** The pane's own question, the one ask that is also one of its waiting questions; a raised descendant's, an approval and a stop are not. */
function ownQuestion(band: PaneBand | null): band is PaneBand {
  return band !== null && band.kind === "answer" && !band.raised;
}

/** The waiting questions the pane's ask does not already say: all of them, but beside its own question the ones other than that one. */
function otherAsks(asks: OpenAsk[], band: PaneBand | null): OpenAsk[] {
  if (!ownQuestion(band)) return asks;
  const laid = band.subject?.cause === "open_ask" ? band.subject.id : null;
  return asks.filter((ask) => ask.id !== laid && ask.text !== band.reason);
}

/** The questions the pane's agent put to the operator that still wait, oldest first (status-model.md, A question still waiting). */
function useOpenAsks(paneId: string): OpenAsk[] {
  return useShellStore((state) => allAgents(state.agents, state.rest?.status?.remote).find((agent) => agent.pane_id === paneId)?.open_asks?.items ?? NO_ASKS);
}

/**
 * The pane's `질문 N`, in words in the question colour (`--open-ask`): how
 * many questions the agent put to the operator still wait, while the agent
 * works too. It takes no warning colour, border or fill: a kept question is no
 * call to act, and only a Needs You ask wears the warning colour. A press
 * opens the turn card, which lists them with 무시하기. On the pane's second row
 * (`PaneHeaderBand`) it is the turn's `tail`, `· 질문 N` after the answer or the
 * request as a row's line ends with `· 백그라운드 N`, so the head keeps its
 * width for the title; `PaneOpenAsksMark` puts it on the head while the View
 * menu turns that row off.
 */
function OpenAsksButton({ paneId, count, label, actions, tail = false }: { paneId: string; count: number; /** `질문 N`, or `외 N건` beside the pane's own question. */ label: string; actions: Actions; /** Follows the turn's words on the second row. */ tail?: boolean }) {
  return <PaneTurnCard paneId={paneId} actions={actions} anchorClassName="flex shrink-0 items-center" trigger={(state) => (
    <Button
      variant="text"
      size="inline"
      aria-label={label}
      aria-expanded={state.open}
      data-pane-open-asks={paneId}
      data-open-asks={count}
      data-state={state.open ? "open" : "closed"}
      className={cn("shrink-0 whitespace-nowrap text-caption text-open-ask tabular-nums hover:text-open-ask", !tail && "font-semibold")}
      onMouseDown={(event) => event.preventDefault()}
      onClick={state.onToggle}
      onFocus={state.onFocus}
      onBlur={state.onBlur}
      onKeyDown={state.onKeyDown}
    >
      {tail ? "· " : null}{label}
    </Button>
  )} />;
}

/**
 * The pane's `질문 N` on its head while the View menu turns the turn row off; in the other modes the row draws it. While the
 * pane's own question rides the head (`PaneAskMark`), that mark counts them and this one draws nothing.
 */
export function PaneOpenAsksMark({ paneId, header, actions }: { paneId: string; header: PaneHeader | undefined; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const mode = usePaneTurnRowMode();
  const count = useOpenAsks(paneId).length;
  if (mode !== "off" || count === 0 || ownQuestion(header?.band ?? null)) return null;
  return <OpenAsksButton paneId={paneId} count={count} label={t("openAsks.count", { count })} actions={actions} />;
}

/** The pane's own ask's verb, as the row's ask starts with it; a stop is work left, `일 남음`, as the row's line says. */
function bandVerbWords(t: TFunction<"translation">, kind: PaneBand["kind"]): string {
  if (kind === "approval" || kind === "answer") return t(`agentSessions.verb.${kind}`);
  return kind === "blocked" ? t("agentSessions.tag.blocked") : statusText(t, "unfinished");
}

/** The pane's own work left: not the operator's to answer, so it is drawn without the warning colour. */
function unfinished(band: PaneBand): boolean {
  return band.kind === "stopped" && !band.raised;
}

/**
 * An ask, led by whose it is: the pane's own approval or answer says only what
 * is asked, its rail and colour saying whose turn it is; a block or a stop
 * starts with its word (`막힘`, `일 남음`); and a raised descendant's starts
 * with that agent's name and relationship, so the row never reads as its
 * parent's own ask.
 * The pane's own ask dims once the operator has looked and stays until it is
 * answered. The older more-asks trigger remains only when it is the
 * available tree access.
 */
function AskBand({ paneId, band, navigation, unreachable, failed, actions, hasTree, tail }: { paneId: string; band: PaneBand; navigation: string | null; unreachable: string | null; failed: boolean; actions: Actions; hasTree: boolean; /** The questions still waiting, drawn right after the ask's words so the wait keeps the row's end. */ tail: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const agents = usePaneAgents();
  const self = agentsByPane(agents).get(paneId);
  const raised = band.raised ?? null;
  const origin = raised?.verb === "draft" ? agentsByPane(agents).get(raised.raised_pane_id) : null;
  const originTitle = raised?.origin_title ?? (raised?.verb === "draft" ? origin?.identity_label : raised?.title);
  const originDepth = raised ? raised.path.length + (raised.verb === "draft" ? 1 : 0) : 0;
  const what = raised ? askWhat(t, raised.verb, raised.what, raised.subject) : band.kind === "approval" || band.kind === "answer" ? askWhat(t, band.kind, band.reason, band.subject) : band.reason;
  const minutes = band.since_unix_ms == null ? null : Math.max(0, Math.floor((Date.now() - band.since_unix_ms) / 60_000));
  // The path from the root already ends with the agent named; the wait is its verb's (B5).
  const who = raised ? [
    raised.verb === "draft" ? origin && agentProductName(origin.agent_kind) : agentProductName(raised.agent_kind),
    (raised.verb === "draft" && originTitle ? [...raised.path, originTitle] : raised.path).join(" › "),
    [raised.verb === "draft" ? origin?.checkout_label : raised.checkout, minutes === null ? null : t("agentSessions.waited", { minutes, verb: t(`agentSessions.verb.${raised.verb}`) })].filter(Boolean).join(" · "),
  ].filter(Boolean).join("\n") : null;
  const more = !hasTree && band.more > 0 && self ? <AgentTreePopover
    parent={self}
    actions={actions}
    agents={agents}
    raised
    onOpenChild={(id, label) => actions.followRelation(paneId, id, label)}
    onTask={() => actions.revealTask(paneId)}
    returnFocus={() => document.querySelector<HTMLButtonElement>(`[data-pane-band-more="${paneId}"]`)?.focus()}
    triggerLabel={t("agentSessions.moreAsks", { count: band.more })}
    trigger={<Button variant="text-link" size="inline" data-pane-band-more={paneId} className="shrink-0 px-xs py-xxs text-micro text-muted-foreground underline-offset-2">{t("agentSessions.moreAsks", { count: band.more })}</Button>}
  /> : null;
  const read = !raised && band.read;
  const humanTurn = bandHumanTurn(band, self);
  return <>
    <span className={cn("group/turn flex min-w-0 flex-[3] items-center gap-xs", read && "opacity-(--opacity-read-status)")} data-pane-band-read={read ? "true" : undefined}>
      {raised || band.kind === "approval" || band.kind === "answer" ? null : <span className={cn("shrink-0 font-semibold", unfinished(band) ? "text-foreground" : "text-warning")} data-verb={band.kind}>{bandVerbWords(t, band.kind)}</span>}
      {raised && originTitle ? <Hint label={who!}><span className="flex min-w-0 max-w-1/3 shrink items-center gap-xxs font-semibold" data-pane-band-who={raised.raised_pane_id}><span className="min-w-0 truncate">{originTitle}</span><span className="shrink-0 text-muted-foreground">({t(originDepth > 2 ? "panes.children.descendant" : "panes.children.direct")})</span></span></Hint> : null}
      <Hint label={navigation ?? what ?? ""}><span className={cn("min-w-0 truncate", !tail && "flex-1", failed && "text-destructive", humanTurn && !navigation && "cursor-text select-text")} role={failed ? "alert" : navigation ? "status" : undefined} data-human-turn-place={humanTurn && !navigation ? humanTurn.id : undefined} data-pane-band-navigation={navigation ? failed ? "failed" : "pending" : undefined}>{navigation ?? what}</span></Hint>
      {humanTurn && !navigation ? <HumanTurnCopy turn={humanTurn} copy={actions.copyText} /> : null}
      {tail}
    </span>
    {unreachable && !navigation ? <span className="min-w-0 max-w-1/4 shrink truncate text-muted-foreground" title={unreachable} data-pane-band-unreachable="true">{unreachable}</span> : null}
    {raised?.unreceived_by && minutes !== null ? <span className="min-w-0 max-w-1/4 flex-1 truncate text-muted-foreground" data-pane-band-unreceived="true">{t("agentSessions.unreceived", { name: raised.unreceived_by, minutes })}</span> : null}
    {raised?.unreceived_by ? null : <Elapsed since={band.since_unix_ms} className={cn("shrink-0 font-mono text-micro text-muted-foreground", read && "opacity-(--opacity-read-status)")} />}
    {more}
  </>;
}

/** The person's turn a band asks, the pane's own or raised to it, which Done settles after Open (PRD ask-human B15). */
function bandHumanTurn(band: PaneBand, self: AgentRow | undefined): HumanTurnTarget | null {
  const raised = band.raised ?? null;
  const human = raised ? (raised.subject?.cause === "human_turn" ? raised.subject : null) : band.subject?.cause === "human_turn" ? band.subject : null;
  return human ? { id: human.id, kind: human.kind, place: human.place, device_id: raised ? raised.open_device_id : self?.human_turn?.device_id } : null;
}

/** Every agent row this page knows, including a device's retained topology; it changes only when a row does. */
export function usePaneAgents(): AgentRow[] {
  return useShellStore((state) => allAgents(state.agents, state.rest?.status?.remote));
}

/**
 * This pane's child rows. Only a pane that is a parent reads the device
 * connection rows its totals depend on; every other pane stays out of the rest
 * of the snapshot, so it neither re-renders nor recomputes when it moves.
 */
function usePaneChildren(paneId: string, agents: AgentRow[]): { children: PaneChildren | null; devices: SnapshotRest | null } {
  const parent = (agentsByPane(agents).get(paneId)?.lineage_child_pane_ids?.length ?? 0) > 0;
  const deviceList = useShellStore((state) => (parent ? state.rest?.navigator?.devices : null));
  const remote = useShellStore((state) => (parent ? state.rest?.status?.remote : null));
  const devices = useMemo<SnapshotRest | null>(() => (parent ? { navigator: { devices: deviceList ?? undefined }, status: { remote: remote ?? undefined } } : null), [parent, deviceList, remote]);
  const children = useMemo(() => paneChildren(paneId, agents, devices), [paneId, agents, devices]);
  return { children, devices };
}

/**
 * The status mark, logo and title of an agent pane's head as one button once
 * the pane's session is known (PRD overview-device-tasks B22-B24), except a
 * 볼 것 mark, which is a button of its own beside it (`LookButton`): it shows
 * that session's record in the lane, and a press on the record already shown
 * goes back to the list. A shell, or an agent whose session is not known yet,
 * keeps the plain head. The press never takes the keyboard from the terminal.
 */
export function PaneRecordButton({ paneId, title, product, actions, children, plain }: { paneId: string; title: string; product: string; actions: Actions; children: ReactNode; plain: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const agent = agentsByPane(usePaneAgents()).get(paneId);
  // Only this machine's id, so the head redraws on its own pane's changes rather than on every snapshot.
  const session = agent ? sessionOfAgent(agent) : null;
  if (!session) return <>{plain}</>;
  // The mark's words ride the button's name, which the mark sits inside (status-marks B36); the 볼 것 eye sits outside and names itself.
  const words = agent ? [agent.mark === "look" && agent.look ? null : markWords(t, agent), recordWords(t, agent), agent.record_summary].filter(Boolean).join(" · ") : null;
  return (
    // The button names the agent as the plain head does, then what a press
    // does. The pointer opens nothing here: the turn card opens from the
    // turn on the second row only, and the record shows the whole title.
    <button
      type="button"
      // Two columns, the marks and the title: the title's column gives up its width down to nothing, the marks' never, so a narrow head truncates the title rather than drawing the marks over the chips after it.
      className="grid grid-flow-col grid-cols-[auto_minmax(0,auto)] items-center gap-sm rounded-sm px-xxs -mx-xxs outline-none hover:bg-accent hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring"
      aria-label={[title, product, words, t("record.recordHint")].filter(Boolean).join(", ")}
      onMouseDown={(event) => event.preventDefault()}
      onClick={() => actions.togglePaneRecord(session, paneId)}
      data-pane-record={session.session_id}
    >
      {children}
    </button>
  );
}

/**
 * The pane's PR mark after its title, as the 태스크 row of the same agent
 * draws it (B21, B22): the core's list of its session and every descendant,
 * live or ended, so the operator sees a child's pull request from the pane
 * that delegated it, after the child is gone too.
 */
export function PanePrChip({ paneId, actions }: { paneId: string; actions: Actions }) {
  const agents = usePaneAgents();
  const agent = agentsByPane(agents).get(paneId);
  const pulls = agent ? rowPulls(agent) : [];
  if (!agent || pulls.length === 0) return null;
  // The pane names no project; the PR's URL finds the one that lists it.
  return <AgentPrMark agent={agent} pulls={pulls} side="bottom" onOpen={(pull) => actions.openSessionPullRequest({ workspace_id: null, url: pull.url, number: pull.number, reference: pull.reference }, { pane: paneId })} onExternal={(pull) => actions.openLink(pull.url, true)} />;
}

/** How many direct children the children button draws a mark for beside the count. */
const CHILD_MARKS = 1;

/**
 * The children button, at the row's left edge or, while off, on the head: the
 * one chip for everything working under the pane's agent (docs/UI_BEHAVIOR.md,
 * Subagents). Its face holds the tree, the first direct child's status mark in
 * tree order and how many direct children there are, then, after a dot, the
 * subagent mark and how many subagents the agent runs inside its session, and
 * the chevron; its hint and name spell out every state count. A child of
 * unknown state draws no mark, and with a device away the face keeps the last
 * total, since no mark can claim current work. Only a child that asks colours
 * its border: a subagent has nothing to ask the operator.
 */
function PaneTreeButton({ paneId, parent, children, agents, actions, connection }: { paneId: string; parent: AgentRow; children: PaneChildren | null; agents: AgentRow[]; actions: Actions; connection: string | null }) {
  const { t } = useInterfaceTranslation();
  const count = children?.children.length ?? 0;
  const subagents = parent.subagents ?? 0;
  const label = [
    count > 0 ? t("agentSessions.tree.children", { count }) : null,
    ...(connection ? [connection] : (children?.parts ?? []).map((part) => t(part.label, { count: part.count }))),
    subagents > 0 ? t("agents.subagents.working", { count: subagents }) : null,
  ].filter(Boolean).join(" · ");
  // A device that is away keeps its raised count off the button, while the
  // tree still opens on the raised branches that remain reachable.
  const raised = connection ? 0 : children?.raised ?? 0;
  const marked = connection || !children ? [] : children.children.filter((child) => child.mark !== "unknown").slice(0, CHILD_MARKS);
  return <AgentTreePopover
    parent={children?.parent ?? parent}
    actions={actions}
    agents={agents}
    raised={(children?.raised ?? 0) > 0}
    onOpenChild={(id, name) => actions.followRelation(paneId, id, name)}
    onTask={() => actions.revealTask(paneId)}
    returnFocus={() => document.querySelector<HTMLButtonElement>(`[data-pane-tree="${paneId}"]`)?.focus()}
    triggerLabel={label}
    trigger={<button type="button" aria-label={label} data-pane-tree={paneId} data-pane-tree-subagents={subagents || undefined} className={cn("flex h-(--size-sidebar-line-detail) shrink-0 items-center gap-xxs rounded-xs border bg-background px-xs text-micro text-subtle-foreground outline-none hover:fill-hovered focus-visible:ring-1 focus-visible:ring-ring data-[state=open]:bg-secondary", raised > 0 ? "border-warning/60" : "border-border")}>
      <TreeChipFace
        mark={marked.length > 0 ? marked.map((child) => <StatusMark key={child.pane_id} mark={child.mark} human={child.human_turn !== undefined} className={markTone(child)} data-pane-tree-mark={child.pane_id} />) : null}
        count={count}
        subagents={subagents}
        icon="size-(--size-icon-sm)"
      />
    </button>}
  />;
}
