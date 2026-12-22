// A bot's automations on the phone (round-3, S18 and the phone frames; mission-169): the desktop's own parts at the phone's
// size, read from the phone's `automations` frame. A reply's cards (`ReplyAutomationCards`), the questions at the foot of the
// bot's conversation (`useBottomAsks`), the bolt of a thread's line (`ThreadAutos`) and the 자동화 tab's groups
// (`AutoGroupsList`). The phone runs, stops and turns an automation on again as it did, registers a reply's draft and changes
// a card's 알림 and 끝 through its `automation` request; 편집 and 삭제, the automation screen's form and confirm, stay on the computer.

import { useMemo, type ReactNode } from "react";
import { answeredIn } from "../answeredHere";
import { questionQuote } from "../deskQuote";
import { focusBotBox } from "./BotBox";
import { bottomAsks, newestCards, replyCards, threadAuto, type AutoFacts } from "../autoCard";
import { ReplyAutomationCards, useBottomAsks, type AutoCardPresses, type DraftRegistration } from "../components/desk/auto-card";
import { AutoGroupsList, AutomationExamples } from "../components/desk/glance-automations";
import type { ThreadAutoReads } from "../components/desk/thread-face";
import type { DeskItem } from "../snapshot";
import { useInterfaceTranslation } from "../i18n/translator";
import { answerBot, boxKey, foldAsk } from "./botThreads";
import { phoneAutomationCall, pressAutomation } from "./connection";
import type { PhoneAutomation } from "./protocol";
import { closeOverTalk, openThread, setBotDraft, usePhone } from "./store";

const NO_AUTOMATIONS: readonly PhoneAutomation[] = [];

/** The phone's automations that write to bot `bot`. */
function usePhoneAutomations(bot: string): readonly PhoneAutomation[] {
  const items = usePhone((s) => s.automations);
  return useMemo(() => (items ?? NO_AUTOMATIONS).filter((one) => one.bot === bot), [items, bot]);
}

/** The phone's reads for a thread's bolt and next time (`ThreadAutos`). */
export const PHONE_THREAD_AUTOS: ThreadAutoReads = {
  useAuto: (thread) => {
    const items = usePhone((s) => s.automations);
    return useMemo(() => (thread === undefined || !items ? null : threadAuto(thread, items)), [thread, items]);
  },
  useZone: () => usePhone((s) => s.automationsZone),
};

/** Another computer's reads for its threads' rows, from its own automations: a thread's number is its computer's own. */
export function otherThreadAutos(automations: readonly PhoneAutomation[] | null): ThreadAutoReads {
  return { useAuto: (thread) => (thread === undefined || !automations ? null : threadAuto(thread, automations)), useZone: () => undefined };
}

/** What a card's presses do on the phone: run, stop and turn on again; words into the bot's conversation box, which comes forward. */
function usePhonePresses(bot: string): AutoCardPresses {
  return useMemo(() => ({
    onAction: (id, action) => {
      if (action === "run" || action === "pause" || action === "resume") pressAutomation(id, action);
    },
    onChange: (id, change) => void phoneAutomationCall({ action: "edit", id, ...change }),
    edits: false,
    // The phone has no form: a card's 고치기 puts the change into the conversation's box.
    onEditTask: null,
    onCompose: (text) => {
      setBotDraft(boxKey({ kind: "talk", bot }), { text });
      closeOverTalk();
    },
  }), [bot]);
}

/**
 * The cards under the bot's replies and the questions at its conversation's foot, for `BotRoom`: `under` the cards of a
 * reply the page holds, `foot` its automations' questions, answered as a thread's question card is.
 */
export function usePhoneAutomationCards(bot: string, conversation: number | null, items: readonly DeskItem[]): { under: (item: number) => ReactNode; foot: ReactNode } {
  const { t } = useInterfaceTranslation();
  const automations = usePhoneAutomations(bot);
  const zone = usePhone((s) => s.automationsZone);
  const presses = usePhonePresses(bot);
  const newest = useMemo(() => (conversation === null ? new Map<string, number>() : newestCards(items, automations as readonly AutoFacts[], conversation)), [items, automations, conversation]);
  const under = useMemo(() => (item: number): ReactNode => {
    const reply = items.find((one) => one.id === item);
    if (conversation === null || reply?.kind !== "reply") return null;
    const register = (draft: number, { schedule, notify, until, runNow }: DraftRegistration) => phoneAutomationCall({ action: "add", card: { thread: conversation, item, draft }, schedule, notify, until, run_now: runNow });
    return <ReplyAutomationCards cards={replyCards(reply, automations as readonly AutoFacts[], conversation, newest)} zone={zone} size="phone" presses={presses} onRegister={register} onEditDraft={null} />;
  }, [items, conversation, automations, zone, presses, newest]);
  const asks = useMemo(() => bottomAsks(automations, bot, t), [automations, bot, t]);
  const key = boxKey({ kind: "talk", bot });
  const answering = usePhone((state) => state.botDrafts[key]?.quote?.asks ?? null);
  const folds = usePhone((state) => state.askFolds);
  const sent = usePhone((state) => state.answeredHere);
  const last = usePhone((state) => state.botTalk?.page?.items.at(-1)?.id ?? null);
  const answered = useMemo(() => answeredIn(sent, key, last), [sent, key, last]);
  const drawn = useBottomAsks({
    asks, answered, answering, zone, size: "phone",
    presses: {
      onAnswer: (one, choice) => (one.item === null ? Promise.resolve(false) : answerBot(one.thread, one.item, choice, "choice")),
      onResume: (id) => pressAutomation(id, "resume"),
      onThread: (thread) => openThread(bot, thread),
      onWrite: (one) => {
        if (one.id === null) return;
        setBotDraft(key, { quote: questionQuote({ id: one.id, text: one.question, at_unix_ms: one.at }, one.thread) ?? undefined });
        focusBotBox(key);
      },
      // A computer before `ask_fold` keeps no fold, so its cards show no `×`.
      onFold: folds ? (id, status) => {
        if (status === "dismissed" && answering === id) setBotDraft(key, { quote: undefined });
        foldAsk(id, status);
      } : undefined,
    },
  });
  const foot = drawn === null ? null : <div className="flex min-w-0 flex-col gap-sm px-lg pt-md pb-sm" data-phone-bottom-asks={asks.length}>{drawn}</div>;
  return { under, foot };
}

/** The 자동화 tab of a bot's list on the phone (frame `_SE5CABJbz`): the desktop tab's groups, its examples while it has none. */
export function PhoneAutomationsTab({ bot, name }: { bot: string; name: string }) {
  const automations = usePhoneAutomations(bot);
  const zone = usePhone((s) => s.automationsZone);
  const presses = usePhonePresses(bot);
  return (
    <div className="flex min-w-0 flex-col px-lg" data-phone-bot-automations={automations.length}>
      {automations.length === 0 ? <AutomationExamples bot={name} onPick={presses.onCompose} /> : <AutoGroupsList automations={automations} zone={zone} size="phone" presses={presses} onThread={(thread) => openThread(bot, thread)} />}
    </div>
  );
}
