// `확인할 것` over a bot's main box (docs/ui-behavior/hide-bot/room.md): everything that waits on the operator, the bot's own
// question, a thread's, an automation's, a mission's, and what stopped, in the core's order. One stands open with its
// buttons, the oldest until another is pressed; the rest are a line each. The part is at most about twelve lines tall and
// scrolls inside, and its head folds it to that one line, so the box and the talk stay in view. The desktop's window and the
// phone draw this one part and hand it what their presses do.

import { ChevronRightIcon, XIcon } from "lucide-react";
import { useLayoutEffect, useMemo, useRef, useState, type FocusEvent, type ReactNode } from "react";
import { checkThread, checkWords, LOST_ANSWERS } from "../../checks";
import { firstLine } from "../conversation/rows";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { limitStands } from "../../deskLimit";
import type { DeskAgent, DeskCheck } from "../../snapshot";
import { useMinuteClock } from "../elapsed";
import { useAwayAsks } from "../open-asks";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { RowButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { AutoLineMark } from "./auto-card";
import { AskedWords, CardWaits } from "./bot-ask-card";
import { ContinueWith, readyAgents } from "./continue-with";
import { AskedAgo, TrayHead } from "./thread-asks";

/** Whether a press was taken, else why not in the screen's own words. */
export type CheckAnswer = { ok: true } | { ok: false; why: string };

/** What the part's presses reach on a screen. */
export type CheckPresses = {
  /** A choice of a question, sent to the thread that asks as the operator's answer. */
  onAnswer: (check: DeskCheck, choice: string) => Promise<CheckAnswer>;
  /** `직접 쓰기`: the main box answers the question with its next message. */
  onWrite: (check: DeskCheck) => void;
  /** The check's name: its thread, or its place in this conversation for the bot's own. */
  onOpen: (check: DeskCheck) => void;
  /** The session that asks; absent where the screen opens none (the phone, B40), whose press opens the thread. */
  onSession?: (pane: string) => void;
  onMission: (mission: string) => void;
  /** `다시 시도` on a thread that stopped. */
  onRetry: (check: DeskCheck) => Promise<CheckAnswer>;
  /** `다른 에이전트로 이어 가기` on a thread its agent's limit stopped: the message it was cut in goes to `agent`. */
  onContinue: (check: DeskCheck, agent: DeskAgent["id"]) => Promise<CheckAnswer>;
  /** `다시 켜기` on an automation that stopped. */
  onResume: (automation: string) => void;
  /** `3번 더` on a talk's last question. */
  onMore: (thread: number) => Promise<CheckAnswer>;
  /** `×` and `되돌리기`; absent where the core keeps no fold from this screen. */
  onFold?: (id: string, status: "open" | "dismissed") => void;
};

/** The part's height at most, its lines and room for them; on a short screen less than half of it. */
const MOST = "max-h-[min(calc(12lh+var(--spacing-lg)),40dvh)]";
/** The open card's buttons at most, half of the part, so its words always have the other half; more of them scroll in their own box. */
const BUTTONS_MOST = "max-h-[min(calc(6lh+var(--spacing-sm)),20dvh)]";

/** The phone's presses, a finger's height whatever the words. */
const TOUCH = "min-h-(--size-touch-target)";

/** The part as the tray over the box holds it (`ThreadAsks`' `over`); null with nothing waiting and nothing just put away. */
export function useChecksTray({ checks, more = 0, conversation, folded, onToggle, answering, agents, missionCard, presses, size = "desk" }: {
  checks: readonly DeskCheck[];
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
}): ReactNode {
  const { t, i18n } = useInterfaceTranslation();
  const now = useMinuteClock();
  const named = useMemo(() => checks.map((check) => ({ id: check.id, text: firstLine(checkWords(check, t, i18n.language, now).line), at_unix_ms: check.since_unix_ms })), [checks, t, i18n.language, now]);
  const { lines, isAway, putAway, bringBack } = useAwayAsks(named, presses.onFold ?? (() => undefined));
  const [picked, setPicked] = useState<string | null>(null);
  const keyboard = useKeptKeyboard();
  const open = lines.filter((line) => !isAway(line.id));
  const shown = open.find((line) => line.id === (answering ?? picked)) ?? open[0];
  const list = useOpenInSight(shown?.id, folded);
  if (lines.length === 0 && more === 0) return null;
  const phone = size === "phone";
  const count = open.length + more;
  return (
    <section {...keyboard} className={cn("flex min-w-0 flex-col", count > 0 && "bg-warning/10")} aria-label={t("desk.ask.question")} data-desk-checks={count} data-desk-checks-folded={folded || undefined}>
      {count > 0 ? (
        <TrayHead
          open={!folded}
          onPress={onToggle}
          mark={<StatusMark mark="turn" />}
          lead={<span className="text-warning">{t("desk.asks.count", { count })}</span>}
          words={folded ? (open[0]?.text ?? null) : null}
          className={phone ? TOUCH : undefined}
          data-desk-checks-head="true"
        />
      ) : null}
      {folded && count > 0 ? null : (
        <ol ref={list} className={cn("min-w-0 overflow-y-auto overscroll-contain", MOST)} data-desk-checks-list="true">
          {lines.map((line) => {
            const check = checks.find((one) => one.id === line.id);
            return (
              <li key={line.id} className="min-w-0 not-first:border-t not-first:border-hairline">
                {isAway(line.id) ? <AwayCheck text={line.text} phone={phone} onBack={() => bringBack(line.id)} />
                  : check && line === shown ? <OpenCheck check={check} own={check.thread === conversation} answering={answering === check.id} agents={agents} now={now} missionCard={missionCard} presses={presses} phone={phone} onAway={presses.onFold && check.folds ? () => putAway(line) : null} />
                    : check ? <CheckRow check={check} own={check.thread === conversation} text={line.text} phone={phone} onPress={() => setPicked(line.id)} /> : null}
              </li>
            );
          })}
          {more > 0 ? <li className="min-w-0 border-t border-hairline px-md py-xs text-caption text-muted-foreground" data-desk-checks-more={more}>{t("desk.checks.more", { count: more })}</li> : null}
        </ol>
      )}
    </section>
  );
}

/** Brings question `shown` into the list's view as it opens, from its top where it is longer than the view: its buttons stand at the view's end. */
function useOpenInSight(shown: string | undefined, folded: boolean) {
  const ref = useRef<HTMLOListElement>(null);
  useLayoutEffect(() => {
    const list = ref.current;
    const card = list?.querySelector("[data-desk-check]");
    if (!list || !card) return;
    const view = list.getBoundingClientRect();
    const at = card.getBoundingClientRect();
    const above = at.top - view.top;
    if (above < 0) list.scrollTop += above;
    else if (at.bottom > view.bottom) list.scrollTop += Math.min(at.bottom - view.bottom, above);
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

/** One put away, struck through where it stood, with its own `되돌리기`. */
function AwayCheck({ text, phone, onBack }: { text: string; phone: boolean; onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex min-w-0 items-center gap-sm px-md py-xs text-body text-muted-foreground" data-desk-check-away="true">
      <span className="min-w-0 flex-1 truncate line-through">{text}</span>
      <Button variant="text" size="inline" className={cn("shrink-0 px-xxs text-caption", phone && TOUCH)} onClick={onBack} data-desk-check-undo="true">{t("backlog.panel.undo")}</Button>
    </div>
  );
}

/** One of the rest: its question on one line, two on the phone, which a press opens. */
function CheckRow({ check, own, text, phone, onPress }: { check: DeskCheck; own: boolean; text: string; phone: boolean; onPress: () => void }) {
  const thread = checkThread(check);
  return (
    <RowButton className={cn("items-center gap-sm rounded-none px-md py-xs text-body", phone && TOUCH)} onClick={onPress} data-desk-check-row={check.id}>
      <span aria-hidden="true" className="size-(--size-tab-status-dot) shrink-0 rounded-full bg-warning" />
      <span className={cn("min-w-0 flex-1 text-foreground", phone ? "line-clamp-2" : "truncate")}>{text}</span>
      {thread !== null && !own ? <span className="shrink-0 text-caption text-muted-foreground">#{thread}</span> : null}
    </RowButton>
  );
}

function OpenCheck({ check, own, answering, agents, now, missionCard, presses, phone, onAway }: { check: DeskCheck; own: boolean; answering: boolean; agents: readonly DeskAgent[]; now: number; missionCard?: (mission: string, thread: number, line: ReactNode) => ReactNode; presses: CheckPresses; phone: boolean; onAway: (() => void) | null }) {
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
  const touch = cn("max-w-full", phone && TOUCH);
  const act = (key: string, label: string, onClick: () => void, first = false, disabled = still) => (
    <Button key={key} variant={first ? "ask" : "secondary"} size="sm" className={touch} disabled={disabled} onClick={onClick} data-desk-check-act={key}><span className="min-w-0 truncate">{label}</span></Button>
  );
  const goes = () => presses.onOpen(check);
  const buttons: ReactNode[] = (() => {
    switch (what.kind) {
      case "question":
        if (what.cut) return [act("thread", t("autoCard.stop.thread"), goes, true, false)];
        return [
          ...(what.choices ?? []).map((choice, at) => act(`choice-${at}`, check.lost && at < LOST_ANSWERS.length ? t(LOST_ANSWERS[at]!) : choice, () => press(presses.onAnswer(check, choice)), at === 0)),
          ...(what.more && check.thread !== undefined ? [act("more", t("botTalk.ask.more"), () => press(presses.onMore(check.thread!)))] : []),
          ...(what.writes ? [act("write", t("desk.checks.write"), () => presses.onWrite(check))] : []),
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
      <div className="flex min-w-0 items-center gap-xs text-caption text-muted-foreground">
        {check.automation ? <AutoLineMark className="text-warning" /> : null}
        <Button variant="text-link" size="inline" className="min-w-0 shrink gap-xxs text-caption" onClick={goes} disabled={thread === null && (phone || what.kind !== "automation_stopped")} data-desk-check-open={thread ?? "none"}>
          <span className="min-w-0 truncate">{thread === null || own ? check.title : `#${thread} ${check.title}`}</span>
          <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
        </Button>
        <span className="flex-1" />
        <AskedAgo at={check.since_unix_ms} />
        {onAway ? (
          <Hint label={t("desk.checks.dismiss")}>
            <Button variant="row-action" size="icon-xs" className={cn("shrink-0", phone && "-my-sm -mr-md size-(--size-touch-target)")} aria-label={t("desk.checks.dismiss")} onClick={onAway} data-desk-check-dismiss="true"><XIcon aria-hidden="true" /></Button>
          </Hint>
        ) : null}
      </div>
      <p className="min-w-0 whitespace-pre-wrap break-keep text-subhead text-foreground" data-desk-check-question="true">{words.line}</p>
      {words.note || words.words ? <AskedWords note={words.note} words={words.words} /> : null}
      {/* The buttons stay in sight while the words over them scroll. Every tint of the part is laid again on the page's
          ground, since each lets what is behind it through: the tray's, the part's, and the answered card's own. */}
      <div className="sticky bottom-0 -mx-md -mb-sm bg-background" data-desk-check-acts="true">
        <div className="bg-code-block">
          <div className={cn("flex min-w-0 flex-col gap-xs overflow-y-auto bg-linear-to-r from-warning/10 to-warning/10 px-md pt-xxs pb-sm", BUTTONS_MOST, answering && "bg-warning/10")}>
            <div className="flex min-w-0 flex-wrap items-center gap-sm">{buttons}</div>
            {waits !== null ? <CardWaits device={waits} /> : null}
            {refused ? <p role="alert" className="text-caption text-destructive" data-desk-check-refused="true">{refused}</p> : null}
          </div>
        </div>
      </div>
    </div>
  );
  return (
    <div data-desk-check={check.id} data-desk-check-kind={what.kind} data-answering={answering || undefined}>
      {what.kind === "mission" && thread !== null && missionCard ? missionCard(what.mission, thread, line) : line}
    </div>
  );
}
