import type { TFunction } from "i18next";
import { useEffect, useLayoutEffect, useState, type ReactNode } from "react";
import type { Actions } from "./actions";
import { agentProductName } from "./agentAdapters";
import { AgentTreePopover } from "./components/agent-tree-popover";
import { HumanTurnDone } from "./components/human-turn";
import { HumanTurnCopy } from "./components/human-turn-copy";
import { useAwayAsks, type AskLine } from "./components/open-asks";
import { Button } from "./components/ui/button";
import { RowOverlayButton } from "./components/ui/row-button";
import { TOAST_INFO_MS } from "./components/ui/toast";
import { Hint } from "./components/ui/tooltip";
import { usePaneTurnRowMode } from "./drawnDisplay";
import { useInterfaceTranslation } from "./i18n/client";
import { cn } from "./lib/utils";
import { relationPending } from "./lineage";
import { agentsByPane, allAgents } from "./paneAgents";
import { answersOf } from "./paneAnswers";
import { answerWaits, bandHumanTurn, bandText, bandWord, laidAsk, ownQuestion, unfinished, usePaneQuestions, useTakenBack } from "./paneAsk";
import { AnswersWaiting, AskEnd, AskSheet, BringBack, OpenAsker, useBandUnreachable } from "./PaneAskSheet";
import { ContinueElsewhere, useLimitWords } from "./PaneContinue";
import { PaneLayer, PaneTurnCard, requestWords, usePaneLayer, type TurnCardTrigger } from "./PaneTurnCard";
import { askingSession } from "./sessionWork";
import type { AgentRow, PaneBand, PaneHeader } from "./snapshot";
import { useShellStore } from "./store";
import { restoreFocus } from "./terminals";
import { useUiStore } from "./ui";

/** Who a raised ask comes from: the agent's title, how it stands to this pane, and where it is. */
export type Asker = { name: string; relation: string; place: string };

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
 * questions wait when several do. A question whose answer waits for the agent's rest is asked no more.
 */
function usePaneAsks(paneId: string, band: PaneBand | null, actions: Actions) {
  const { t } = useInterfaceTranslation();
  const agents = usePaneRows();
  const self = agents.get(paneId);
  const { asks: kept, waiting, session: asking } = usePaneQuestions(paneId);
  // The session that asked left the pane, closed or cleared, while answers to it were being written: they are its own
  // still, for when it is opened again, and the sheet that held them says so rather than vanish with them.
  const [asked, setAsked] = useState(asking);
  if (asking !== null && asking !== asked) setAsked(asking);
  const written = useUiStore((state) => Boolean(answersOf(state.paneAnswers, asked)?.drafts.some((draft) => draft.words.trim() !== "")));
  const closed = asking === null && asked !== null && self?.session_id !== asked && written;
  // With its last question settled the session asks nothing, and what became of a send is still its own.
  const owner = asking ?? (closed || self?.session_id === asked ? asked : null);
  const book = useUiStore((state) => state.paneAnswers);
  const returned = book.flatMap((one) => (one.pane === paneId ? (one.returned ?? []).map((answer, at) => ({ ...answer, session: one.session, at })) : []));
  const session = self ? askingSession(self) : null;
  const hold = useAwayAsks(kept, (ids, status) => { if (session) ids.forEach((id) => actions.setMissedStatus(session, id, status)); });
  const laid = laidAsk(kept, band, !self?.turn || self.turn.phase === "asking");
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
    /** How many questions wait, the pane's own that is not one Hide keeps, a person's turn, among them; an approval is none. */
    questions,
    /** Answers to others of them that wait for the agent's rest. */
    waiting,
    /** The session that asks, whose answers the sheet keeps; one that left the pane with answers unsent, or has nothing left to ask, still is. */
    session: owner,
    closed,
    /** Answers taken back out of the waiting line whose question waits no more. */
    returned,
    /** Whether the sheet's answers are on their way into the session. */
    sending: useUiStore((state) => answersOf(state.paneAnswers, owner)?.sending !== undefined),
    /** The last send was refused with no question left here: the sheet that sent it says so before it goes. */
    refused: useUiStore((state) => open.length === 0 && answersOf(state.paneAnswers, owner)?.refused !== undefined),
    /** The pane's own ask that is settled in the terminal, with nothing the sheet could take an answer to. */
    inTerminal: own !== null && !own.raised && !laid && open.length === 0 && waiting.length === 0,
  };
}

export type PaneAsks = ReturnType<typeof usePaneAsks>;

function usePaneRows(): ReadonlyMap<string, AgentRow> {
  return agentsByPane(useShellStore((state) => allAgents(state.agents, state.rest?.status?.remote)));
}

/** The head's own ground, which the row stands on so the two read as one. */
export type AskRowGround = "bg-card" | "bg-background";

/**
 * A pane's second row while it asks the operator (docs/ui-behavior/agent-panes.md): `확인할 것 2`, the question and how
 * long it waits, on the head's own ground from the row's left edge, where a turn's words start too, so the title and
 * what it asks read as one head. The question colour is on its word alone, the question itself in the text colour, and
 * it stays as bright until it is answered or put away: Hide knows the pane was picked since, never that the question
 * was read. The request it answers stands in the sheet, or on a line of its own over it in the two-line mode. The
 * whole row is the sheet's one trigger, `답하기` at its end saying so, and its own controls keep their press; one the
 * terminal alone can settle, the pane's own approval, block or screen question, leads there instead. `×` puts a kept question away, and with none
 * left the row says it struck through with `되돌리기` for as long as a notice stands. `onKept` tells the head the row
 * still has that to say, or its sheet still stands open, once the turn asks nothing. `startsOpen` is `확인할 것 N` on a
 * turn's row having been pressed, whose place this row takes while the sheet is open.
 */
export function PaneAskRow({ paneId, header, band: asked, actions, chips, ground, startsOpen = false, onKept }: { paneId: string; header: PaneHeader | undefined; /** What the pane asks, none while its turn asks nothing. */ band: PaneBand | null; actions: Actions; /** The way back to the thread and the children button. */ chips: { thread: ReactNode; tree: ReactNode }; ground: AskRowGround; startsOpen?: boolean; onKept: (kept: boolean) => void }) {
  const { t } = useInterfaceTranslation();
  const asks = usePaneAsks(paneId, asked, actions);
  const { band, laid, hold } = asks;
  const layer = usePaneLayer({ writes: restoreFocus, startsOpen });
  const agent = usePaneRows().get(paneId);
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
  const kept = (away.length > 0 && (undo !== null || layer.open)) || (layer.open && (asks.open.length > 0 || asks.sending || asks.refused || asks.closed || asks.returned.length > 0));
  useLayoutEffect(() => onKept(kept), [kept, onKept]);
  const takeBack = useTakenBack(() => { if (!layer.trigger.pinned) layer.trigger.onToggle(); });

  const next = band ? null : asks.open[0] ?? null;
  const gone = band || next ? null : undo ?? away.at(-1) ?? null;
  // The pane's own stop at its account's usage limit, which another account can take over.
  const limited = band?.kind === "blocked" && !band.raised ? agent : undefined;
  const limitWords = useLimitWords(limited);
  const text = band ? (limitWords ?? (laid && !band.subject ? laid.text : bandText(t, band))) : (next ?? gone)?.text ?? "";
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
  const held = chips.thread || chips.tree ? <span className="-mr-xs flex shrink-0 items-center gap-xs">{chips.thread}{chips.tree}</span> : null;
  return (
    <div className={cn("group/ask relative flex min-w-0 flex-col border-b border-hairline px-sm text-caption", ground)} data-pane-header-band={band?.kind ?? "answer"} data-pane-turn-row-mode={twoLines ? "two_lines" : "one_line"}>
      <PaneLayer
        layer={layer}
        cover
        anchorClassName="absolute inset-0"
        className={ground}
        trigger={asks.inTerminal
          ? <RowOverlayButton aria-label={named} className="rounded-none" onMouseDown={(event) => event.preventDefault()} onClick={() => actions.goToPaneTerminal(paneId)} data-pane-ask-open={paneId} />
          : <RowOverlayButton aria-label={named} aria-expanded={layer.open} className="rounded-none" onMouseDown={(event) => event.preventDefault()} onClick={layer.trigger.onToggle} onFocus={layer.trigger.onFocus} onBlur={layer.trigger.onBlur} onKeyDown={layer.trigger.onKeyDown} data-pane-ask-open={paneId} />}
        data-pane-ask-sheet={paneId}
      >
        {asks.inTerminal ? null : <AskSheet paneId={paneId} agent={agent} asks={asks} actions={actions} writing={layer.trigger.pinned} onPutAway={putAway} onClose={layer.dismiss} />}
      </PaneLayer>
      {request ? (
        <div className={ROW} data-pane-turn-part="request">
          {held}
          <span className="min-w-0 truncate text-muted-foreground" data-pane-turn-request-text="true">{request}</span>
        </div>
      ) : null}
      <div className={ROW} data-pane-turn-part="answer">
        {request ? null : held}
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
        <AnswersWaiting paneId={paneId} waiting={asks.waiting} actions={actions} onTakeBack={takeBack} />
        {gone ? <BringBack onBack={() => { hold.bringBack(gone.id); setUndo(null); }} />
          : <AskEnd at={band ? band.since_unix_ms : next?.at_unix_ms ?? null} onAway={folds ? () => putAway(folds) : null} />}
        {!gone && (band ? laid : next) ? <span aria-hidden="true" className="shrink-0 text-subtle-foreground group-hover/ask:text-foreground" data-pane-ask-answer="true">{t("desk.asks.answer")}</span> : null}
        {band ? <OpenAsker paneId={paneId} band={band} actions={actions} /> : null}
        <ContinueElsewhere agent={limited} actions={actions} />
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
 * What a pane asks, on its head while the View menu turns the turn row off: `확인할 것 2`, which opens the same sheet the
 * row does, so a question is never hidden by the mode, while the agent works too. The pane's own ask leads it, one the
 * terminal alone can settle going there. Work left (`일 남음`) is no ask and opens the turn card, in the text colour. A
 * raised descendant's ask stays on the children button's warning border, whose tree opens on it. Answers that wait for
 * the agent's rest stand here too, with `취소`.
 */
export function PaneAskMark({ paneId, header, actions }: { paneId: string; header: PaneHeader | undefined; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const mode = usePaneTurnRowMode();
  const [kept, setKept] = useState<boolean | "press">(false);
  const questions = usePaneQuestions(paneId);
  // Answers taken back open their sheet anew: a mark already drawn gives way to one that starts open.
  const [opens, setOpens] = useState(0);
  const takeBack = useTakenBack(() => { setOpens((now) => now + 1); setKept("press"); });
  if (mode !== "off") return null;
  const band = header?.band ?? null;
  const left = band && unfinished(band) ? band : null;
  const own = band && !band.raised && !left && !answerWaits(band, questions.waiting) ? band : null;
  const word = left ? bandWord(t, left) : "";
  return <>
    {left ? <PaneTurnCard paneId={paneId} actions={actions} trigger={(state) => <AskMark paneId={paneId} state={state} word={word} label={left.reason ? `${word}: ${left.reason}` : word} className="text-foreground hover:text-foreground" />} /> : null}
    {kept || own || questions.asks.length > 0 ? <HeadAsk key={opens} paneId={paneId} band={own} actions={actions} startsOpen={kept === "press"} onKept={setKept} /> : null}
    <AnswersWaiting paneId={paneId} waiting={questions.waiting} actions={actions} onTakeBack={takeBack} />
  </>;
}

/** `onKept` holds the mark while its open sheet still offers `되돌리기` for what it asked, or is sending. */
function HeadAsk({ paneId, band, actions, startsOpen, onKept }: { paneId: string; band: PaneBand | null; actions: Actions; startsOpen: boolean; onKept: (kept: boolean) => void }) {
  const { t } = useInterfaceTranslation();
  const asks = usePaneAsks(paneId, band, actions);
  const agent = usePaneRows().get(paneId);
  const layer = usePaneLayer({ writes: restoreFocus, startsOpen });
  const kept = layer.open && (asks.sending || asks.refused || asks.closed || asks.returned.length > 0 || asks.hold.lines.some((ask) => asks.hold.isAway(ask.id)));
  useLayoutEffect(() => onKept(kept), [kept, onKept]);
  const limited = asks.band?.kind === "blocked" && !asks.band.raised ? agent : undefined;
  const limitWords = useLimitWords(limited);
  const text = asks.band ? limitWords ?? bandText(t, asks.band) : asks.open[0]?.text;
  const state = asks.inTerminal ? { ...layer.trigger, open: false, onToggle: () => actions.goToPaneTerminal(paneId), onFocus: () => {} } : layer.trigger;
  return <>
    <PaneLayer layer={layer} trigger={<AskMark paneId={paneId} state={state} word={asks.lead} label={text ? `${asks.lead}: ${text}` : asks.lead} className="text-open-ask hover:text-open-ask" />} data-pane-ask-sheet={paneId}>
      {asks.inTerminal ? null : <AskSheet paneId={paneId} agent={agent} asks={asks} actions={actions} writing={layer.trigger.pinned} onPutAway={asks.hold.putAway} onClose={layer.dismiss} />}
    </PaneLayer>
    <ContinueElsewhere agent={limited} actions={actions} />
  </>;
}

function AskMark({ paneId, state, word, label, className }: { paneId: string; state: TurnCardTrigger; word: string; label: string; className: string }) {
  return <Button variant="text" size="inline" className={cn("shrink-0 text-caption font-semibold whitespace-nowrap tabular-nums", className)} aria-label={label} aria-expanded={state.open} data-state={state.open ? "open" : "closed"} data-pane-ask-mark={paneId} onMouseDown={(event) => event.preventDefault()} onClick={state.onToggle} onFocus={state.onFocus} onBlur={state.onBlur} onKeyDown={state.onKeyDown}>{word}</Button>;
}
