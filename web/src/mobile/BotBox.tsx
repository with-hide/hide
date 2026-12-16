// The box a bot's conversation, a thread and a new thread write in (PRD Hide Bot 2 B36): its words
// are kept per box on this phone until the core took them, so a lost
// connection, a closed page or a refusal keeps them; out of reach the box
// waits as the agent's reply bar does, and a refusal says why under it. On a
// computer that takes them it attaches files as the reply bar does, with the
// reply bar's own parts and uploads (`Attachments.tsx`, `uploads.ts`).

import { useEffect, useState, type ReactNode } from "react";
import { agentProductName } from "../agentAdapters";
import { PhoneContextMeter } from "../components/desk/context-meter";
import { agentContinues, ContinueWith } from "../components/desk/continue-with";
import { DeskAgentBar } from "../components/desk/desk-composer";
import { postHead, QuoteBand } from "../components/desk/post-menu";
import type { DeskSelection } from "../desk";
import { deskBoxSends, deskChosenAgent, deskSendRefusal } from "../deskBox";
import { quotedText } from "../deskQuote";
import { withParticle } from "../i18n/particle";
import { useInterfaceTranslation } from "../i18n/translator";
import { AttachButton, ComposerFiles, FileNoticeLine } from "./Attachments";
import { attachPicked, pickFiles } from "./pickFiles";
import { boxKey, botSendFits, selectBot, sendBot, type BotBox } from "./botThreads";
import { Composer } from "./layout";
import type { DeskAgent, DeskAgentId, DeskContextUsage, DeskThreadBlocked, ThreadChoice } from "../snapshot";
import type { PhoneBot } from "./protocol";
import { setBotDraft, usePhone } from "./store";
import { removeFile, retryFile, useBoxFiles } from "./uploads";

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
    case "files_changed":
      return t("mobile.bots.refusal.filesChanged");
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
 * its agent and shows what its session ran with by the session bar's rule (`choice`). `pickFirst` and `sends` are the desktop's judgments (`deskChosenAgent`, `deskBoxSends`): with no agent chosen
 * the box asks for one before a send, and with one the core takes no message to now send waits, the bar saying why. A
 * computer that takes no pick from the phone sends no agents: its bar shows the names alone.
 */
export function useBotBar(target: { bot: PhoneBot } | { thread: number; agent: DeskAgentId | null; selection: DeskSelection | null; choice?: ThreadChoice; switch?: DeskSelection }): BotBar {
  const { t } = useInterfaceTranslation();
  const agents = usePhone((s) => s.bots?.agents);
  const switches = usePhone((s) => s.switches);
  if ("bot" in target) {
    const { bot } = target;
    if (agents && bot.selection) {
      const chosen = deskChosenAgent(bot.selection, agents);
      const pickFirst = chosen === undefined;
      const selection = pickFirst ? { ...bot.selection, agent: null } : bot.selection;
      return {
        pickFirst,
        sends: deskBoxSends(chosen),
        bar: <DeskAgentBar size="phone" agents={agents} selection={selection} pickFirst={pickFirst} onAgent={(agent, profile) => selectBot({ bot: bot.id, agent, profile })} onModel={(model) => selectBot({ bot: bot.id, model })} onEffort={(effort) => selectBot({ bot: bot.id, effort })} />,
      };
    }
    if (!bot.agent) return OLDER;
    return { ...OLDER, bar: <DeskAgentBar size="phone" agents={[namedAgent(bot.agent, bot.model, bot.effort)]} selection={{ agent: bot.agent, model: bot.model, effort: bot.effort }} still={t("mobile.bots.modelHint")} onAgent={nothing} onModel={nothing} onEffort={nothing} /> };
  }
  const { thread, choice } = target;
  // Another agent picked for the thread's next turn shows in its place (mission-163), on a computer that takes it.
  const waiting = switches && target.switch?.agent ? target.switch : null;
  const selection = waiting ?? target.selection;
  if (agents && selection) {
    // A thread whose agent the computer no longer offers draws no bar, as the desktop's does not.
    const chosen = deskChosenAgent(selection, agents);
    if (chosen === undefined) return { bar: null, pickFirst: false, sends: false };
    // Another agent's model or effort is picked with it, so the wait keeps the whole pick.
    const keep = waiting ? { agent: waiting.agent ?? undefined, model: waiting.model ?? undefined, effort: waiting.effort ?? undefined, profile: waiting.profile ?? undefined } : {};
    return {
      pickFirst: false,
      sends: deskBoxSends(chosen),
      bar: switches ? (
        <span className="flex min-w-0 items-center gap-xs" data-desk-switch={waiting?.agent ?? undefined}>
          {waiting ? <span className="min-w-0 truncate text-caption text-muted-foreground" data-desk-switch-next={waiting.agent ?? ""}>{t("desk.switch.next")}</span> : null}
          <DeskAgentBar size="phone" agents={agents} selection={selection} choice={waiting ? undefined : choice} onAgent={(agent, profile) => selectBot({ thread, agent, profile })} onModel={(model) => selectBot({ thread, ...keep, model })} onEffort={(effort) => selectBot({ thread, ...keep, effort })} />
        </span>
      ) : (
        <DeskAgentBar size="phone" fixed agents={agents} selection={selection} choice={choice} onAgent={(_, profile) => selectBot({ thread, profile })} onModel={(model) => selectBot({ thread, model })} onEffort={(effort) => selectBot({ thread, effort })} />
      ),
    };
  }
  if (!target.agent) return OLDER;
  return { ...OLDER, bar: <DeskAgentBar size="phone" agents={[namedAgent(target.agent, null, null)]} selection={{ agent: target.agent, model: null, effort: null }} still={t("mobile.bots.modelHint")} onAgent={nothing} onModel={nothing} onEffort={nothing} /> };
}

/** A box's bar, and what it decides before a send: whether it asks for an agent (`pickFirst`) and whether send goes (`sends`). */
type BotBar = { bar: ReactNode; pickFirst: boolean; sends: boolean };

/** A computer that takes no pick from the phone decides a send itself: the box sends, and says its refusal. */
const OLDER: BotBar = { bar: null, pickFirst: false, sends: true };

const nothing = () => undefined;

/** Gives the keyboard to box `box`, once the sheet over it let go of it. */
export function focusBotBox(box: string): void {
  requestAnimationFrame(() => [...document.querySelectorAll<HTMLElement>("[data-phone-bot-input]")].find((field) => field.dataset.phoneBotInput === box)?.focus());
}

const NO_AGENTS: readonly DeskAgent[] = [];

/**
 * A bot's box. It draws its session's context share at the left under its words, across from the agent bar (drawing 14-4), with the
 * amounts as its name since a phone has no hover (`PhoneContextMeter`).
 *
 * While `blocked` holds it up it is never a dead end (contract, Q-5): what is written waits on the computer and goes once, the line
 * under it says why and that a sign-in is done there, since the phone opens no terminal, and `다른 에이전트로 이어 가기` goes on
 * with another agent, with what waits (`waiting`) and what the box holds. With neither, the next message goes with the pick.
 */
export function BotBoxComposer({ box, placeholder, label, agent = null, bar = null, pickFirst = false, sends = true, context = null, tray = null, blocked = null, agents = NO_AGENTS, waiting = false }: { box: BotBox; placeholder: string; label: string; agent?: string | null; /** The tray over a thread's box (`ThreadAsks`), directly over the field and tucked behind its top edge, as over the desktop's. */ tray?: ReactNode; /** The box's agent bar (`useBotBar`), under its words as on the desktop. */ bar?: ReactNode; /** No agent chosen: the line under the box asks for one and nothing is sent until one is. */ pickFirst?: boolean; /** Whether send goes now (`useBotBar`): it waits while the chosen agent takes no message. */ sends?: boolean; context?: DeskContextUsage | null; /** What holds the conversation's agent up, that only a person can undo. */ blocked?: DeskThreadBlocked | null; /** The agents another can be picked from; none from a computer that takes no pick from the phone. */ agents?: readonly DeskAgent[]; /** Messages wait on the computer for the block to lift. */ waiting?: boolean }) {
  const { t, i18n } = useInterfaceTranslation();
  const [composing, setComposing] = useState(false);
  const key = boxKey(box);
  const draft = usePhone((s) => s.botDrafts[key]);
  const text = draft?.text ?? "";
  const quote = draft?.quote ?? null;
  const sending = usePhone((s) => s.botSending?.box === key);
  const busy = usePhone((s) => s.botSending !== null);
  const refusal = usePhone((s) => (s.botRefusal?.box === key ? s.botRefusal.code : null));
  const connected = usePhone((s) => s.connected);
  // A computer that takes a bot's files offers the `+` on a message's box; a card's answer is words alone.
  const takesFiles = usePhone((s) => s.takesFiles && s.sentFiles) && box.kind !== "answer";
  const { files, notice: fileNotice } = useBoxFiles(key);
  const filesReady = files.every((file) => file.state === "ready");
  // The agent picked to go on with while nothing was there to send: the next message goes with it, unless its own came back first.
  const picked = draft?.next ?? null;
  const next = agentContinues(blocked) ? picked : null;
  useEffect(() => {
    if (picked !== null && blocked === null) setBotDraft(key, { next: undefined });
  }, [picked, blocked, key]);
  const stuck = blocked !== null && next === null;
  const says = text.trim().length > 0 || files.length > 0;
  const words = quote && says ? quotedText(quote, postHead(t, i18n.language, quote.who, quote.at_ms), text) : text;
  const tooLong = says && !botSendFits(box, words, files.length);
  const name = agent ? agentProductName(agent) : null;
  const notice = tooLong ? t("mobile.bots.refusal.tooLong") : refusal ? botRefusalText(refusal, agent, t) : null;
  const offered = blocked !== null && agentContinues(blocked) ? <ContinueWith size="phone" agents={agents} current={agent} onPick={(id) => { if (!says && !waiting) { setBotDraft(key, { next: id }); return focusBotBox(key); } sendBot(box, says ? words : "", draft, id); }} /> : null;
  const nextName = next === null ? null : (agents.find((one) => one.id === next)?.label ?? agentProductName(next) ?? next);
  return (
    <footer className="phone-safe-bottom shrink-0 border-t border-border bg-background px-lg pt-sm" data-phone-bot-box={key}>
      <div className="pb-md">
        {quote ? <div className="pb-sm"><QuoteBand quote={quote} size="phone" onRemove={() => setBotDraft(key, { quote: undefined })} /></div> : null}
        {takesFiles ? (
          <>
            <ComposerFiles files={files} onRemove={removeFile} onRetry={retryFile} />
            <FileNoticeLine notice={fileNotice} />
          </>
        ) : null}
        {composing ? null : tray}
        <div className="relative min-w-0">
        <Composer
          value={text}
          onChange={(value) => setBotDraft(key, { text: value })}
          onSubmit={() => sendBot(box, words, draft, next)}
          lines
          placeholder={stuck ? t("desk.talk.blockedWrite") : placeholder}
          disabled={!connected}
          lead={takesFiles ? <AttachButton disabled={!connected} onPick={() => { void pickFiles().then((picked) => attachPicked(key, picked)); }} /> : undefined}
          sendDisabled={!connected || busy || !(sends || blocked !== null) || !says || !filesReady || tooLong}
          input={{
            "aria-label": label,
            "aria-invalid": tooLong || undefined,
            "data-phone-bot-input": key,
            onFocus: () => setComposing(true),
            onBlur: () => setComposing(false),
          }}
          send={{ "data-phone-bot-send": sending ? "sending" : "true", ...(stuck ? { "aria-label": t("desk.talk.sendWaits") } : {}) }}
        />
        </div>
        {context || bar || blocked ? (
          <div className="flex min-w-0 items-center gap-sm pt-xs">
            {context ? <PhoneContextMeter usage={context} /> : null}
            {blocked ? offered : <div className="ml-auto flex min-w-0 justify-end">{bar}</div>}
          </div>
        ) : null}
      </div>
      {notice ? (
        <p role="alert" className="-mt-sm pb-md text-body text-destructive" data-phone-bot-refusal={tooLong ? "too_long" : (refusal ?? undefined)}>
          {notice}
        </p>
      ) : nextName !== null ? (
        <p role="status" className="-mt-sm pb-md text-body text-muted-foreground" data-phone-bot-next={next}>{t("desk.talk.continuesNext", { agent: withParticle(nextName, "toward", i18n.language) })}</p>
      ) : blocked ? (
        <p role="status" className="-mt-sm pb-md text-body break-keep text-warning" data-phone-bot-blocked={blocked}>{t(`desk.talk.blocked.${blocked}`, { agent: name ?? "" })}{blocked === "signed_out" ? ` · ${t("mobile.bots.signInThere")}` : null}</p>
      ) : pickFirst ? (
        <p role="status" className="-mt-sm pb-md text-body text-muted-foreground" data-phone-bot-pick="true">{t("desk.composer.pickAgent")}</p>
      ) : null}
    </footer>
  );
}
