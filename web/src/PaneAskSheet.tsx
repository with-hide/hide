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
import { answersOf, openQuestion, writeAnswer, type AnswersOwner, type PaneAnswers } from "./paneAnswers";
import { bandText, bandWord, type PaneQuestions } from "./paneAsk";
import type { Asker, PaneAsks } from "./PaneAskRow";
import { remoteTargetOfPane } from "./remote";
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
 * takes the words as its answer and goes to the next, `보내기` types every answer into the session as one message.
 * Folding it keeps what was written (`paneAnswers.ts`). `writing` is a press having opened it, which puts the keyboard
 * in the field.
 */
export function AskSheet({ paneId, agent, asks, actions, writing, onPutAway, onClose, example }: { paneId: string; agent: AgentRow | undefined; asks: PaneAsks; actions: Actions; writing: boolean; onPutAway: (ask: AskLine) => void; onClose: () => void; example?: SheetExample }) {
  const { t } = useInterfaceTranslation();
  const { band, laid, hold, asker, human, open } = asks;
  const record = agent ? sessionOfAgent(agent) : null;
  const root = useRef<HTMLDivElement>(null);
  const kept = useUiStore((state) => answersOf(state.paneAnswers, paneId, asks.session));
  const held: Partial<PaneAnswers> & Pick<PaneAnswers, "drafts" | "current"> | null = example?.held ?? kept;
  const owner: AnswersOwner | null = asks.session === null || example ? null : { pane: paneId, session: asks.session, device: remoteTargetOfPane(useShellStore.getState().rest, paneId) };
  const change = (next: typeof writeAnswer | typeof openQuestion, ...rest: unknown[]) => {
    if (owner) useUiStore.setState((state) => ({ paneAnswers: (next as (...all: unknown[]) => typeof state.paneAnswers)(state.paneAnswers, owner, ...rest) }));
  };
  const draftOf = (id: string) => held?.drafts.find((draft) => draft.id === id);
  // One question asks for no list to walk: it stands open, and its field holds `보내기`.
  const step = band !== null && !laid;
  const single = open.length === 1;
  const current = single ? open[0]!.id : open.some((ask) => ask.id === held?.current) ? held!.current! : null;
  const answered = (id: string) => !single && id !== current && draftOf(id)?.done === true;
  const ready = open.filter((ask) => (single ? Boolean(draftOf(ask.id)?.words.trim()) : answered(ask.id)));
  const sending = held?.sending !== undefined;

  // Where the keyboard goes once the next drawing stands: the open question's field, or `보내기` when all are answered.
  const wanted = useRef<"field" | "send" | null>(null);
  const holds = useRef(false);
  const goTo = (id: string | null) => {
    change(openQuestion, id);
    wanted.current = id === null ? "send" : "field";
  };
  const firstUnanswered = (but?: string) => open.find((ask) => ask.id !== but && !draftOf(ask.id)?.done)?.id ?? null;
  useLayoutEffect(() => {
    if (!single && current === null) change(openQuestion, firstUnanswered());
  }, []);
  // The one question is the open one, so a second that joins it moves nothing.
  const only = single ? current : null;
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

  const answer = (ask: AskLine, words: string) => {
    if (words.trim() === "") return;
    if (single) {
      change(writeAnswer, ask.id, words);
      wanted.current = "send";
      return;
    }
    change(writeAnswer, ask.id, words, true);
    goTo(firstUnanswered(ask.id));
  };
  const send = () => {
    if (!owner || ready.length === 0 || sending || held?.uncertain) return;
    const text = sessionAnswers(ready.map((ask) => ({ question: ask.text, words: draftOf(ask.id)!.words.trim() })), t("desk.asks.answered"));
    actions.sendPaneAnswers(owner, ready.map((ask) => ask.id), text);
  };
  const toTerminal = () => {
    onClose();
    actions.goToPaneTerminal(paneId);
  };
  const putAway = (ask: AskLine) => {
    const next = firstUnanswered(ask.id);
    onPutAway(ask);
    if (ask.id === current) goTo(next);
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
      onBlur={(event) => { if (event.relatedTarget instanceof Node && !root.current?.contains(event.relatedTarget)) holds.current = false; }}
      data-pane-ask-sheet-body="true"
    >
      <div className="flex h-(--size-pane-header) items-center justify-between gap-sm">
        <h3 className="font-medium text-open-ask tabular-nums">{open.length > 1 ? t("openAsks.count", { count: open.length }) : single ? t("agentSessions.verb.answer") : asks.lead}</h3>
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
        {hold.lines.map((ask) => {
          if (hold.isAway(ask.id)) {
            return <SheetLine key={ask.id} away className="text-muted-foreground" end={<BringBack onBack={() => hold.bringBack(ask.id)} />} data-pane-ask-line={ask.id}><p className={cn(WORDS, "line-through")}>{ask.text}</p></SheetLine>;
          }
          const draft = draftOf(ask.id);
          if (ask.id === current) {
            return <OpenQuestion key={ask.id} paneId={paneId} agent={agent} ask={ask} words={draft?.words ?? ""} actions={actions} onWrite={(words) => change(writeAnswer, ask.id, words)} onAnswer={(words) => answer(ask, words)} onAway={() => putAway(ask)} onTalk={onClose} example={example} send={single ? sendButton(t("desk.queue.send")) : null} />;
          }
          if (answered(ask.id)) {
            return (
              <SheetLine key={ask.id} className="text-muted-foreground" end={<Word onPress={() => goTo(ask.id)} className="text-muted-foreground" data-pane-answer-mend="true">{t("openAsks.mend")}</Word>} data-pane-ask-line={ask.id}>
                <p className={WORDS}>{ask.text}</p>
                <p className={cn(WORDS, "font-medium text-foreground")} data-pane-answer-words="true">{draft!.words}</p>
              </SheetLine>
            );
          }
          return (
            <SheetLine key={ask.id} className="text-muted-foreground" press={<RowOverlayButton aria-label={ask.text} onMouseDown={(event) => event.preventDefault()} onClick={() => goTo(ask.id)} data-pane-answer-pick="true" />} end={<AskEnd at={ask.at_unix_ms} onAway={() => putAway(ask)} />} data-pane-ask-line={ask.id}>
              <p className={WORDS}>{ask.text}</p>
            </SheetLine>
          );
        })}
      </ul>
      {single && !note && !step ? null : (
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

const WORDS = "min-w-0 whitespace-pre-wrap [overflow-wrap:anywhere]";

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
function OpenQuestion({ paneId, agent, ask, words, actions, onWrite, onAnswer, onAway, onTalk, example, send }: {
  paneId: string;
  agent: AgentRow | undefined;
  ask: AskLine;
  words: string;
  actions: Actions;
  onWrite: (words: string) => void;
  /** Enter or `알아서 해 줘` took the words as the answer. */
  onAnswer: (words: string) => void;
  onAway: () => void;
  onTalk: () => void;
  example?: SheetExample;
  /** `보내기` beside the field, when this is the one question. */
  send: ReactNode;
}) {
  const { t } = useInterfaceTranslation();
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
        {ask.operator_only ? null : <Button variant="outline" size="lg" className="bg-transparent px-md text-subtle-foreground" onMouseDown={(event) => event.preventDefault()} onClick={() => onAnswer(t("openAsks.leaveWords"))} data-pane-answer-leave="true">{t("openAsks.leave")}</Button>}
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
    return shown?.pane_id === paneId && shown.ask === ask.id && shown.phase === "ready" ? shown.text : null;
  });
  const [message, setMessage] = useState<string | null>(example?.messages[ask.id] ?? read);
  const [whole, setWhole] = useState(example?.whole === true);
  useEffect(() => {
    if (!example) actions.readAskContext(paneId, ask.id);
  }, [paneId, ask.id]);
  useEffect(() => {
    if (read !== null) setMessage(read);
  }, [read]);
  const why = message === null ? null : whyAsked(message, ask);
  const talks = agent?.thread_capability === "ready" && Boolean(agent.thread_identity);
  if (!why && !talks) return null;
  const { asks } = why ?? {};
  return (
    <div className="mt-xs min-w-0 border-l-2 border-border pl-sm text-body text-muted-foreground" data-pane-ask-why="true">
      {why ? <div className="flex min-w-0 flex-col gap-sm">{whole && why.before === null ? renderMarkdown(message!) : <>
        {whole ? renderMarkdown(why.before!) : why.lead ? <p className={cn(WORDS, "line-clamp-4")}>{why.lead}</p> : null}
        <p className={WORDS} data-pane-ask-why-words="true">
          {asks ? <>{why.words.slice(0, asks.from)}<mark className="bg-transparent text-open-ask">{why.words.slice(asks.from, asks.to)}</mark>{why.words.slice(asks.to)}</> : why.words}
        </p>
        {whole ? renderMarkdown(why.after!) : null}
      </>}</div> : null}
      <div className="mt-xs flex gap-lg">
        {why && saysMore(why) ? <Word onPress={() => setWhole(!whole)} data-pane-ask-whole={whole ? "true" : "false"}>{t(whole ? "openAsks.less" : "paneTurn.whole")}</Word> : null}
        {talks ? <Word onPress={() => { onTalk(); actions.showAskInConversation(paneId, ask.id); }} data-pane-ask-talk="true">{t("openAsks.talk")} ↗</Word> : null}
      </div>
    </div>
  );
}

/** Answers sent while the agent worked: how many wait for its rest, `취소`, which gives them back to the sheet, and the way on for a line that stopped. */
export function AnswersWaiting({ paneId, asks, actions, onTakeBack }: { paneId: string; asks: Pick<PaneQuestions, "waiting" | "session">; actions: Actions; onTakeBack: () => void }) {
  const { t } = useInterfaceTranslation();
  const count = asks.waiting.reduce((sum, { answers }) => sum + answers.length, 0);
  if (count === 0) return null;
  const paused = asks.waiting.some((line) => line.paused);
  return (
    <span className="pointer-events-auto ml-auto flex shrink-0 items-center gap-sm text-caption text-muted-foreground" data-pane-answers-waiting={count} data-paused={paused || undefined}>
      <span className="whitespace-nowrap tabular-nums">{t(paused ? "openAsks.paused" : "openAsks.waiting", { count })}</span>
      {paused ? <Word onPress={() => actions.inputQueue(paneId, "resume")} data-pane-answers-resume="true">{t("desk.queue.resume")}</Word> : null}
      <Word onPress={() => { onTakeBack(); actions.takeBackPaneAnswers(paneId, asks.session, asks.waiting); }} data-pane-answers-cancel="true">{t("common.cancel")}</Word>
    </span>
  );
}
