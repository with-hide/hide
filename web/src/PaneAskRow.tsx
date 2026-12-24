import type { TFunction } from "i18next";
import { XIcon } from "lucide-react";
import { useEffect, useLayoutEffect, useState, type ReactNode } from "react";
import type { Actions } from "./actions";
import { agentProductName } from "./agentAdapters";
import { AgentTreePopover } from "./components/agent-tree-popover";
import { Elapsed } from "./components/elapsed";
import { HumanTurnDone } from "./components/human-turn";
import { HumanTurnCopy } from "./components/human-turn-copy";
import { useAwayAsks, type AskLine } from "./components/open-asks";
import { Button } from "./components/ui/button";
import { RowOverlayButton } from "./components/ui/row-button";
import { TOAST_INFO_MS } from "./components/ui/toast";
import { Hint } from "./components/ui/tooltip";
import { useUnreachable } from "./deviceReach";
import { usePaneTurnRowMode } from "./drawnDisplay";
import { useInterfaceTranslation } from "./i18n/client";
import { cn } from "./lib/utils";
import { relationPending } from "./lineage";
import { agentsByPane, allAgents } from "./paneAgents";
import { bandHumanTurn, bandText, bandWord, laidAsk, ownQuestion, unfinished, useOpenAsks } from "./paneAsk";
import { PaneLayer, PaneTurnCard, requestWords, usePaneLayer, type TurnCardTrigger } from "./PaneTurnCard";
import { askingSession, sessionOfAgent } from "./sessionWork";
import type { AgentRow, PaneBand, PaneHeader } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

/** Who a raised ask comes from: the agent's title, how it stands to this pane, and where it is. */
type Asker = { name: string; relation: string; place: string };

function askerOf(t: TFunction<"translation">, band: PaneBand | null, agents: ReadonlyMap<string, AgentRow>): Asker | null {
  const raised = band?.raised;
  if (!band || !raised) return null;
  // A draft is raised by the child whose letter waits behind it, and opens the parent that holds the input.
  const origin = raised.verb === "draft" ? agents.get(raised.raised_pane_id) : null;
  const name = raised.origin_title ?? (raised.verb === "draft" ? origin?.identity_label : raised.title);
  if (!name) return null;
  const depth = raised.path.length + (raised.verb === "draft" ? 1 : 0);
  const minutes = band.since_unix_ms == null ? null : Math.max(0, Math.floor((Date.now() - band.since_unix_ms) / 60_000));
  // The path from the root already ends with the agent named; the wait is its verb's (B5).
  const place = [
    raised.verb === "draft" ? origin && agentProductName(origin.agent_kind) : agentProductName(raised.agent_kind),
    (raised.verb === "draft" ? [...raised.path, name] : raised.path).join(" › "),
    [raised.verb === "draft" ? origin?.checkout_label : raised.checkout, minutes === null ? null : t("agentSessions.waited", { minutes, verb: t(`agentSessions.verb.${raised.verb}`) })].filter(Boolean).join(" · "),
  ].filter(Boolean).join("\n");
  return { name, relation: t(depth > 2 ? "panes.children.descendant" : "panes.children.direct"), place };
}

/**
 * What a pane asks the operator, as its row and its sheet both read it: the band's own ask, the questions the session
 * keeps (`open_asks`) with the ones put away here held in their place, and the word that leads them, with how many
 * questions wait when several do.
 */
function usePaneAsks(paneId: string, band: PaneBand | null, actions: Actions) {
  const { t } = useInterfaceTranslation();
  const agents = usePaneRows();
  const self = agents.get(paneId);
  const kept = useOpenAsks(paneId);
  const session = self ? askingSession(self) : null;
  const hold = useAwayAsks(kept, (ids, status) => { if (session) ids.forEach((id) => actions.setMissedStatus(session, id, status)); });
  const laid = laidAsk(kept, band);
  // The band's question leaves the row on the press, before the core lifts it.
  const own = band && !(laid && hold.isAway(laid.id)) ? band : null;
  const open = hold.lines.filter((ask) => !hold.isAway(ask.id));
  const questions = open.length + (ownQuestion(own) && !laid ? 1 : 0);
  const word = questions > 1 ? t("openAsks.count", { count: questions }) : t("agentSessions.verb.answer");
  const others = open.length > 0 ? t("openAsks.count", { count: open.length }) : null;
  return {
    band: own,
    laid,
    open,
    hold,
    asker: askerOf(t, own, agents),
    human: own ? bandHumanTurn(own, self) : null,
    /** `확인할 것 2`, or the word of an ask that is no question of the pane's own. */
    lead: own && !ownQuestion(own) ? bandWord(t, own) : word,
    /** The kept questions behind an ask that is not one of them. */
    behind: own && !ownQuestion(own) ? others : null,
  };
}

type PaneAsks = ReturnType<typeof usePaneAsks>;

function usePaneRows(): ReadonlyMap<string, AgentRow> {
  return agentsByPane(useShellStore((state) => allAgents(state.agents, state.rest?.status?.remote)));
}

/** The time a line was asked, and `×` in its place under the pointer, on focus, or beside it where nothing hovers. */
function AskEnd({ at, onAway }: { at: number | null; onAway: (() => void) | null }) {
  const { t } = useInterfaceTranslation();
  return (
    <span className="relative flex min-w-[calc(var(--size-icon-sm)+2*var(--spacing-xxs))] shrink-0 items-center justify-end gap-xs text-micro text-muted-foreground">
      <Elapsed since={at} className={cn("tabular-nums", onAway && "group-hover/ask:opacity-0 group-has-[[data-pane-ask-away]:focus-visible]/ask:opacity-0 hoverless:opacity-100")} />
      {onAway ? (
        <span className="pointer-events-auto absolute right-0 flex opacity-0 group-hover/ask:opacity-100 has-focus-visible:opacity-100 hoverless:static hoverless:opacity-100">
          <Hint label={t("desk.checks.dismiss")}>
            <Button variant="row-action" size="icon-xs" aria-label={t("desk.checks.dismiss")} onMouseDown={(event) => event.preventDefault()} onClick={onAway} data-pane-ask-away="true"><XIcon aria-hidden="true" /></Button>
          </Hint>
        </span>
      ) : null}
    </span>
  );
}

function BringBack({ onBack }: { onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  return <Button variant="text" size="inline" className="pointer-events-auto shrink-0 text-caption" onMouseDown={(event) => event.preventDefault()} onClick={onBack} data-pane-ask-undo="true">{t("backlog.panel.undo")}</Button>;
}

/** `열기` on a raised ask: it goes to the descendant that asks, or the parent whose input holds the draft. */
function OpenAsker({ paneId, band, actions }: { paneId: string; band: PaneBand; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const relation = useUiStore((state) => state.relation);
  const unreachable = useBandUnreachable(band);
  if (!band.action) return null;
  const { pane_id, label } = band.action;
  const pending = relationPending(relation, paneId, pane_id);
  return <Button variant="text" size="inline" className="pointer-events-auto shrink-0 text-caption" disabled={unreachable !== null || pending} aria-busy={pending} onClick={() => actions.followRelation(paneId, pane_id, label)} data-pane-band-open={paneId}>{t("common.open")}</Button>;
}

/** Why the band's pane cannot be reached: a raised ask names the device its pane is on; any other band's pane is looked up in the rows. */
function useBandUnreachable(band: PaneBand | null): string | null {
  return useUnreachable(band?.raised ? { device: band.raised.open_device_id ?? null } : band?.action ? { pane: band.action.pane_id } : null);
}

/**
 * The head's columns before its title, held empty, so the words under it start where the title does: the grip's place,
 * the status mark and the logo (`PaneView`, `PaneHeadBar`). `children`, the row's own chips, stand in that room and
 * push the words only when they need more. A head below the tight breakpoint has no room to line up in.
 */
function TitleColumn({ grip, children }: { grip: boolean; children?: ReactNode }) {
  return (
    <span className="grid shrink-0 items-center justify-items-start">
      <span aria-hidden="true" className="invisible col-start-1 row-start-1 flex gap-sm pane-head-tight:hidden">
        {grip ? <span className="-mx-xxs w-(--size-icon-sm)" /> : null}
        <span className="w-(--size-agent-mark)" />
        <span className="w-(--size-agent-badge-compact)" />
      </span>
      {children ? <span className="col-start-1 row-start-1 -mr-xs flex items-center gap-xs">{children}</span> : null}
    </span>
  );
}

/** Where the row stands: on the head's own ground, so the two read as one, lined up under the head's title. */
export type AskRowPlace = { ground: "bg-card" | "bg-background"; grip: boolean };

/**
 * A pane's second row while it asks the operator (docs/ui-behavior/agent-panes.md): `확인할 것 2`, the question and how
 * long it waits, on the head's own ground from under its title, so the title and what it asks read as one head. The
 * question colour is on its word alone, the question itself in the text colour, and it stays as bright until it is
 * answered or put away: Hide knows the pane was picked since, never that the question was read. The request it
 * answers stands in the sheet, or on a line of its own over it in the two-line mode. The whole row is the sheet's one
 * trigger; its own controls keep their press. `×` puts a kept question away, and with none left the row says it struck
 * through with `되돌리기` for as long as a notice stands. `onKept` tells the head the row still has that to say once
 * nothing is asked.
 */
export function PaneAskRow({ paneId, header, actions, chips, place, onKept }: { paneId: string; header: PaneHeader | undefined; actions: Actions; /** The way back to the thread and the children button. */ chips: { thread: ReactNode; tree: ReactNode }; place: AskRowPlace; onKept: (kept: boolean) => void }) {
  const { t } = useInterfaceTranslation();
  const asks = usePaneAsks(paneId, header?.band ?? null, actions);
  const { band, laid, hold } = asks;
  const layer = usePaneLayer();
  const twoLines = usePaneTurnRowMode() === "two_lines";
  const relation = useUiStore((state) => state.relation);
  const unreachable = useBandUnreachable(band);
  // The question put away last, said struck through until its time is up.
  const [undo, setUndo] = useState<AskLine | null>(null);
  useEffect(() => {
    if (undo === null) return;
    const timer = window.setTimeout(() => setUndo(null), TOAST_INFO_MS);
    return () => window.clearTimeout(timer);
  }, [undo]);
  const away = hold.lines.filter((ask) => hold.isAway(ask.id));
  const kept = away.length > 0 && (undo !== null || layer.open);
  useLayoutEffect(() => onKept(kept), [kept, onKept]);

  const next = band ? null : asks.open[0] ?? null;
  const gone = band || next ? null : undo ?? away.at(-1) ?? null;
  const text = band ? bandText(t, band) : (next ?? gone)?.text ?? "";
  const folds = band ? laid : next;
  const putAway = (ask: AskLine) => {
    hold.putAway(ask);
    setUndo(ask);
  };
  const opening = band?.action && relationPending(relation, paneId, band.action.pane_id) ? t("panes.relation.opening", { name: band.action.label }) : null;
  const words = opening ?? text;
  const minutes = band?.since_unix_ms == null ? null : Math.max(0, Math.floor((Date.now() - band.since_unix_ms) / 60_000));
  const { asker, human } = asks;
  const named = [asks.lead, asker && `${asker.name} (${asker.relation})`, text].filter(Boolean).join(": ");
  const more = chips.tree === null && band ? <MoreAsks paneId={paneId} count={band.more} actions={actions} /> : null;
  const request = twoLines && header?.request ? requestWords(t, header.request) : null;
  const held = chips.thread || chips.tree ? <>{chips.thread}{chips.tree}</> : null;
  return (
    <div className={cn("group/ask relative flex min-w-0 flex-col border-b border-hairline px-sm text-caption", place.ground)} data-pane-header-band={band?.kind ?? "answer"} data-pane-turn-row-mode={twoLines ? "two_lines" : "one_line"}>
      <PaneLayer
        layer={layer}
        cover
        anchorClassName="absolute inset-0"
        className={cn("@container/pane", place.ground)}
        trigger={<RowOverlayButton aria-label={named} aria-expanded={layer.open} className="rounded-none" onMouseDown={(event) => event.preventDefault()} onClick={layer.trigger.onToggle} onFocus={layer.trigger.onFocus} onBlur={layer.trigger.onBlur} onKeyDown={layer.trigger.onKeyDown} data-pane-ask-open={paneId} />}
        data-pane-ask-sheet={paneId}
      >
        <AskSheet paneId={paneId} header={header} asks={asks} actions={actions} grip={place.grip} onPutAway={putAway} onClose={layer.close} />
      </PaneLayer>
      {request ? (
        <div className={ROW} data-pane-turn-part="request">
          <TitleColumn grip={place.grip}>{held}</TitleColumn>
          <span className="min-w-0 truncate text-muted-foreground" data-pane-turn-request-text="true">{request}</span>
        </div>
      ) : null}
      <div className={ROW} data-pane-turn-part="answer">
        <TitleColumn grip={place.grip}>{request ? null : held}</TitleColumn>
        <span className={cn("shrink-0 font-medium whitespace-nowrap tabular-nums", gone ? "text-muted-foreground" : "text-open-ask")} data-pane-ask-lead="true">{asks.lead}</span>
        {asker ? <Hint label={`${asker.name} (${asker.relation})\n${asker.place}`}><span className="pointer-events-auto max-w-1/3 min-w-0 shrink truncate text-subtle-foreground" data-pane-band-who={band?.raised?.raised_pane_id}>{asker.name}</span></Hint> : null}
        <span className="group/turn flex min-w-0 flex-1 items-center gap-xs">
          <Hint label={words}><span className={cn("min-w-0 truncate text-body", gone ? "text-muted-foreground line-through" : "font-medium text-foreground", human && !opening && "pointer-events-auto cursor-text select-text")} role={opening ? "status" : undefined} data-pane-ask-text="true" data-human-turn-place={human && !opening ? human.id : undefined} data-pane-band-navigation={opening ? "pending" : undefined}>{words}</span></Hint>
          {human && !opening ? <HumanTurnCopy turn={human} copy={actions.copyText} /> : null}
          {asks.behind ? <span className="shrink-0 text-open-ask tabular-nums" data-pane-ask-behind="true">· {asks.behind}</span> : null}
        </span>
        {unreachable && !opening ? <span className="max-w-1/4 min-w-0 shrink truncate text-muted-foreground" title={unreachable} data-pane-band-unreachable="true">{unreachable}</span> : null}
        {band?.raised?.unreceived_by && minutes !== null ? <span className="max-w-1/4 min-w-0 shrink truncate text-muted-foreground" data-pane-band-unreceived="true">{t("agentSessions.unreceived", { name: band.raised.unreceived_by, minutes })}</span> : null}
        {more}
        {gone ? <BringBack onBack={() => { hold.bringBack(gone.id); setUndo(null); }} />
          : <AskEnd at={band ? band.since_unix_ms : next?.at_unix_ms ?? null} onAway={folds ? () => putAway(folds) : null} />}
        {band ? <OpenAsker paneId={paneId} band={band} actions={actions} /> : null}
        {human ? <span className="pointer-events-auto flex shrink-0"><HumanTurnDone turn={human} actions={actions} variant="outline" reason={unreachable === null} /></span> : null}
      </div>
    </div>
  );
}

/** A line of the row over its trigger: the words let a press through to it, and each control takes its own back. */
const ROW = "pointer-events-none relative flex h-(--size-pane-header) min-w-0 items-center gap-sm [&_button]:pointer-events-auto";

/** `외 N건` where the pane has no children button to open the tree the other raised asks stand in. */
function MoreAsks({ paneId, count, actions }: { paneId: string; count: number; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const agents = useShellStore((state) => allAgents(state.agents, state.rest?.status?.remote));
  const self = agentsByPane(agents).get(paneId);
  if (count === 0 || !self) return null;
  return <AgentTreePopover
    parent={self}
    actions={actions}
    agents={agents}
    raised
    onOpenChild={(id) => actions.openSessionBeside(paneId, id)}
    onTask={() => actions.revealTask(paneId)}
    returnFocus={() => document.querySelector<HTMLButtonElement>(`[data-pane-band-more="${paneId}"]`)?.focus()}
    triggerLabel={t("agentSessions.moreAsks", { count })}
    trigger={<Button variant="text-link" size="inline" data-pane-band-more={paneId} className="shrink-0 text-micro text-muted-foreground">{t("agentSessions.moreAsks", { count })}</Button>}
  />;
}

/**
 * What the row opens into, over itself at the pane's width: every question whole, the band's ask first when it is none
 * of the kept ones, each with when it was asked and `×`, the ones put away struck through in their place with
 * `되돌리기`, then the request they answer and the way to the session record, which holds the turns, the answer and the
 * letters. The answer is typed in the pane under it, so it holds no field and no choice of its own.
 */
function AskSheet({ paneId, header, asks, actions, grip, onPutAway, onClose }: { paneId: string; header: PaneHeader | undefined; asks: PaneAsks; actions: Actions; /** The head's grip column, or null where the sheet stands under no title. */ grip: boolean | null; onPutAway: (ask: AskLine) => void; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const agent = usePaneRows().get(paneId);
  const session = agent ? sessionOfAgent(agent) : null;
  const { band, laid, hold, asker, human } = asks;
  const request = header?.request ? requestWords(t, header.request) : null;
  const mine = agent?.request?.request?.sender.kind === "operator";
  return (
    <div className="flex min-w-0 gap-sm px-sm text-caption break-keep" data-pane-ask-sheet-body="true">
      {grip === null ? null : <TitleColumn grip={grip} />}
      <div className="min-w-0 flex-1">
        <div className="flex h-(--size-pane-header) items-center justify-between gap-sm">
          <h3 className="font-medium text-open-ask tabular-nums">{asks.lead}</h3>
          <Button variant="text" size="inline" className="text-caption" onMouseDown={(event) => event.preventDefault()} onClick={onClose} data-pane-ask-fold="true">{t("paneTurn.fold")}</Button>
        </div>
        <ul className="divide-y divide-hairline">
          {band && !laid ? (
            <SheetLine text={bandText(t, band)} asker={asker} end={<>
              <AskEnd at={band.since_unix_ms} onAway={null} />
              <OpenAsker paneId={paneId} band={band} actions={actions} />
              {human ? <HumanTurnDone turn={human} actions={actions} variant="outline" /> : null}
            </>} data-pane-ask-line="band" />
          ) : null}
          {hold.lines.map((ask) => {
            const away = hold.isAway(ask.id);
            return <SheetLine key={ask.id} text={ask.text} away={away} end={away ? <BringBack onBack={() => hold.bringBack(ask.id)} /> : <AskEnd at={ask.at_unix_ms} onAway={() => onPutAway(ask)} />} data-pane-ask-line={ask.id} />;
          })}
        </ul>
        {request || session ? (
          <div className="flex min-w-0 items-baseline gap-sm border-t border-hairline py-sm text-muted-foreground">
            {request ? <>
              <span className="shrink-0">{t(mine ? "paneTurn.mine" : "paneTurn.request")}</span>
              <Hint label={request}><span className="min-w-0 truncate text-subtle-foreground" data-pane-ask-request="true">{request}</span></Hint>
            </> : null}
            {session ? <Button variant="text" size="inline" className="ml-auto shrink-0 text-caption" onClick={() => { onClose(); actions.openSessionRecord(session); }} data-pane-ask-record="true">{t("sessionWork.openRecord")}</Button> : null}
          </div>
        ) : null}
      </div>
    </div>
  );
}

function SheetLine({ text, asker = null, away = false, end, ...data }: { text: string; asker?: Asker | null; away?: boolean; end: ReactNode; "data-pane-ask-line": string }) {
  return (
    <li className="group/ask flex min-w-0 items-start gap-md py-sm" data-away={away || undefined} {...data}>
      <div className="min-w-0 flex-1">
        {asker ? <p className="truncate text-muted-foreground" title={asker.place}>{asker.name} ({asker.relation})</p> : null}
        <p className={cn("text-subhead whitespace-pre-wrap [overflow-wrap:anywhere]", away ? "text-muted-foreground line-through" : "text-foreground")}>{text}</p>
      </div>
      <span className="flex h-[1lh] shrink-0 items-center gap-sm text-subhead">{end}</span>
    </li>
  );
}

/**
 * The pane's own ask on its head while the View menu turns the turn row off: its word, `확인할 것 2`, which opens the same
 * sheet the row does, so a question is never hidden by the mode. Work left (`일 남음`) is no ask and opens the turn card,
 * in the text colour. A raised descendant's ask stays on the children button's warning border, whose tree opens on it.
 */
export function PaneAskMark({ paneId, header, actions }: { paneId: string; header: PaneHeader | undefined; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const mode = usePaneTurnRowMode();
  const [kept, setKept] = useState(false);
  const band = header?.band ?? null;
  if (mode !== "off") return null;
  if (kept || (band && !band.raised && !unfinished(band))) return <HeadAsk paneId={paneId} header={header} actions={actions} onKept={setKept} />;
  if (!band || band.raised) return null;
  const word = bandWord(t, band);
  return <PaneTurnCard paneId={paneId} actions={actions} trigger={(state) => <AskMark paneId={paneId} state={state} word={word} label={band.reason ? `${word}: ${band.reason}` : word} className="text-foreground hover:text-foreground" />} />;
}

/** `onKept` holds the mark while its open sheet still offers `되돌리기` for what it asked. */
function HeadAsk({ paneId, header, actions, onKept }: { paneId: string; header: PaneHeader | undefined; actions: Actions; onKept: (kept: boolean) => void }) {
  const { t } = useInterfaceTranslation();
  const asks = usePaneAsks(paneId, header?.band ?? null, actions);
  const layer = usePaneLayer();
  const kept = layer.open && asks.hold.lines.some((ask) => asks.hold.isAway(ask.id));
  useLayoutEffect(() => onKept(kept), [kept, onKept]);
  const text = asks.band ? bandText(t, asks.band) : asks.open[0]?.text;
  return (
    <PaneLayer layer={layer} trigger={<AskMark paneId={paneId} state={layer.trigger} word={asks.lead} label={text ? `${asks.lead}: ${text}` : asks.lead} className="text-open-ask hover:text-open-ask" />} data-pane-ask-sheet={paneId}>
      <AskSheet paneId={paneId} header={header} asks={asks} actions={actions} grip={null} onPutAway={asks.hold.putAway} onClose={layer.close} />
    </PaneLayer>
  );
}

function AskMark({ paneId, state, word, label, className }: { paneId: string; state: TurnCardTrigger; word: string; label: string; className: string }) {
  return <Button variant="text" size="inline" className={cn("shrink-0 text-caption font-semibold whitespace-nowrap tabular-nums", className)} aria-label={label} aria-expanded={state.open} data-state={state.open ? "open" : "closed"} data-pane-ask-mark={paneId} onMouseDown={(event) => event.preventDefault()} onClick={state.onToggle} onFocus={state.onFocus} onBlur={state.onBlur} onKeyDown={state.onKeyDown}>{word}</Button>;
}
