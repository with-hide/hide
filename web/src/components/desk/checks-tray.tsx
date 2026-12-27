// `확인할 것` over a bot's main box (docs/ui-behavior/hide-bot/waiting.md): everything that waits on the operator, the bot's own
// question, a thread's, an automation's, a mission's, and what stopped, in the core's order. One stands open with its
// buttons, the oldest until another is pressed; the rest are a line each, each line with its own `×`, and from two on the
// head puts them all away; what was put away leaves one line at the end that brings it back. The part is at most about
// twelve lines tall and scrolls inside, and its head folds it to that one line, so the box and the talk stay in view. The
// desktop's window and the phone draw this one part and hand it what their presses do.

import { ChevronRightIcon } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type FocusEvent, type ReactNode, type SyntheticEvent } from "react";
import { checkThread, checkWords, LOST_ANSWERS, type Check } from "../../checks";
import { firstLine } from "../conversation/rows";
import { useInterfaceTranslation } from "../../i18n/client";
import { DOUBLE_TAP_MS } from "../../keys";
import { cn } from "../../lib/utils";
import { limitStands } from "../../deskLimit";
import type { DeskAgent } from "../../snapshot";
import { useMinuteClock } from "../elapsed";
import { useAwayAsks } from "../open-asks";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { RowOverlayButton } from "../ui/row-button";
import { AutoLineMark } from "./auto-card";
import { AskAct, AskSaid, CardWaits, DismissAsk, TOUCH } from "./bot-ask-card";
import { ContinueWith, readyAgents } from "./continue-with";
import { FoldedAsk, Folding, PHONE_LIST_HEIGHT, TrayHead, type BoxFold } from "./thread-asks";

/** Whether a press was taken, else why not in the screen's own words. */
export type CheckAnswer = { ok: true } | { ok: false; why: string };

/** What the part's presses reach on a screen. */
export type CheckPresses = {
  /** A choice of a question, sent to the thread that asks as the operator's answer. */
  onAnswer: (check: Check, choice: string) => Promise<CheckAnswer>;
  /** `직접 쓰기`: the main box answers the question with its next message. */
  onWrite: (check: Check) => void;
  /** The check's name: its thread, or its place in this conversation for the bot's own. */
  onOpen: (check: Check) => void;
  /** The session that asks; absent where the screen opens none (the phone, B40), whose press opens the thread. */
  onSession?: (pane: string) => void;
  onMission: (mission: string) => void;
  /** `다시 시도` on a thread that stopped. */
  onRetry: (check: Check) => Promise<CheckAnswer>;
  /** `다른 에이전트로 이어 가기` on a thread its agent's limit stopped: the message it was cut in goes to `agent`. */
  onContinue: (check: Check, agent: DeskAgent["id"]) => Promise<CheckAnswer>;
  /** `다시 켜기` on an automation that stopped. */
  onResume: (automation: string) => void;
  /** `3번 더` on a talk's last question. */
  onMore: (thread: number) => Promise<CheckAnswer>;
  /** `×`, `모두 치우기` and `되돌리기`, one call for one press; absent where the core keeps no fold from this screen. */
  onFold?: (ids: readonly string[], status: "open" | "dismissed") => void;
};

/** The part's height at most, its lines and room for them; on a short screen less than half of it. */
const MOST = "max-h-[min(calc(12lh+var(--spacing-lg)),40dvh)]";
/** The open card's buttons at most, half of the part, so its words always have the other half; more of them scroll in their own box. */
const BUTTONS_MOST = "max-h-[min(calc(6lh+var(--spacing-sm)),20dvh)]";

/** On the phone the part is as tall as any list of the tray (`PHONE_LIST_HEIGHT`), its buttons at most two thirds of it. */
const PHONE_BUTTONS_MOST = "max-h-[min(calc(6lh+var(--spacing-sm)),calc(var(--phone-viewport-height,100vh)*0.2))]";

/** The part as the tray over the box holds it (`ThreadAsks`' `over`); null with nothing waiting and nothing just put away. */
export function useChecksTray({ checks, more = 0, conversation, folded, onToggle, answering, agents, missionCard, presses, size = "desk", fold }: {
  checks: readonly Check[];
  /** How many more wait, newer than these, that the computer did not send this phone. */
  more?: number;
  /** The main conversation itself, whose own questions go by the bot's name and no number. */
  conversation: number | null;
  folded: boolean;
  onToggle: () => void;
  /** The check the box answers now, by id. */
  answering: string | null;
  /** The agents another can be picked from; none from a computer that takes no pick from this screen. */
  agents: readonly DeskAgent[];
  /** Mission `mission`'s own card, whose choices answer it here, or `line`, its plain line, while it has none to draw; absent where the screen answers it on the mission's page. */
  missionCard?: (mission: string, thread: number, line: ReactNode) => ReactNode;
  presses: CheckPresses;
  size?: "desk" | "phone";
  /** On the phone, how the part folds, as the tray it stands in does. */
  fold?: BoxFold;
}): ReactNode {
  const { t, i18n } = useInterfaceTranslation();
  const now = useMinuteClock();
  const named = useMemo(() => checks.map((check) => ({ id: check.id, text: firstLine(checkWords(check, t, i18n.language, now).line), at_unix_ms: check.since_unix_ms })), [checks, t, i18n.language, now]);
  const { lines, isAway, putAway, bringBack } = useAwayAsks(named, presses.onFold ?? (() => undefined));
  const [picked, setPicked] = useState<string | null>(null);
  const keyboard = useKeptKeyboard();
  const open = lines.filter((line) => !isAway(line.id));
  const away = lines.filter((line) => isAway(line.id));
  const checkOf = new Map(checks.map((check) => [check.id, check]));
  // What stands until answered (an approval, a mission's question, Hide's own for the screen) has no `×` and stays.
  const folds = presses.onFold ? open.filter((line) => checkOf.get(line.id)?.folds) : [];
  const shown = open.find((line) => line.id === (answering ?? picked)) ?? open[0];
  const list = useOpenInSight(shown?.id, folded);
  // Its buttons come under the finger that answered the one before, so a second press there would answer it unread.
  const [stands, setStands] = useState<{ id: string | undefined; held: boolean }>({ id: shown?.id, held: false });
  if (stands.id !== shown?.id) setStands({ id: shown?.id, held: stands.id !== undefined && !open.some((line) => line.id === stands.id) });
  useEffect(() => {
    if (!stands.held) return;
    const timer = setTimeout(() => setStands((now) => (now === stands ? { ...now, held: false } : now)), DOUBLE_TAP_MS);
    return () => clearTimeout(timer);
  }, [stands]);
  // Folded, the line is the first question's but the one the box answers, which stands over its words already.
  const waiting = open.filter((line) => line.id !== answering);
  const first = fold?.folded ? waiting[0] : undefined;
  const asks = first ? checkOf.get(first.id) : undefined;
  if (more === 0 && (lines.length === 0 || (fold?.folded && open.length > 0 && !first))) return null;
  const phone = size === "phone";
  const count = open.length + more;
  const lead = t("desk.asks.count", { count });
  return (
    <section {...keyboard} className={cn("flex min-h-0 min-w-0 flex-col", count > 0 && "bg-warning/10")} aria-label={t("desk.ask.question")} data-desk-checks={count} data-desk-checks-folded={folded || undefined}>
      {first && asks && fold ? (
        <FoldedAsk said={first.text} more={waiting.length - 1 + more} onUnfold={() => { fold.onUnfold(); if (folded) onToggle(); }} onAnswer={asks.what.kind === "question" && asks.what.writes && !asks.what.cut ? () => presses.onWrite(asks) : null} data-desk-check-act="write" />
      ) : count > 0 ? (
        <TrayHead
          open={!folded}
          onPress={onToggle}
          mark={<StatusMark mark="turn" />}
          lead={<span className="text-warning">{lead}</span>}
          words={folded ? (open[0]?.text ?? null) : null}
          action={!folded && folds.length > 1 ? {
            rowName: lead,
            control: <Button variant="text" size="inline" className={cn("px-xxs text-caption", phone && cn("-my-sm", TOUCH))} onClick={() => putAway(...folds)} data-desk-checks-dismiss-all={folds.length}>{t("mission.putAllAway")}</Button>,
          } : null}
          className={phone ? TOUCH : undefined}
          data-desk-checks-head="true"
        />
      ) : null}
      {folded && count > 0 ? null : (
        <Folding fold={fold}>
        <ol ref={list} className={cn("min-w-0 overflow-y-auto overscroll-contain", phone ? cn(PHONE_LIST_HEIGHT, "motion-safe:animate-checks-unfold") : MOST)} data-desk-checks-list="true">
          {open.map((line) => {
            const check = checkOf.get(line.id);
            if (!check) throw new Error(`check ${line.id} stands on no list`);
            const own = check.thread === conversation;
            const onAway = folds.includes(line) ? () => putAway(line) : null;
            return (
              <li key={line.id} className="min-w-0 not-first:border-t not-first:border-hairline">
                {line === shown ? <OpenCheck check={check} own={own} held={stands.held} answering={answering === check.id} agents={agents} now={now} missionCard={missionCard} presses={presses} phone={phone} onAway={onAway} />
                  : <CheckRow check={check} own={own} text={line.text} phone={phone} column={presses.onFold !== undefined} onAway={onAway} onPress={() => setPicked(line.id)} />}
              </li>
            );
          })}
          {more > 0 ? <li className="min-w-0 border-t border-hairline px-md py-xs text-caption text-muted-foreground" data-desk-checks-more={more}>{t("desk.checks.more", { count: more })}</li> : null}
          {away.length > 0 ? <li className="min-w-0 not-first:border-t not-first:border-hairline"><AwayChecks away={away.map((line) => line.text)} phone={phone} onBack={() => bringBack(...away.map((line) => line.id))} /></li> : null}
        </ol>
        </Folding>
      )}
    </section>
  );
}

/** Brings question `shown` to the top of the list's view as it opens, unless all of it is in sight already: a longer one's buttons stand at the view's end. */
function useOpenInSight(shown: string | undefined, folded: boolean) {
  const ref = useRef<HTMLOListElement>(null);
  useLayoutEffect(() => {
    const list = ref.current;
    const card = list?.querySelector("[data-desk-check]");
    if (!list || !card) return;
    const view = list.getBoundingClientRect();
    const at = card.getBoundingClientRect();
    if (at.top < view.top || at.bottom > view.bottom) list.scrollTop += at.top - view.top;
  }, [shown, folded]);
  return ref;
}

/**
 * The keyboard stays in the part when the button it was on goes with its press: a line that opened, a question answered or
 * put away. It goes to the open question's name, whose press only opens its thread, so a second Enter answers nothing.
 */
function useKeptKeyboard() {
  const ref = useRef<HTMLElement>(null);
  const held = useRef(false);
  useLayoutEffect(() => {
    if (!held.current || document.activeElement !== document.body) return;
    const at = (place: string) => ref.current?.querySelector<HTMLElement>(place);
    (at("[data-desk-check-open]:not(:disabled)") ?? at("[data-desk-checks-head]") ?? at("[data-desk-check-undo]"))?.focus();
  });
  return {
    ref,
    onFocus: () => { held.current = true; },
    // A button that is gone was not left; one still there was.
    onBlur: (event: FocusEvent<HTMLElement>) => { if (event.target.isConnected) held.current = false; },
  };
}

/** What was put away, on one line at the list's end: one by its words struck through, several by their number, and one `되돌리기` for all of it. */
function AwayChecks({ away, phone, onBack }: { away: readonly string[]; phone: boolean; onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex min-w-0 items-center gap-sm px-md py-xs text-body text-muted-foreground" data-desk-check-away={away.length}>
      <span className={cn("min-w-0 flex-1 truncate", away.length === 1 && "line-through")}>{away.length === 1 ? away[0] : t("desk.checks.putAway", { count: away.length })}</span>
      <Button variant="text" size="inline" className={cn("shrink-0 px-xxs text-caption", phone && TOUCH)} onClick={onBack} data-desk-check-undo="true">{t("backlog.panel.undo")}</Button>
    </div>
  );
}

/**
 * One of the rest: its question on one line, two on the phone, where its thread's number leads the words so they keep the width, which a press opens, and `×`. `column` holds the `×`'s
 * place empty on a line that has none, where the others have one, so the threads' numbers stand under each other.
 */
function CheckRow({ check, own, text, phone, column, onAway, onPress }: { check: Check; own: boolean; text: string; phone: boolean; column: boolean; onAway: (() => void) | null; onPress: () => void }) {
  const thread = checkThread(check);
  const number = thread !== null && !own ? `#${thread}` : null;
  return (
    <div className={cn("relative flex min-w-0 items-center gap-xs px-md py-xs text-body", phone && TOUCH)}>
      <RowOverlayButton className="rounded-none" aria-label={number ? `${text} ${number}` : text} onClick={onPress} data-desk-check-row={check.id} />
      <span className="pointer-events-none relative flex min-w-0 flex-1 items-center gap-sm">
        <span aria-hidden="true" className="size-(--size-tab-status-dot) shrink-0 rounded-full bg-warning" />
        <span className={cn("min-w-0 flex-1 text-foreground", phone ? "line-clamp-2 break-keep" : "truncate")} data-desk-check-words="true">{number && phone ? <span className="text-muted-foreground">{number} </span> : null}{text}</span>
        {number && !phone ? <span className="shrink-0 text-caption text-muted-foreground">{number}</span> : null}
      </span>
      {onAway ? <span className="relative flex shrink-0"><DismissAsk phone={phone} onAway={onAway} data-desk-check-dismiss="true" /></span>
        : column ? <span aria-hidden="true" className={cn("flex shrink-0 justify-center", phone ? "-mr-md w-(--size-touch-target)" : "p-xxs")}><span className="size-(--size-icon-sm)" /></span> : null}
    </div>
  );
}

function OpenCheck({ check, own, held, answering, agents, now, missionCard, presses, phone, onAway }: { check: Check; own: boolean; /** It just took the place of one answered or put away, so no press reaches what it draws, a mission's card too. */ held: boolean; answering: boolean; agents: readonly DeskAgent[]; now: number; missionCard?: (mission: string, thread: number, line: ReactNode) => ReactNode; presses: CheckPresses; phone: boolean; onAway: (() => void) | null }) {
  const { t, i18n } = useInterfaceTranslation();
  const [sending, setSending] = useState(false);
  const [refused, setRefused] = useState<string | null>(null);
  const { what } = check;
  const thread = checkThread(check);
  // A bot of another device that is away takes no answer until the two are connected again.
  const waits = check.device_bot?.unreachable === "not_connected" ? check.device_bot.device : null;
  const still = sending || waits !== null;
  const press = (sent: Promise<CheckAnswer>) => {
    setSending(true);
    setRefused(null);
    void sent.then((answer) => {
      setSending(false);
      if (!answer.ok) setRefused(answer.why);
    });
  };
  const words = checkWords(check, t, i18n.language, now);
  const act = (key: string, label: string, onPress: () => void, first = false, disabled = still) => <AskAct key={key} label={label} first={first} touch={phone} disabled={disabled} onPress={onPress} data-desk-check-act={key} />;
  const goes = () => presses.onOpen(check);
  const buttons: ReactNode[] = (() => {
    switch (what.kind) {
      case "question":
        if (what.cut) return [act("thread", t("autoCard.stop.thread"), goes, true, false)];
        return [
          ...(what.choices ?? []).map((choice, at) => act(`choice-${at}`, check.lost && at < LOST_ANSWERS.length ? t(LOST_ANSWERS[at]!) : choice, () => press(presses.onAnswer(check, choice)), at === 0)),
          ...(what.more && check.thread !== undefined ? [act("more", t("botTalk.ask.more"), () => press(presses.onMore(check.thread!)))] : []),
          ...(what.writes ? [act("write", t(phone ? "desk.botAsk.own" : "desk.checks.write"), () => presses.onWrite(check))] : []),
        ];
      case "session":
        return [what.pane_id !== undefined && presses.onSession ? act("session", t("desk.botAsk.session"), () => presses.onSession!(what.pane_id!), true, false) : act("thread", t("autoCard.stop.thread"), goes, true, false)];
      case "mission":
        return [act("mission", t("desk.checks.mission"), () => presses.onMission(what.mission), true, false)];
      case "approval":
      case "blocked":
        return [act("thread", t("autoCard.stop.thread"), goes, true, false)];
      case "stopped": {
        // Past its agent's limit a retry stops there again, so another agent comes first.
        const others = limitStands(what.limit, now) && !what.limit.fixed && readyAgents(agents, what.limit.agent).length > 0;
        const retry = act("retry", t("common.retry"), () => press(presses.onRetry(check)), !others);
        return others ? [<ContinueWith key="continue" look="ask" size={phone ? "phone" : "desktop"} agents={agents} current={what.limit!.agent} disabled={still} onPick={(agent) => press(presses.onContinue(check, agent))} />, retry] : [retry];
      }
      case "automation_stopped":
        return [act("resume", t("autoCard.stop.resume"), () => presses.onResume(what.id), true)];
    }
  })();
  const line = (
    <div className={cn("flex min-w-0 flex-col gap-xs px-md py-sm", answering && "bg-warning/10")}>
      <AskSaid
        name={<>
          {check.automation ? <AutoLineMark className="text-warning" /> : null}
          <Button variant="text-link" size="inline" className={cn("min-w-0 shrink gap-xxs text-caption", phone && cn("-my-sm", TOUCH))} onClick={goes} disabled={thread === null && (phone || what.kind !== "automation_stopped")} data-desk-check-open={thread ?? "none"}>
            <span className="min-w-0 truncate">{thread === null || own ? check.title : `#${thread} ${check.title}`}</span>
            <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
          </Button>
        </>}
        at={check.since_unix_ms}
        away={onAway ? <DismissAsk phone={phone} onAway={onAway} data-desk-check-dismiss="true" /> : null}
        question={words.line} note={words.note} words={words.words} data-desk-check-question="true"
      />
      {/* The buttons stay in sight while the words over them scroll. Every tint of the part is laid again on the page's
          ground, since each lets what is behind it through: the tray's, the part's, and the answered card's own. */}
      <div className="sticky bottom-0 -mx-md -mb-sm bg-background" data-desk-check-acts="true">
        <div className="bg-code-block">
          <div className={cn("flex min-w-0 flex-col gap-xs overflow-y-auto bg-linear-to-r from-warning/10 to-warning/10 px-md pt-xxs pb-sm", phone ? PHONE_BUTTONS_MOST : BUTTONS_MOST, answering && "bg-warning/10")}>
            <div className="flex min-w-0 flex-wrap items-center gap-sm">{buttons}</div>
            {waits !== null ? <CardWaits device={waits} /> : null}
            {refused ? <p role="alert" className="text-caption text-destructive" data-desk-check-refused="true">{refused}</p> : null}
          </div>
        </div>
      </div>
    </div>
  );
  const hold = held ? (event: SyntheticEvent) => { event.preventDefault(); event.stopPropagation(); } : undefined;
  return (
    <div data-desk-check={check.id} data-desk-check-kind={what.kind} data-answering={answering || undefined} data-held={held || undefined} onPointerDownCapture={hold} onClickCapture={hold}>
      {what.kind === "mission" && thread !== null && missionCard ? missionCard(what.mission, thread, line) : line}
    </div>
  );
}
