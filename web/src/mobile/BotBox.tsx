// The box a bot's room and a thread write in (PRD Hide Bot 2 B36): its words
// are kept per box on this phone until the core took them, so a lost
// connection, a closed page or a refusal keeps them; out of reach the box
// waits as the agent's reply bar does, and a refusal says why under it. On a
// computer that takes them it attaches files as the reply bar does, with the
// reply bar's own parts and uploads (`Attachments.tsx`, `uploads.ts`).

import type { ReactNode } from "react";
import { agentProductName } from "../agentAdapters";
import { PhoneContextMeter } from "../components/desk/context-meter";
import { DeskAgentBar } from "../components/desk/desk-composer";
import type { DeskSelection } from "../desk";
import { deskChosenAgent, deskSendRefusal } from "../deskBox";
import { useInterfaceTranslation } from "../i18n/translator";
import { AttachButton, ComposerFiles, FileNoticeLine } from "./Attachments";
import { attachPicked, pickFiles } from "./pickFiles";
import { boxKey, botSendFits, selectBot, sendBot, type BotBox } from "./botThreads";
import { Composer } from "./layout";
import type { DeskAgent, DeskAgentId, DeskContextUsage } from "../snapshot";
import type { PhoneBot } from "./protocol";
import { setBotDraft, usePhone } from "./store";
import { attachIn, removeFile, retryFile, useBoxFiles } from "./uploads";

type T = ReturnType<typeof useInterfaceTranslation>["t"];

/** A send's refusal in words: the phone's for the way there, the desktop's own (`deskSendRefusal`) for what the core refused. */
export function botRefusalText(code: string, agent: string | null, t: T): string {
  switch (code) {
    case "offline":
      return t("mobile.bots.refusal.offline");
    case "in_flight":
    case "uncertain":
      return t("mobile.bots.refusal.inFlight");
    case "unanswered_full":
      return t("mobile.bots.refusal.unansweredFull");
    case "busy":
      return t("mobile.bots.refusal.busy");
    case "gone":
    case "thread_not_found":
    case "desk_bot_unknown":
      return t("mobile.bots.refusal.gone");
    case "desk_off":
      return t("mobile.bots.refusal.off");
    default:
      return deskSendRefusal(code, agent ? agentProductName(agent) : null, t);
  }
}

/**
 * An agent the phone knows by its id and the names of its model and effort alone, from a computer that takes no
 * pick from the phone: the bar shows them, each saying it changes on the desktop.
 */
function namedAgent(id: DeskAgentId, model: string | null, effort: string | null): DeskAgent {
  const named = (label: string | null) => (label === null ? [] : [{ id: label, label }]);
  return { id, label: agentProductName(id), state: "ready", detail: null, signed_in: null, login_command: "", models: named(model), efforts: named(effort) };
}

/**
 * The agent bar a bot's box carries, the desktop's own (`DeskAgentBar`) at the phone's size (operator 2026-12-07,
 * mission-135): a room's picks the agent, its profile, model and effort the bot's next post takes; a thread's keeps
 * its agent. `pickFirst` is the desktop's judgment (`deskChosenAgent`): with no agent chosen the box asks for one
 * before a send. A computer that takes no pick from the phone sends no agents: its bar shows the names alone.
 */
export function useBotBar(target: { bot: PhoneBot } | { thread: number; agent: DeskAgentId | null; selection: DeskSelection | null }): { bar: ReactNode; pickFirst: boolean } {
  const { t } = useInterfaceTranslation();
  const agents = usePhone((s) => s.bots?.agents);
  if ("bot" in target) {
    const { bot } = target;
    if (agents && bot.selection) {
      const pickFirst = deskChosenAgent(bot.selection, agents) === undefined;
      const selection = pickFirst ? { ...bot.selection, agent: null } : bot.selection;
      return {
        pickFirst,
        bar: <DeskAgentBar size="phone" agents={agents} selection={selection} pickFirst={pickFirst} onAgent={(agent, profile) => selectBot({ bot: bot.id, agent, profile })} onModel={(model) => selectBot({ bot: bot.id, model })} onEffort={(effort) => selectBot({ bot: bot.id, effort })} />,
      };
    }
    if (!bot.agent) return { bar: null, pickFirst: false };
    return { pickFirst: false, bar: <DeskAgentBar size="phone" agents={[namedAgent(bot.agent, bot.model, bot.effort)]} selection={{ agent: bot.agent, model: bot.model, effort: bot.effort }} still={t("mobile.bots.modelHint")} onAgent={nothing} onModel={nothing} onEffort={nothing} /> };
  }
  const { thread, selection } = target;
  if (agents && selection) {
    // A thread whose agent the computer no longer offers draws no bar, as the desktop's does not.
    if (deskChosenAgent(selection, agents) === undefined) return { bar: null, pickFirst: false };
    return {
      pickFirst: false,
      bar: <DeskAgentBar size="phone" fixed agents={agents} selection={selection} onAgent={(_, profile) => selectBot({ thread, profile })} onModel={(model) => selectBot({ thread, model })} onEffort={(effort) => selectBot({ thread, effort })} />,
    };
  }
  if (!target.agent) return { bar: null, pickFirst: false };
  return { pickFirst: false, bar: <DeskAgentBar size="phone" agents={[namedAgent(target.agent, null, null)]} selection={{ agent: target.agent, model: null, effort: null }} still={t("mobile.bots.modelHint")} onAgent={nothing} onModel={nothing} onEffort={nothing} /> };
}

const nothing = () => undefined;

/** A bot's box; a thread's draws its session's context share before send, as the desktop's reply box does, with the amounts as its name since a phone has no hover (`PhoneContextMeter`). */
export function BotBoxComposer({ box, placeholder, label, agent = null, bar = null, pickFirst = false, context = null }: { box: BotBox; placeholder: string; label: string; agent?: string | null; /** The box's agent bar (`useBotBar`), under its words as on the desktop. */ bar?: ReactNode; /** No agent chosen: the line under the box asks for one and nothing is sent until one is. */ pickFirst?: boolean; context?: DeskContextUsage | null }) {
  const { t } = useInterfaceTranslation();
  const key = boxKey(box);
  const text = usePhone((s) => s.botDrafts[key] ?? "");
  const sending = usePhone((s) => s.botSending?.box === key);
  const busy = usePhone((s) => s.botSending !== null);
  const refusal = usePhone((s) => (s.botRefusal?.box === key ? s.botRefusal.code : null));
  const connected = usePhone((s) => s.connected);
  // A computer that takes a bot's files offers the `+` on a post's and a reply's box; a card's answer is words alone.
  const takesFiles = usePhone((s) => s.takesFiles && s.sentFiles) && box.kind !== "answer";
  const { files, notice: fileNotice } = useBoxFiles(key);
  const filesReady = files.every((file) => file.state === "ready");
  const tooLong = (text.length > 0 || files.length > 0) && !botSendFits(box, text, files.length);
  const notice = tooLong ? t("mobile.bots.refusal.tooLong") : refusal ? botRefusalText(refusal, agent, t) : null;
  return (
    <footer className="phone-safe-bottom shrink-0 border-t border-border bg-background px-lg pt-sm" data-phone-bot-box={key}>
      <div className="pb-md">
        {takesFiles ? (
          <>
            <ComposerFiles files={files} onRemove={removeFile} onRetry={retryFile} />
            <FileNoticeLine notice={fileNotice} />
          </>
        ) : null}
        <Composer
          value={text}
          onChange={(value) => setBotDraft(key, value)}
          onSubmit={() => sendBot(box, text)}
          lines
          placeholder={placeholder}
          disabled={!connected}
          trail={context ? <PhoneContextMeter usage={context} /> : null}
          lead={takesFiles ? <AttachButton disabled={!connected} onPick={() => { attachIn(key); void pickFiles().then(attachPicked); }} /> : undefined}
          sendDisabled={!connected || busy || pickFirst || (text.trim().length === 0 && files.length === 0) || !filesReady || tooLong}
          input={{ "aria-label": label, "aria-invalid": tooLong || undefined, "data-phone-bot-input": key }}
          send={{ "data-phone-bot-send": sending ? "sending" : "true" }}
        />
        {bar ? <div className="flex min-w-0 justify-end pt-xs">{bar}</div> : null}
      </div>
      {notice ? (
        <p role="alert" className="-mt-sm pb-md text-body text-destructive" data-phone-bot-refusal={tooLong ? "too_long" : (refusal ?? undefined)}>
          {notice}
        </p>
      ) : pickFirst ? (
        <p role="status" className="-mt-sm pb-md text-body text-muted-foreground" data-phone-bot-pick="true">{t("desk.composer.pickAgent")}</p>
      ) : null}
    </footer>
  );
}
