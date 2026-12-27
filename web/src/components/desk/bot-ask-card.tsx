// A Hide Bot thread's question to the operator (PRD Hide Bot 2 B18, B46): its agent asks with `hide thread ask`, and
// the card stands in the thread on the ask surface the approval card stands on, until the operator answers, across
// restarts. Who asks (Hide Bot, and the session it is about, whose chip goes there), the question, the agent's choices,
// then `세션으로 가기` and `직접 답하기` as words under them. An answer, a choice's words or the operator's own, goes to
// the thread as their reply; the core gives the agent the question with it. Once answered, or replaced by the agent's
// next question, the card folds to one dim line.

import { CornerDownLeftIcon, MessageCircleQuestionIcon, RotateCwIcon, XIcon } from "lucide-react";
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { DeskSessionRef } from "../../desk";
import { DESK_ANSWER_MAX } from "../../desk";
import { useInterfaceTranslation } from "../../i18n/client";
import { composingKey } from "../../keys";
import type { AskWay } from "../../deskThreadCall";
import { deskAskItem } from "../../ownAsks";
import { firstLine } from "../conversation/rows";
import { AuthorName } from "./post-author";
import type { TalkMoreAnswer } from "./bot-talk";
import { deskSendRefusal } from "../../deskBox";
import type { DeskItem, DeskAskAnswer } from "../../snapshot";
import { Button } from "../ui/button";
import { Hint } from "../ui/tooltip";
import { Input } from "../ui/input";
import { cn } from "../../lib/utils";
import { deviceLine, lostWords } from "../../deviceBots";
import { SessionChip } from "./session-chip";
import { AskedAgo } from "./thread-asks";
import { ClockWords, ThreadClock } from "./thread-clock";

export type DeskBotAsk = Extract<DeskItem, { kind: "ask" }>;

/** The frame of a question that waits, the desktop's and the phone's: the operator's turn in the warning colour. */
export const BOT_ASK_FRAME = "flex min-w-0 flex-col border border-warning/50";

/**
 * A question once answered, or replaced by the agent's next one: one dim line, what became of it and the question, the
 * desktop's at its text size (`compact`) and the phone's at a touch screen's (`touch`). An answer from a program
 * shows its words, writer and time (`by`; PRD external-connections B11, B12; final3.html ③:
 * `답함 · "응 보내줘" · Hermes 13:14`), so the line says who answered; the operator's says the question.
 */
export function BotAskFold({ answered, over = false, question, size, by = null, ...data }: { answered: boolean; /** The question of a bot of another device: it goes with its turn as well as for its next one, so it reads as closed. */ over?: boolean; question: string; size: "compact" | "touch"; by?: DeskAskAnswer | null } & Record<`data-${string}`, string | undefined>) {
  const { t } = useInterfaceTranslation();
  return (
    <p className={cn("flex min-w-0 items-center gap-xs text-muted-foreground", size === "compact" ? "text-micro" : "text-body")} title={question} {...data}>
      <MessageCircleQuestionIcon aria-hidden="true" className={cn("shrink-0", size === "compact" ? "size-(--size-icon-sm)" : "size-(--size-icon)")} />
      <span className="shrink-0">{t(answered ? "desk.botAsk.answered" : over ? "deviceBot.ask.closed" : "desk.botAsk.replaced")}</span>
      <span aria-hidden="true">·</span>
      {by ? (
        <>
          <span className="min-w-0 truncate">“{by.text}”</span>
          <span aria-hidden="true">·</span>
          <span className="min-w-0 truncate font-medium text-subtle-foreground" data-desk-ask-answered-by={by.author?.kind === "connection" ? by.author.name : by.author?.kind}>
            <AuthorName author={by.author} chip={false} />
          </span>
          <ThreadClock at={by.at_ms} />
        </>
      ) : <span className="min-w-0 truncate">{firstLine(question)}</span>}
    </p>
  );
}

/** A question that waits with its buttons over the box (`확인할 것`): one line where it was asked, never a second card. */
export function BotAskOver({ question, size }: { question: string; size: "compact" | "touch" }) {
  const { t } = useInterfaceTranslation();
  return (
    <p className={cn("flex min-w-0 items-center gap-xs text-muted-foreground", size === "compact" ? "text-caption" : "text-body")} title={question} data-desk-item="ask" data-desk-ask-card="over">
      <MessageCircleQuestionIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-warning" />
      <span className="shrink-0 text-warning">{t("desk.ask.question")}</span>
      <span aria-hidden="true">·</span>
      <span className="min-w-0 truncate">{firstLine(question)}</span>
    </p>
  );
}

/** Show attributed answers in the folded line. A direct answer keeps the question. */
function attributedAnswer(answer: DeskAskAnswer | null): DeskAskAnswer | null {
  const author = answer?.author;
  return author?.kind === "connection" || (author?.kind === "operator" && author.from) ? answer : null;
}

/**
 * Hide's own question before a step in another app, in its parts: what it asks, what of it could not be shown (a second
 * line), and, after the first empty line, the words that go with a step hard to undo, exactly as they stand in the app
 * (`hide-core/src/runtime/desk/ask.rs`).
 */
export function askedParts(question: string): { line: string; note: string; words: string } {
  const at = question.indexOf("\n\n");
  const [line = "", ...note] = (at < 0 ? question : question.slice(0, at)).split("\n");
  return { line, note: note.join("\n"), words: at < 0 ? "" : question.slice(at + 2) };
}

/** What could not be shown of a step, and the words that go with it, whole: a long text scrolls in its own box, which says there is more until its end was reached. */
export function AskedWords({ note, words }: { note: string; words: string }) {
  const { t } = useInterfaceTranslation();
  const box = useRef<HTMLParagraphElement>(null);
  const [more, setMore] = useState(false);
  const look = () => {
    const at = box.current;
    if (at) setMore(at.scrollHeight - at.clientHeight - at.scrollTop > 1);
  };
  useLayoutEffect(look, [words]);
  return (
    <>
      {note ? <p className="text-caption break-keep text-warning" data-ask-note="true">{note}</p> : null}
      {words ? <p ref={box} tabIndex={0} onScroll={look} className="max-h-(--size-desk-composer-text-max) min-w-0 shrink overflow-y-auto overscroll-contain rounded-md border border-border bg-background px-sm py-xs text-body whitespace-pre-wrap wrap-anywhere text-foreground" data-ask-words="true">{words}</p> : null}
      {more ? <p className="text-caption text-subtle-foreground" data-ask-more="true">{t("desk.botAsk.more")}</p> : null}
    </>
  );
}

/** The phone's presses, a finger's height whatever the words. */
export const TOUCH = "min-h-(--size-touch-target)";

/**
 * What a question that waits says, the one look of `확인할 것`'s open question and of a thread's card on the phone: whose it is
 * (`name`), when it was asked and its `×` on one line, then the question, what of it could not be shown and the words that go with it.
 */
export function AskSaid({ name, at, away, question, note, words, ...said }: { name: ReactNode; at: number; away: ReactNode; question: string; note: string; words: string } & Record<`data-${string}`, string>) {
  return (
    <>
      <div className="flex min-w-0 items-center gap-xs text-caption text-muted-foreground">
        {name}
        <span className="flex-1" />
        <AskedAgo at={at} />
        {away}
      </div>
      <p className="min-w-0 whitespace-pre-wrap break-keep text-subhead text-foreground" {...said}>{question}</p>
      {note || words ? <AskedWords note={note} words={words} /> : null}
    </>
  );
}

/** One press of such a question, its words cut to the row; the first is the warning fill. */
export function AskAct({ label, first = false, touch, disabled, onPress, ...data }: { label: string; first?: boolean; touch: boolean; disabled: boolean; onPress: () => void } & Record<`data-${string}`, string | number>) {
  return <Button variant={first ? "ask" : "secondary"} size="sm" className={cn("max-w-full", touch && cn(TOUCH, "min-w-(--size-touch-target)"))} disabled={disabled} onClick={onPress} {...data}><span className="min-w-0 truncate">{label}</span></Button>;
}

/** `×` at the end of a question: put away with no answer. */
export function DismissAsk({ phone, disabled = false, onAway, ...data }: { phone: boolean; disabled?: boolean; onAway: () => void } & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  return (
    <Hint label={t("desk.checks.dismiss")}>
      <Button variant="row-action" size="icon-xs" className={cn("shrink-0", phone && "-my-sm -mr-md size-(--size-touch-target)")} aria-label={t("desk.checks.dismiss")} disabled={disabled} onClick={onAway} {...data}><XIcon aria-hidden="true" /></Button>
    </Hint>
  );
}

/**
 * The core's folds of a thread's question cards (`desk_ask_fold`, the tray's `×` too), so a card folded here stays folded
 * in every window, on the phone and after a restart: `folded` the page's folded cards (`folded_asks`), `foldable` the
 * cards the core would fold now (the thread's question or the one it holds), and `set` folds (`open` false) or opens one.
 */
export type QuestionFold = { folded: readonly number[]; foldable: readonly number[]; set: (item: number, open: boolean) => void };

const NO_ITEMS: readonly number[] = [];

/**
 * Thread `thread`'s folds as its page carries them, the desktop's and the phone's: its question folds when the page says
 * `question_folds`, and the question it holds always does, as the tray's `×` judges them; `send` dispatches
 * `desk_ask_fold` for the card's `desk:<thread>:<item>`.
 */
export function questionFoldOf(
  thread: number,
  page: { question?: { id: string } | null; question_folds?: boolean; held_question?: { id: string } | null; folded_asks?: readonly number[] },
  send: (id: string, status: "open" | "dismissed") => void,
): QuestionFold {
  const foldable = [page.question_folds ? page.question : null, page.held_question]
    .map((ask) => (ask ? deskAskItem(ask.id) : null))
    .filter((item): item is number => item !== null);
  return {
    folded: page.folded_asks ?? NO_ITEMS,
    foldable: foldable.length > 0 ? foldable : NO_ITEMS,
    set: (item, open) => send(`desk:${thread}:${item}`, open ? "open" : "dismissed"),
  };
}

/** A folded question keeps the time in its message head, with no second time on hover. */
export function questionFolded(item: DeskBotAsk, fold?: QuestionFold): boolean {
  return !item.answer && !item.replaced && item.screen === undefined && !!fold?.folded.includes(item.id);
}

/** Under a card that no answer reaches while its device is away (PRD bot-other-device). */
export function CardWaits({ device }: { device: string }) {
  const { t, i18n } = useInterfaceTranslation();
  return <p className="min-w-0 break-keep text-caption text-subtle-foreground" data-desk-card-waits={device}>{deviceLine("card", device, t, i18n.language)}</p>;
}

export function DeskBotAskCard({ item, fold, who, place = null, waits = null, talkOut = null, onAnswer, onSession, onWrite, defaultOwn, size = "compact" }: {
  item: DeskBotAsk;
  /**
   * The bot of another device that asks, or whose work Hide asks about (`item.lost`): that question says what happened to
   * its device, or with none to this Hide, and when, then offers its two answers alone (PRD bot-other-device, frame 5).
   */
  place?: { name: string; device: string } | null;
  /** The device the card waits for, which no answer reaches now: the card is dimmed and says so. */
  waits?: string | null;
  /**
   * A talk between bots used its count up and this is its question (PRD bot-to-bot-talk 4, frame 5): the head says so,
   * and `3번 더 주고받기` stands after the choices while the core offers it (`onMore`, false when refused).
   */
  talkOut?: { used: number; onMore: (() => Promise<TalkMoreAnswer>) | null } | null;
  fold?: QuestionFold;
  /** The asking bot's name, which heads the card; absent, it is Hide Bot's (PRD Hide Bot 2). */
  who?: string;
  /** Sends `text` as the thread's reply; false when the core refused it, so the card can be answered again. */
  /** `way`: a choice pressed, or the operator's own words, even when they spell a choice (B52). */
  onAnswer: (text: string, way: AskWay) => Promise<boolean>;
  /** Opens the session the question is about beside the thread; absent where the screen opens no session (the phone, B40). */
  onSession?: (paneId: string) => void;
  /** `touch` on the phone: the look and words of `확인할 것`'s open question (`AskSaid`), every press a finger's height. */
  size?: "compact" | "touch";
  /** The phone's `직접 답하기`: the box under the conversation answers the question, as it does from `확인할 것`. */
  onWrite?: () => void;
  /** Opens with `직접 답하기`'s field already holding these words, for the gallery. */
  defaultOwn?: string;
}) {
  const { t, i18n } = useInterfaceTranslation();
  const lost = item.lost ? { at: item.lost.at_unix_ms, ...lostWords(place ?? (item.bot !== undefined && who ? { name: who } : null), t, i18n.language) } : null;
  // A card with no choices opens its own field at once, without taking the box's focus.
  const [own, setOwn] = useState<string | null>(defaultOwn ?? (item.choices.length === 0 ? "" : null));
  const [pressed, setPressed] = useState(false);
  const [sending, setSending] = useState(false);
  // Why `3번 더` was not taken, said under the card's choices until the next press.
  const [moreRefused, setMoreRefused] = useState<string | null>(null);
  if (item.answer || item.replaced) {
    const answer = item.answer;
    return <BotAskFold answered={answer !== null} over={place !== null} question={lost ? lost.question : item.screen === undefined ? item.question : askedParts(item.question).line} size={size} by={attributedAnswer(answer)} data-desk-item="ask" data-desk-ask-card={answer ? "answered" : "replaced"} data-desk-ask-answer={answer ? (answer.choice === null ? "own" : String(answer.choice)) : undefined} />;
  }
  const session: DeskSessionRef | null = item.session ? { name: item.session.name, mark: null, agent_kind: null, pane_id: item.session.pane_id } : null;
  // Hide's own question takes one of its two answers; anything else is said in the thread's box.
  const offersOwn = item.screen === undefined && !lost;
  const still = sending || waits !== null;
  const go = onSession && item.session?.pane_id ? () => onSession(item.session!.pane_id) : undefined;
  const title = lost ? lost.head : who ? t("desk.botAsk.titleBy", { name: who }) : t("desk.botAsk.title");
  if (fold && questionFolded(item, fold)) {
    return (
      <Button variant="text" size="inline" className={cn("max-w-full self-start text-body", size === "touch" && TOUCH)} aria-expanded={false} data-desk-item="ask" data-desk-ask-card="folded" data-desk-ask-reopen="true" onClick={() => fold.set(item.id, true)}>
        <span className="min-w-0 truncate text-warning">{title}</span> · {t("desk.botAsk.reopen")}
      </Button>
    );
  }
  const asked = lost ? { line: lost.question, note: "", words: "" } : item.screen === undefined ? { line: item.question, note: "", words: "" } : askedParts(item.question);
  // `3번 더` (PRD bot-to-bot-talk 4): the core adds three and sends the call the count stopped; the card closes as answered.
  const onMore = talkOut?.onMore ?? null;
  const more = onMore ? () => {
    if (sending) return;
    setSending(true);
    setMoreRefused(null);
    void onMore().then((answer) => {
      if (answer.ok) return;
      setSending(false);
      setMoreRefused(deskSendRefusal(answer.code, null, t));
    });
  } : null;
  const answer = (text: string, way: AskWay) => {
    const words = text.trim();
    if (sending || !words) return;
    setSending(true);
    void onAnswer(words, way).then((taken) => {
      if (!taken) setSending(false);
    });
  };
  const canFold = offersOwn && fold?.foldable.includes(item.id) ? fold : null;
  if (size === "touch") {
    return (
      <section className={cn(BOT_ASK_FRAME, "mt-xs gap-xs rounded-lg bg-warning/10 px-md py-sm")} aria-label={title} data-desk-item="ask" data-desk-ask-card="waiting">
        <div className={cn("flex min-w-0 flex-col gap-xs", waits !== null && "opacity-(--opacity-dimmed)")}>
          <AskSaid
            name={<>
              <span className="min-w-0 truncate" data-desk-ask-lost={lost ? String(lost.at) : undefined}>{title}</span>
              {session ? <span className="min-w-0 truncate" data-desk-ask-session="true"><SessionChip session={session} status /></span> : null}
            </>}
            at={lost?.at ?? item.at_ms}
            away={canFold ? <DismissAsk phone disabled={sending} onAway={() => canFold.set(item.id, false)} data-desk-ask-collapse="true" /> : null}
            question={asked.line} note={asked.note} words={asked.words} data-desk-ask-question="true"
          />
          {talkOut ? <p className="break-keep text-caption text-warning" data-desk-ask-talk-out={talkOut.used}>{t("botTalk.ask.why", { count: talkOut.used })}</p> : null}
          <div className="flex min-w-0 flex-wrap items-center gap-sm pt-xxs">
            {item.choices.map((choice, at) => <AskAct key={at} label={lost ? t(at === 0 ? "deviceBot.lost.go" : "deviceBot.lost.stop") : choice} first={at === 0} touch disabled={still} onPress={() => answer(choice, "choice")} data-desk-ask-choice={at} />)}
            {more ? <AskAct label={t("botTalk.ask.more")} touch disabled={still} onPress={more} data-desk-ask-more="true" /> : null}
            {offersOwn && onWrite ? <AskAct label={t("desk.botAsk.own")} touch disabled={still} onPress={onWrite} data-desk-ask-write="true" /> : null}
          </div>
          {moreRefused ? <p role="alert" className="text-caption text-warning" data-desk-ask-more-refused="true">{moreRefused}</p> : null}
        </div>
        {waits !== null ? <CardWaits device={waits} /> : null}
      </section>
    );
  }
  return (
    <section className={cn(BOT_ASK_FRAME, "gap-xs rounded-lg bg-warning/10 px-md py-sm")} aria-label={title} data-desk-item="ask" data-desk-ask-card="waiting">
      <div className={cn("flex min-w-0 flex-col gap-xs", waits !== null && "opacity-(--opacity-dimmed)")}>
      <p className="flex min-w-0 items-center gap-sm">
        {lost ? (
          <span className="flex min-w-0 items-center gap-xs text-caption font-medium text-warning" data-desk-ask-lost={lost.at}>
            <RotateCwIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
            <span className="min-w-0 break-keep">{lost.head}</span>
            <span aria-hidden="true">·</span>
            <span className="shrink-0"><ClockWords at={lost.at} /></span>
          </span>
        ) : (
          <>
            <span className="shrink-0 text-micro font-semibold text-warning">{t("desk.botAsk.kind")}</span>
            <span className="min-w-0 truncate font-medium text-foreground">{title}</span>
          </>
        )}
        {talkOut ? <span className="min-w-0 truncate text-caption text-warning" data-desk-ask-talk-out={talkOut.used}>{t("botTalk.ask.why", { count: talkOut.used })}</span> : null}
        {session ? <span className="min-w-0 truncate text-caption" data-desk-ask-session="true"><SessionChip session={session} status onPress={go} /></span> : null}
        {canFold ? (
          <Hint label={t("desk.botAsk.collapse")}>
            <Button variant="row-action" size="icon-xs" className="ml-auto" aria-label={t("desk.botAsk.collapse")} aria-expanded disabled={sending} data-desk-ask-collapse="true" onClick={() => { setPressed(false); canFold.set(item.id, false); }}>
              <XIcon aria-hidden="true" />
            </Button>
          </Hint>
        ) : null}
      </p>
      <p className="min-w-0 whitespace-pre-wrap break-keep text-body text-foreground" data-desk-ask-question="true">{asked.line}</p>
      {asked.note || asked.words ? <AskedWords note={asked.note} words={asked.words} /> : null}
      {item.choices.length > 0 || more ? (
        <div className="flex flex-wrap items-center justify-end gap-xs pt-xxs">
          {item.choices.map((choice, at) => (
            <Button key={at} variant="secondary" size="sm" className="max-w-full" disabled={still} data-desk-ask-choice={at} onClick={() => answer(choice, "choice")}>
              {/* The two answers about lost work are Hide's own, in this screen's language; the core reads the words it wrote. */}
              <span className="min-w-0 truncate">{lost ? t(at === 0 ? "deviceBot.lost.go" : "deviceBot.lost.stop") : choice}</span>
            </Button>
          ))}
          {more ? (
            <Button variant="secondary" size="sm" className="max-w-full" disabled={still} data-desk-ask-more="true" onClick={more}>
              <span className="min-w-0 truncate">{t("botTalk.ask.more")}</span>
            </Button>
          ) : null}
        </div>
      ) : null}
      {moreRefused ? <p role="alert" className="text-caption text-warning" data-desk-ask-more-refused="true">{moreRefused}</p> : null}
      {own !== null ? (
        <div className="flex min-w-0 items-center gap-xs pt-xxs">
          <Input
            autoFocus={pressed}
            value={own}
            maxLength={DESK_ANSWER_MAX}
            disabled={still}
            placeholder={t("desk.botAsk.ownPlaceholder")}
            aria-label={t("desk.botAsk.ownLabel")}
            data-desk-ask-own="true"
            onChange={(event) => setOwn(event.target.value)}
            onKeyDown={(event) => {
              if (composingKey(event)) return;
              if (event.key === "Enter") { event.preventDefault(); answer(own, "direct"); }
              else if (event.key === "Escape" && item.choices.length > 0) { event.preventDefault(); event.stopPropagation(); setOwn(null); }
            }}
          />
          <Button variant="secondary" size="sm" disabled={still || !own.trim()} data-desk-ask-send="true" onClick={() => answer(own, "direct")}>
            {t("desk.botAsk.send")}<CornerDownLeftIcon aria-hidden="true" />
          </Button>
        </div>
      ) : null}
      {go || (own === null && offersOwn) ? (
        <div className="flex flex-wrap items-center justify-end gap-sm">
          {go ? <Button variant="text" size="inline" className="text-caption" data-desk-ask-go="true" onClick={go}>{t("desk.botAsk.session")}</Button> : null}
          {own === null && offersOwn ? <Button variant="text" size="inline" className="text-caption" disabled={still} data-desk-ask-own-open="true" onClick={() => { setPressed(true); setOwn(""); }}>{t("desk.botAsk.own")}</Button> : null}
        </div>
      ) : null}
      </div>
      {waits !== null ? <CardWaits device={waits} /> : null}
    </section>
  );
}
