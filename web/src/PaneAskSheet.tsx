import type { TFunction } from "i18next";
import { XIcon } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import type { Actions } from "./actions";
import { Elapsed } from "./components/elapsed";
import { HumanTurnDone } from "./components/human-turn";
import type { AskLine } from "./components/open-asks";
import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { RowOverlayButton } from "./components/ui/row-button";
import { Hint } from "./components/ui/tooltip";
import { sessionAnswers } from "./deskQuote";
import { useUnreachable } from "./deviceReach";
import { useInterfaceTranslation } from "./i18n/client";
import { inputRefusal } from "./inputRefusal";
import { composingKey } from "./keys";
import { cn } from "./lib/utils";
import { relationPending } from "./lineage";
import { renderMarkdown } from "./mobile/markdown";
import { answersOf, openQuestion, questionKey, settledRead, terminalAnswered, writeAnswer, type AnswerDraft, type AnswersOwner, type PaneAnswers, type WaitingAnswers } from "./paneAnswers";
import { agentsByPane, allAgents } from "./paneAgents";
import { bandText, bandWord } from "./paneAsk";
import type { Asker, PaneAsks } from "./PaneAskRow";
import { sessionOfAgent } from "./sessionWork";
import type { AgentRow, PaneBand } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { saysMore, whyAsked } from "./whyAsked";

/** The time a line was asked, and `×` in its place under the pointer, on focus, or beside it where nothing hovers. */
export function AskEnd({ at, onAway }: { at: number | null; onAway: (() => void) | null }) {
  return (
    <span className="relative flex min-w-[calc(var(--size-icon-sm)+2*var(--spacing-xxs))] shrink-0 items-center justify-end gap-xs text-micro text-muted-foreground">
      <Elapsed since={at} className={cn("tabular-nums", onAway && "group-hover/ask:opacity-0 group-has-[[data-pane-ask-away]:focus-visible]/ask:opacity-0 hoverless:opacity-100")} />
      {onAway ? (
        <span className="pointer-events-auto absolute right-0 flex opacity-0 group-hover/ask:opacity-100 has-focus-visible:opacity-100 hoverless:static hoverless:opacity-100">
          <PutAway onAway={onAway} />
        </span>
      ) : null}
    </span>
  );
}

function PutAway({ onAway }: { onAway: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <Hint label={t("desk.checks.dismiss")}>
      <Button variant="row-action" size="icon-xs" aria-label={t("desk.checks.dismiss")} onMouseDown={(event) => event.preventDefault()} onClick={onAway} data-pane-ask-away="true"><XIcon aria-hidden="true" /></Button>
    </Hint>
  );
}

export function BringBack({ onBack }: { onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  return <Word onPress={onBack} data-pane-ask-undo="true">{t("backlog.panel.undo")}</Word>;
}

/** An action in words on a line; its press leaves the keyboard where it is, and what the press opens takes it. */
function Word({ onPress, className, children, ...data }: { onPress: () => void; className?: string; children: ReactNode } & { [data: `data-${string}`]: string | undefined }) {
  return <Button variant="text" size="inline" className={cn("pointer-events-auto shrink-0 text-caption", className)} onMouseDown={(event) => event.preventDefault()} onClick={onPress} {...data}>{children}</Button>;
}

/** `열기` on a raised ask: it goes to the descendant that asks, or the parent whose input holds the draft. */
export function OpenAsker({ paneId, band, actions }: { paneId: string; band: PaneBand; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const relation = useUiStore((state) => state.relation);
  const unreachable = useBandUnreachable(band);
  if (!band.action) return null;
  const { pane_id, label } = band.action;
  const pending = relationPending(relation, paneId, pane_id);
  return <Button variant="text" size="inline" className="pointer-events-auto shrink-0 text-caption" disabled={unreachable !== null || pending} aria-busy={pending} onClick={() => actions.followRelation(paneId, pane_id, label)} data-pane-band-open={paneId}>{t("common.open")}</Button>;
}

/** Why the band's pane cannot be reached: a raised ask names the device its pane is on; any other band's pane is looked up in the rows. */
export function useBandUnreachable(band: PaneBand | null): string | null {
  return useUnreachable(band?.raised ? { device: band.raised.open_device_id ?? null } : band?.action ? { pane: band.action.pane_id } : null);
}

/** A sheet drawn with invented answers, for the gallery and the update window: it reads and writes no pane's. */
export type SheetExample = { held: Pick<PaneAnswers, "drafts" | "current" | "refused" | "uncertain">; /** The message each question was asked in, by its id. */ messages: Readonly<Record<string, string>>; /** Why it was asked is shown whole. */ whole?: boolean };

const asked = (ask: AskLine) => ({ id: questionKey(ask), question: ask.text });

/** The refusals said in the sheet's own words, and whether they are settled in the terminal. */
function refusalNote(t: TFunction<"translation">, held: Partial<PaneAnswers> | null, band: PaneBand | null): { words: string; terminal: string | null } | null {
  if (held?.uncertain) return { words: inputRefusal("uncertain", t), terminal: t("openAsks.toTerminal") };
  switch (held?.refused) {
    case undefined: return null;
    case "terminal_holds": return { words: t("openAsks.refused.typed"), terminal: t("desk.leftover.terminal") };
    case "agent_asking": return { words: t(band?.kind === "approval" && !band.raised ? "openAsks.refused.approval" : "openAsks.refused.asking"), terminal: t("openAsks.toTerminal") };
    case "asks_settled": return { words: t("openAsks.refused.settled"), terminal: null };
    case "in_flight": return { words: t("openAsks.refused.inFlight"), terminal: null };
    default: return { words: inputRefusal(held!.refused!, t), terminal: null };
  }
}

/**
 * What the row opens into, over itself at the pane's width (docs/ui-behavior/pane-asks.md). What the kept questions do
 * not hold, an approval, a block, a question on the agent's own screen or a child's, stands first with its own control
 * and no field. Under it one question stands open with why it was asked and a field, and the others are lines: Enter
 * takes the words as its answer and goes to the next, `보내기` types every answer into the session as one message, the
 * words still in the open field among them: what the operator sees written is what goes.
 * Folding it keeps what was written (`paneAnswers.ts`). `writing` is a press having opened it, which puts the keyboard
 * in the field.
 */
export function AskSheet({ paneId, agent, asks, actions, writing, onPutAway, onClose, example }: { paneId: string; agent: AgentRow | undefined; asks: PaneAsks; actions: Actions; writing: boolean; onPutAway: (ask: AskLine) => void; onClose: () => void; example?: SheetExample }) {
  const { t } = useInterfaceTranslation();
  const { band, laid, hold, asker, human, open } = asks;
  const record = agent ? sessionOfAgent(agent) : null;
  const root = useRef<HTMLDivElement>(null);
  const kept = useUiStore((state) => answersOf(state.paneAnswers, asks.session));
  const held: Partial<PaneAnswers> & Pick<PaneAnswers, "drafts" | "current"> | null = example?.held ?? kept;
  const owner: AnswersOwner | null = asks.session === null || example ? null : { pane: paneId, session: asks.session };
  const change = (next: typeof writeAnswer | typeof openQuestion | typeof terminalAnswered | typeof settledRead, ...rest: unknown[]) => {
    if (owner) useUiStore.setState((state) => ({ paneAnswers: (next as (...all: unknown[]) => typeof state.paneAnswers)(state.paneAnswers, owner, ...rest) }));
  };
  const draftOf = (ask: AskLine) => held?.drafts.find((draft) => draft.id === questionKey(ask));
  // One question asks for no list to walk: it stands open, and its field holds `보내기`.
  const step = band !== null && !laid;
  const single = open.length === 1;
  const current = (single ? open[0] : open.find((ask) => questionKey(ask) === held?.current)) ?? null;
  const answered = (ask: AskLine) => ask !== current && draftOf(ask)?.done === true;
  const ready = open.filter((ask) => Boolean(draftOf(ask)?.words.trim()));
  const sending = held?.sending !== undefined;

  // Where the keyboard goes once the next drawing stands: the open question's field, or `보내기` when all are answered.
  const wanted = useRef<"field" | "send" | null>(null);
  const holds = useRef(false);
  const goTo = (ask: AskLine | null) => {
    change(openQuestion, ask && questionKey(ask));
    wanted.current = ask === null ? "send" : "field";
  };
  const firstUnanswered = (but?: AskLine) => open.find((ask) => ask !== but && !draftOf(ask)?.done) ?? null;
  useLayoutEffect(() => {
    const first = firstUnanswered();
    if (!single && current === null && open.length > 0) change(openQuestion, first && questionKey(first));
  }, []);
  // That a question was answered already is read here and is nothing to act on, so it goes with the sheet.
  useEffect(() => () => change(settledRead), [asks.session]);
  // `먼저 답해 주세요` stands as long as what the terminal asks does.
  const terminalAsks = step && !band.raised;
  useEffect(() => (terminalAsks ? () => change(terminalAnswered) : undefined), [terminalAsks]);
  // The one question is the open one, so a second that joins it moves nothing.
  const only = single && current ? questionKey(current) : null;
  useLayoutEffect(() => {
    if (only !== null && held?.current !== only) change(openQuestion, only);
  }, [only]);
  // The sheet is placed a moment after it is first drawn, so its first focus moves nothing on the page.
  const placed = useRef(false);
  const focusPart = (part: "field" | "send") => {
    const find = (name: string) => root.current?.querySelector<HTMLElement>(`[data-pane-answer-${name}]:not(:disabled)`) ?? null;
    const target = part === "field" ? find("field") ?? find("send") : find("send") ?? find("field");
    if (!target) return;
    target.focus({ preventScroll: true });
    if (placed.current) target.scrollIntoView({ block: "nearest" });
    placed.current = true;
    if (target instanceof HTMLInputElement) target.setSelectionRange(target.value.length, target.value.length);
  };
  useEffect(() => {
    const part = wanted.current;
    wanted.current = null;
    if (part) focusPart(part);
    // The question being answered was settled elsewhere and took its field with it: the keys stay here, not in the
    // next question's field and not in the terminal.
    else if (holds.current && document.activeElement === document.body) root.current?.focus({ preventScroll: true });
  });

  // After the effect above, which would spend `wanted` before the question it opens is drawn.
  useEffect(() => {
    if (!writing) return;
    if (single || current !== null) focusPart("field");
    else if (open.length > 0) goTo(firstUnanswered());
  }, [writing]);

  // The pane took the answers: the sheet goes, and the keyboard with it to where it was.
  const wasSending = useRef(false);
  useEffect(() => {
    if (wasSending.current && !sending && !held?.refused && !held?.uncertain) onClose();
    wasSending.current = sending;
  }, [sending]);

  const answer = (ask: AskLine, words: string, typed?: string) => {
    if (words.trim() === "") return;
    // One question has nothing to collect: Enter sends it. `알아서 해 줘` (`typed`) still waits, to be undone in place.
    if (single && typed === undefined) return send();
    change(writeAnswer, asked(ask), words, !single, typed);
    if (single) wanted.current = "send";
    else goTo(firstUnanswered(ask));
  };
  const composing = useRef(false);
  const send = () => {
    if (!owner || ready.length === 0 || sending || held?.uncertain) return;
    // An input method still building a letter gives it to the field first, so what goes is what was written, once.
    const field = document.activeElement;
    if (composing.current && field instanceof HTMLElement) {
      field.blur();
      field.focus({ preventScroll: true });
    }
    const written = answersOf(useUiStore.getState().paneAnswers, owner.session)?.drafts ?? [];
    const answers = open.flatMap((ask) => {
      const words = written.find((draft) => draft.id === questionKey(ask))?.words.trim();
      return words ? [{ id: questionKey(ask), question: ask.text, words }] : [];
    });
    if (answers.length > 0) actions.sendPaneAnswers(owner, answers.map(({ id }) => id), sessionAnswers(answers, t("desk.asks.answered")));
  };
  const toTerminal = () => {
    onClose();
    actions.goToPaneTerminal(paneId);
  };
  const putAway = (ask: AskLine) => {
    const next = firstUnanswered(ask);
    onPutAway(ask);
    if (ask === current) goTo(next);
  };
  const sendButton = (words: string) => (
    // Enter held down from the last field must not send what it only answered.
    <Button variant="strong" size={single ? "lg" : "default"} disabled={ready.length === 0} aria-busy={sending} onKeyDown={(event) => { if (event.key === "Enter" && event.repeat) event.preventDefault(); }} onMouseDown={(event) => event.preventDefault()} onClick={send} data-pane-answer-send="true">{words}</Button>
  );
  const note = refusalNote(t, held, band);
  const left = open.length - ready.length;
  return (
    <div
      ref={root}
      tabIndex={-1}
      className="min-w-0 px-sm text-caption break-keep outline-none"
      onFocus={() => { holds.current = true; }}
      onCompositionStart={() => { composing.current = true; }}
      onCompositionEnd={() => { composing.current = false; }}
      onBlur={(event) => { if (event.relatedTarget instanceof Node && !root.current?.contains(event.relatedTarget)) holds.current = false; }}
      data-pane-ask-sheet-body="true"
    >
      <div className="flex h-(--size-pane-header) items-center justify-between gap-sm">
        <h3 className="font-medium text-open-ask tabular-nums">{asks.questions > 1 ? t("openAsks.count", { count: asks.questions }) : single || asks.closed ? t("agentSessions.verb.answer") : asks.lead}</h3>
        <Word onPress={onClose} className="text-muted-foreground" data-pane-ask-fold="true">{t("paneTurn.fold")}</Word>
      </div>
      <ul className="divide-y divide-hairline border-t border-hairline">
        {step ? (
          <SheetLine className="text-foreground" end={<>
            <AskEnd at={band.since_unix_ms} onAway={null} />
            <OpenAsker paneId={paneId} band={band} actions={actions} />
            {!band.raised && !human ? <Word onPress={toTerminal} data-pane-ask-terminal="true">{t("openAsks.toTerminal")}</Word> : null}
            {human ? <HumanTurnDone turn={human} actions={actions} variant="outline" /> : null}
          </>} data-pane-ask-line="band">
            <AskerLine asker={asker} />
            <p className={WORDS}>{open.length > 0 && !human ? <span className="mr-sm text-open-ask">{bandWord(t, band)}</span> : null}{bandText(t, band)}</p>
          </SheetLine>
        ) : null}
        {asks.waiting.map((line) => (
          <SheetLine key={`waiting-${line.line}`} className="text-muted-foreground" end={<AnswersWaiting paneId={paneId} waiting={[line]} actions={actions} onTakeBack={() => {}} />} data-pane-ask-line="waiting">
            <AnswerLines answers={line.answers} />
          </SheetLine>
        ))}
        {asks.closed ? <SheetLine className="text-muted-foreground" end={null} data-pane-ask-line="closed"><AnswerLines answers={held?.drafts ?? []} /></SheetLine> : null}
        {asks.returned.map(({ question, words, session, at }) => (
          <SheetLine key={`returned-${session}-${at}`} className="text-muted-foreground" end={<PutAway onAway={() => actions.dropReturnedAnswer(session, at)} />} data-pane-ask-line="returned">
            <AnswerLines answers={[{ question, words }]} />
            <p className="text-caption">{t("openAsks.returned")}</p>
          </SheetLine>
        ))}
        {hold.lines.map((ask) => {
          if (hold.isAway(ask.id)) {
            return <SheetLine key={ask.id} away className="text-muted-foreground" end={<BringBack onBack={() => hold.bringBack(ask.id)} />} data-pane-ask-line={ask.id}><p className={cn(WORDS, "line-through")}>{ask.text}</p></SheetLine>;
          }
          const draft = draftOf(ask);
          if (ask === current) {
            return <OpenQuestion key={questionKey(ask)} paneId={paneId} agent={agent} ask={ask} draft={draft} actions={actions} onWrite={(words) => change(writeAnswer, asked(ask), words)} onAnswer={(words, typed) => answer(ask, words, typed)} onAway={() => putAway(ask)} onTalk={onClose} example={example} send={single ? sendButton(t("desk.queue.send")) : null} />;
          }
          if (answered(ask)) {
            return (
              <SheetLine key={ask.id} className="text-muted-foreground" end={<Word onPress={() => goTo(ask)} className="text-muted-foreground" data-pane-answer-mend="true">{t("openAsks.mend")}</Word>} data-pane-ask-line={ask.id}>
                <p className={WORDS}>{ask.text}</p>
                <p className={cn(WORDS, "font-medium text-foreground")} data-pane-answer-words="true">{draft!.words}</p>
              </SheetLine>
            );
          }
          return (
            <SheetLine key={ask.id} className="text-muted-foreground" press={<RowOverlayButton aria-label={ask.text} onMouseDown={(event) => event.preventDefault()} onClick={() => goTo(ask)} data-pane-answer-pick="true" />} end={<AskEnd at={ask.at_unix_ms} onAway={() => putAway(ask)} />} data-pane-ask-line={ask.id}>
              <p className={WORDS}>{ask.text}</p>
            </SheetLine>
          );
        })}
      </ul>
      {asks.closed ? <p role="status" className="border-t border-hairline py-sm text-open-ask" data-pane-answer-closed="true">{t("openAsks.closed")}</p> : (single && !note && !step) || (open.length === 0 && !step && asks.returned.length > 0) ? null : (
        <div className="flex min-w-0 flex-wrap items-center gap-x-md gap-y-xs border-t border-hairline py-sm text-muted-foreground">
          {record && !single ? <Word onPress={() => { onClose(); actions.openSessionRecord(record); }} className="text-muted-foreground" data-pane-ask-record="true">{t("sessionWork.openRecord")}</Word> : null}
          {open.length > 1 ? <span className="ml-auto flex items-center gap-md">
            {left > 0 ? <span className="tabular-nums" data-pane-answer-left="true">{t("openAsks.left", { count: left })}</span> : null}
            {sendButton(ready.length > 0 ? t("openAsks.send", { count: ready.length }) : t("desk.queue.send"))}
          </span> : null}
          {note ? <p role="alert" className="flex w-full min-w-0 flex-wrap items-baseline gap-x-sm text-open-ask" data-pane-answer-note={held?.uncertain ? "uncertain" : held?.refused}>
            <span className="min-w-0">{note.words}</span>
            {note.terminal ? <Word onPress={toTerminal} className="text-foreground" data-pane-answer-terminal="true">{note.terminal}</Word> : null}
          </p> : null}
        </div>
      )}
    </div>
  );
}

/** Whether the pane can turn to its conversation. */
const talks = (agent: AgentRow | undefined) => agent?.thread_capability === "ready" && Boolean(agent.thread_identity);

const WORDS = "min-w-0 whitespace-pre-wrap [overflow-wrap:anywhere]";

/** Answers with the questions they answer, for the ones no field holds now. */
function AnswerLines({ answers }: { answers: readonly { question: string; words: string }[] }) {
  return <div className="flex min-w-0 flex-col gap-xs">{answers.map(({ question, words }) => (
    <div key={question} className="min-w-0">
      <p className={WORDS}>{question}</p>
      <p className={cn(WORDS, "font-medium text-foreground")} data-pane-answer-words="true">{words}</p>
    </div>
  ))}</div>;
}

function AskerLine({ asker }: { asker: Asker | null }) {
  return asker ? <p className="truncate text-muted-foreground" title={asker.place}>{asker.name} ({asker.relation})</p> : null;
}

/** A question in one line of the sheet; `press` lies behind its words, and each control takes its own press back. */
function SheetLine({ away = false, className, press = null, end, children, ...data }: { away?: boolean; className?: string; press?: ReactNode; end: ReactNode; children: ReactNode; "data-pane-ask-line": string }) {
  return (
    <li className="group/ask relative min-w-0" data-away={away || undefined} {...data}>
      {press}
      <div className={cn("relative flex min-w-0 items-start gap-md py-sm text-body", press !== null && "pointer-events-none [&_button]:pointer-events-auto", className)}>
        <div className="min-w-0 flex-1">{children}</div>
        <span className="flex h-[1lh] shrink-0 items-center gap-sm">{end}</span>
      </div>
    </li>
  );
}

/** The question that stands open: its words, why it was asked, and the field its answer is written in. */
function OpenQuestion({ paneId, agent, ask, draft, actions, onWrite, onAnswer, onAway, onTalk, example, send }: {
  paneId: string;
  agent: AgentRow | undefined;
  ask: AskLine;
  draft: AnswerDraft | undefined;
  actions: Actions;
  onWrite: (words: string) => void;
  /** Enter or `알아서 해 줘` took the words as the answer; `typed` is what the second one put them in the place of. */
  onAnswer: (words: string, typed?: string) => void;
  onAway: () => void;
  onTalk: () => void;
  example?: SheetExample;
  /** `보내기` beside the field, when this is the one question. */
  send: ReactNode;
}) {
  const { t } = useInterfaceTranslation();
  const words = draft?.words ?? "";
  const typed = draft?.typed;
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    // The Enter that ends an input method's composition only commits it.
    if (event.key !== "Enter" || composingKey(event)) return;
    event.preventDefault();
    if (!event.repeat) onAnswer(words);
  };
  return (
    <li className="min-w-0 py-md" data-pane-ask-line={ask.id} data-pane-ask-current="true">
      <div className="flex min-w-0 items-start gap-md">
        <p className={cn(WORDS, "flex-1 text-subhead font-medium text-foreground")}>{ask.text}</p>
        <span className="flex h-[1lh] shrink-0 items-center text-subhead"><PutAway onAway={onAway} /></span>
      </div>
      <Why paneId={paneId} agent={agent} ask={ask} actions={actions} onTalk={onTalk} example={example} />
      <div className="mt-sm flex min-w-0 flex-wrap gap-sm">
        <Input
          className="h-(--size-control-lg) min-w-[calc(var(--size-control-lg)*5)] flex-1 basis-0 focus-visible:border-open-ask focus-visible:ring-open-ask"
          value={words}
          placeholder={t("openAsks.write")}
          aria-label={`${t("openAsks.write")}: ${ask.text}`}
          autoComplete="off"
          onChange={(event) => onWrite(event.target.value)}
          onKeyDown={onKeyDown}
          data-pane-answer-field="true"
        />
        {ask.operator_only ? null : <Button variant="outline" size="lg" className="bg-transparent px-md text-subtle-foreground" onMouseDown={(event) => event.preventDefault()} onClick={() => (typed ? onWrite(typed) : onAnswer(t("openAsks.leaveWords"), words.trim() === "" ? undefined : words))} data-pane-answer-leave={typed ? "undo" : "true"}>{t(typed ? "backlog.panel.undo" : "openAsks.leave")}</Button>}
        {send}
      </div>
    </li>
  );
}

/**
 * Why a question was asked, in the agent's own words: the paragraph that holds its sentence, with the sentence in the
 * question's colour, and the whole message on `전체 보기`. One that cannot be read leaves the lines out; the answer
 * needs none of them. The core reads one message at a time for every window, so what came is kept here.
 */
function Why({ paneId, agent, ask, actions, onTalk, example }: { paneId: string; agent: AgentRow | undefined; ask: AskLine; actions: Actions; onTalk: () => void; example?: SheetExample }) {
  const { t } = useInterfaceTranslation();
  const read = useShellStore((state) => {
    const shown = state.rest?.turn_answer;
    return shown?.pane_id === paneId && shown.ask === ask.id && shown.phase === "ready" ? shown : null;
  });
  const [message, setMessage] = useState<{ text: string | null; quote?: string } | null>(example ? { text: example.messages[ask.id] ?? null } : read);
  const [whole, setWhole] = useState(example?.whole === true);
  useEffect(() => {
    if (!example) actions.readAskContext(paneId, ask.id);
  }, [paneId, ask.id]);
  useEffect(() => {
    if (read !== null) setMessage(read);
  }, [read]);
  const why = message?.text ? whyAsked(message.text, { text: ask.text, quote: message.quote ?? ask.quote }) : null;
  const talk = talks(agent);
  if (!why && !talk) return null;
  const { asks } = why ?? {};
  return (
    <div className="mt-xs min-w-0 border-l-2 border-border pl-sm text-body text-muted-foreground" data-pane-ask-why="true">
      {why ? <div className="flex min-w-0 flex-col gap-sm">{whole && why.before === null ? renderMarkdown(message!.text!) : <>
        {whole ? renderMarkdown(why.before!) : why.lead ? <p className={cn(WORDS, "line-clamp-4")}>{why.lead}</p> : null}
        <p className={WORDS} data-pane-ask-why-words="true">
          {asks ? <>{why.words.slice(0, asks.from)}<mark className="bg-transparent text-open-ask">{why.words.slice(asks.from, asks.to)}</mark>{why.words.slice(asks.to)}</> : why.words}
        </p>
        {whole ? renderMarkdown(why.after!) : null}
      </>}</div> : null}
      <div className="mt-xs flex gap-lg">
        {why && saysMore(why) ? <Word onPress={() => setWhole(!whole)} data-pane-ask-whole={whole ? "true" : "false"}>{t(whole ? "openAsks.less" : "paneTurn.whole")}</Word> : null}
        {talk ? <Word onPress={() => { onTalk(); actions.showAskInConversation(paneId, ask.id); }} data-pane-ask-talk="true">{t("openAsks.talk")} ↗</Word> : null}
      </div>
    </div>
  );
}

/**
 * Answers sent while the agent worked: how many wait for its rest, `취소`, which gives them back to the sheet, and the way
 * on for a line that stopped, or, when sending on would type something else that waits in the pane too, the way to the
 * conversation, where all of it stands. One on its way into the terminal can no longer be taken back, so it offers nothing; one
 * nobody knows the end of leads to the terminal, never to a second send; and one whose question was settled meanwhile
 * says why it stopped.
 */
export function AnswersWaiting({ paneId, waiting, actions, onTakeBack }: { paneId: string; waiting: readonly WaitingAnswers[]; actions: Actions; /** The request whose grant opens the sheet with them. */ onTakeBack: (request: string) => void }) {
  const { t } = useInterfaceTranslation();
  const agent = useShellStore((state) => agentsByPane(allAgents(state.agents, state.rest?.status?.remote)).get(paneId));
  const talking = useUiStore((state) => state.paneConversation?.paneId === paneId);
  const held = waiting.filter((line) => !line.typing);
  const lines = held.length > 0 ? held : waiting;
  const count = lines.reduce((sum, { answers }) => sum + answers.length, 0);
  if (count === 0) return null;
  const own = held.filter((line) => line.own);
  const state = held.length === 0 ? "typing"
    : held.some((line) => line.failure === "uncertain") ? "uncertain"
      : held.some((line) => line.failure === "asks_settled") ? "settled"
        : held.some((line) => line.over_words) ? "held"
          : held.some((line) => line.paused) ? "paused" : "waiting";
  const words = state === "settled" || state === "held" ? t(`openAsks.refused.${state === "held" ? "typed" : "settled"}`) : t(`openAsks.${state}`, { count });
  const behind = state === "paused" && !talking && !held.every((line) => line.resumes);
  return (
    <span className="pointer-events-auto ml-auto flex shrink-0 items-center gap-sm text-caption text-muted-foreground" data-pane-answers-waiting={count} data-state={state}>
      <span className="whitespace-nowrap tabular-nums">{words}</span>
      {(state === "paused" || state === "held") && held.every((line) => line.resumes) ? <Word onPress={() => actions.inputQueue(paneId, "resume")} data-pane-answers-resume="true">{t("desk.queue.resume")}</Word> : null}
      {behind && talks(agent) ? <Word onPress={() => actions.showPaneConversation(paneId)} data-pane-answers-talk="true">{t("openAsks.talk")}</Word> : null}
      {state === "uncertain" || state === "held" || (behind && !talks(agent)) ? <Word onPress={() => actions.goToPaneTerminal(paneId)} data-pane-answers-terminal="true">{t("openAsks.toTerminal")}</Word> : null}
      {own.length === 0 ? null : <Word onPress={() => { const request = actions.takeBackPaneAnswers(paneId, own); if (request !== null) onTakeBack(request); }} data-pane-answers-cancel="true">{t("common.cancel")}</Word>}
    </span>
  );
}
