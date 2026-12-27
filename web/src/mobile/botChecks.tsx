// `확인할 것` over a bot's main box on the phone: the desktop's own part (`useChecksTray`) over the list the computer sends
// (`PhoneBot.checks`), its presses the phone's. A computer before that list sends none, and the phone makes one of what its
// automations carry, which is what the conversation's foot showed for them (`checksOfOlder`).

import { useMemo, useState, type ReactNode } from "react";
import { answeredIn } from "../answeredHere";
import { checkQuote, checkThread, checkWords, type Check } from "../checks";
import { AnsweredHereMessages } from "../components/desk/answered-here";
import { useChecksTray, type CheckAnswer, type CheckPresses } from "../components/desk/checks-tray";
import { deskAskItem } from "../ownAsks";
import { useInterfaceTranslation } from "../i18n/translator";
import type { DeskAgent } from "../snapshot";
import { botRefusalText, focusBotBox } from "./BotBox";
import { answerBot, boxKey, continueFromPhone, foldAsks, retryFromPhone, talkMoreFromPhone } from "./botThreads";
import { pressAutomation } from "./connection";
import type { PhoneAutomation, PhoneBot } from "./protocol";
import { openMission, openThread, patch, setBotDraft, usePhone } from "./store";
import { foldOverBox, useOverBoxFold } from "./viewport";

const NO_AUTOMATIONS: readonly PhoneAutomation[] = [];
const NO_AGENTS: readonly DeskAgent[] = [];

/** What a computer that sends no `checks` holds for bot `bot`: its automations' questions, each thread's once, and those that stopped. */
export function checksOfOlder(automations: readonly PhoneAutomation[], bot: string): Check[] {
  const checks = new Map<string, Check>();
  for (const automation of automations) {
    if (automation.bot !== bot) continue;
    const thread = automation.thread;
    const ask = thread?.ask;
    if (thread && ask) {
      const id = ask.id ?? `desk:${thread.number}:${ask.item ?? ask.at_ms}`;
      checks.set(id, {
        id, thread: thread.number, title: automation.name, since_unix_ms: ask.at_ms, automation: true, folds: ask.id != null,
        what: { kind: "question", question: ask.question, choices: ask.choices ?? [], writes: ask.id != null && !ask.call, ...(ask.item != null ? { item: ask.item } : {}) },
      });
    } else if (automation.paused?.reason === "unchecked") {
      const note = automation.outcomes?.last?.note;
      const id = `automation:${automation.id}`;
      checks.set(id, { id, ...(thread ? { thread: thread.number } : {}), title: automation.name, since_unix_ms: automation.paused.at_unix_ms, automation: true, folds: false, what: { kind: "automation_stopped", id: automation.id, reason: automation.paused.reason, ...(note ? { note } : {}) } });
    }
  }
  return [...checks.values()].sort((a, b) => a.since_unix_ms - b.since_unix_ms);
}

/** Bot `bot`'s part, one line until it is pressed each time its conversation opens, the answers written over it that went to another thread, and its conversation's own question cards standing in it. */
export function usePhoneChecks(bot: PhoneBot, conversation: number | null): { tray: ReactNode; answered: ReactNode; own: ReadonlySet<number> } {
  const { t, i18n } = useInterfaceTranslation();
  const automations = usePhone((s) => s.automations) ?? NO_AUTOMATIONS;
  const checks = useMemo(() => bot.checks ?? checksOfOlder(automations, bot.id), [bot.checks, automations, bot.id]);
  const [open, setOpen] = useState(false);
  // The last one to go folds it, so what waits next is one line again.
  const waits = checks.length > 0 || Boolean(bot.checks_more);
  const [waited, setWaited] = useState(waits);
  if (waited !== waits) {
    setWaited(waits);
    if (!waits) setOpen(false);
  }
  const key = boxKey({ kind: "talk", bot: bot.id });
  const answering = usePhone((s) => s.botDrafts[key]?.quote?.asks ?? null);
  const askFolds = usePhone((s) => s.askFolds);
  // A computer that takes no pick from the phone sends none.
  const agents = usePhone((s) => s.bots?.agents) ?? NO_AGENTS;
  const sent = usePhone((s) => s.answeredHere);
  const last = usePhone((s) => s.botTalk?.page?.items.at(-1)?.id ?? null);
  const answered = useMemo(() => answeredIn(sent, key, last), [sent, key, last]);
  const own = useMemo(() => new Set(bot.checks ? checks.flatMap((check) => (check.thread === conversation && check.what.kind === "question" && check.what.item !== undefined ? [check.what.item] : [])) : []), [bot.checks, checks, conversation]);
  const refused = (code: string): CheckAnswer => ({ ok: false, why: botRefusalText(code, null, t) });
  const presses: CheckPresses = {
    onAnswer: async (check, choice) => {
      if (check.thread === undefined || check.what.kind !== "question" || check.what.item === undefined) throw new Error(`check ${check.id} takes no choice`);
      if (await answerBot(check.thread, check.what.item, choice, "choice")) return { ok: true };
      return refused(usePhone.getState().botRefusal?.code ?? "offline");
    },
    onWrite: (check) => {
      setBotDraft(key, { quote: checkQuote(check, conversation, checkWords(check, t, i18n.language).line) ?? undefined });
      // The question stands over the words from here on, so the list gives its room to them.
      setOpen(false);
      foldOverBox();
      focusBotBox(key);
    },
    onOpen: (check) => {
      const thread = checkThread(check);
      const item = deskAskItem(check.id);
      if (thread === conversation && item !== null) patch({ talkSeek: { thread: conversation!, item, press: Date.now() } });
      else if (thread !== null) openThread(bot.id, thread);
    },
    onMission: openMission,
    onRetry: async (check) => {
      if (check.thread === undefined) throw new Error(`check ${check.id} has no thread to go on`);
      const answer = await retryFromPhone(check.thread, check.since_unix_ms);
      return answer.ok ? answer : refused(answer.code);
    },
    onContinue: async (check, agent) => {
      if (check.thread === undefined) throw new Error(`check ${check.id} has no thread to go on`);
      const answer = await continueFromPhone(check.thread, check.since_unix_ms, agent);
      return answer.ok ? answer : refused(answer.code);
    },
    onResume: (id) => pressAutomation(id, "resume"),
    onMore: async (thread) => {
      const answer = await talkMoreFromPhone(thread);
      return answer.ok ? answer : refused(answer.code);
    },
    // A computer before `ask_fold` keeps no fold, so nothing is put away from here.
    onFold: askFolds ? (ids, status) => {
      if (status === "dismissed" && answering !== null && ids.includes(answering)) setBotDraft(key, { quote: undefined });
      // Brought back, they stand in the open list they were put away from.
      if (status === "open") setOpen(true);
      foldAsks(ids, status);
    } : undefined,
  };
  const tray = useChecksTray({ checks, more: bot.checks_more, conversation, folded: !open, onToggle: () => setOpen(!open), answering, agents, presses, size: "phone", fold: useOverBoxFold() });
  return { tray, own, answered: answered.length > 0 ? <div className="flex min-w-0 flex-col gap-sm px-lg pt-md pb-sm"><AnsweredHereMessages answered={answered} onThread={(thread) => openThread(bot.id, thread)} /></div> : null };
}
