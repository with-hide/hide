// The box a bot's conversation, a thread and a new thread write in (PRD Hide Bot 2 B36): its words
// are kept per box on this phone until the core took them, so a lost
// connection, a closed page or a refusal keeps them; out of reach the box
// waits as the agent's reply bar does, and a refusal says why under it. On a
// computer that takes them it attaches files as the reply bar does, with the
// reply bar's own parts and uploads (`Attachments.tsx`, `uploads.ts`). In an app with its own speech recognition it
// dictates and talks (docs/ui-behavior/voice-input.md, On the phone) with the desktop box's voice parts at the phone's size.

import { useEffect, type ReactNode } from "react";
import { TalkButton, TalkSheet } from "../components/desk/voice-parts";
import { hasOwnVoice } from "../voice/dictation";
import { talkBusy, talkPhase } from "../voice/talk";
import { agentProductName } from "../agentAdapters";
import { PhoneContextMeter } from "../components/desk/context-meter";
import { agentContinues, ContinueWith } from "../components/desk/continue-with";
import { DeskAgentBar } from "../components/desk/desk-composer";
import { useMinuteClock } from "../components/elapsed";
import { limitStands, limitWords } from "../deskLimit";
import { SwitchAgentBar, SwitchNext } from "../components/desk/switch-bar";
import { QuoteBand, withQuote } from "../components/desk/post-menu";
import type { DeskSelection } from "../desk";
import { deskBoxSends, deskChosenAgent, deskSendRefusal } from "../deskBox";
import { answeredThread } from "../deskQuote";
import type { TalkBotFace } from "../deviceBots";
import { withParticle } from "../i18n/particle";
import { useInterfaceTranslation } from "../i18n/translator";
import { AttachButton, ComposerFiles, FileNoticeLines } from "./Attachments";
import { DictateButton, DictationBox, DictationLine, usePhoneDictation } from "./Dictation";
import { pickInto } from "./pickFiles";
import { standsWithBox, takeOff } from "./giveBack";
import { boxKey, botSendFits, loadBotModels, selectBot, sendBot, talkBot, type BotBox } from "./botThreads";
import { Composer } from "./layout";
import { BoxFoot, OverBox } from "./TalkRoom";
import { BotPicks, useTakesWords } from "./BotPicks";
import type { DeskAgent, DeskAgentId, DeskContextUsage, DeskLimit, DeskThreadBlocked, ThreadChoice } from "../snapshot";
import type { PhoneBot } from "./protocol";
import { sentFull } from "./later";
import { outOfReach, setBotDraft, usePhone } from "./store";
import { filesMayGo, retryFile, useBoxFiles } from "./uploads";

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
    case "files_gone":
      return t("mobile.input.filesGone");
    case "not_kept":
      return t("mobile.input.notKept");
    case "stop_unsent":
      return t("mobile.input.stopUnsent");
    case "attachment_lost":
      return t("mobile.input.attachmentLost");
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
export function useBotBar(target: { bot: PhoneBot } | { /** The bot of another device that leads the thread, whose agent is set there. */ away: TalkBotFace; agent: DeskAgentId | null; selection: DeskSelection | null } | { thread: number; agent: DeskAgentId | null; selection: DeskSelection | null; choice?: ThreadChoice; switch?: DeskSelection }): BotBar {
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
        bar: <DeskAgentBar size="phone" agents={agents} onLoadModels={(agent, profile) => loadBotModels(agent, profile, bot.id)} selection={selection} pickFirst={pickFirst} onAgent={(agent, profile) => selectBot({ bot: bot.id, agent, profile })} onModel={(model) => selectBot({ bot: bot.id, model })} onEffort={(effort) => selectBot({ bot: bot.id, effort })} />,
      };
    }
    if (!bot.agent) return OLDER;
    return { ...OLDER, bar: <DeskAgentBar size="phone" agents={[namedAgent(bot.agent, bot.model, bot.effort)]} selection={{ agent: bot.agent, model: bot.model, effort: bot.effort }} still={t("mobile.bots.modelHint")} onAgent={nothing} onModel={nothing} onEffort={nothing} /> };
  }
  if ("away" in target) {
    const { away, agent, selection } = target;
    if (!agent) return OLDER;
    const model = selection?.model ?? null;
    const effort = selection?.effort ?? null;
    return { ...OLDER, bar: <DeskAgentBar size="phone" agents={agents?.some((one) => one.id === agent) ? agents : [namedAgent(agent, model, effort)]} selection={{ agent, model, effort }} still={t("deviceBot.bar.still", { name: away.name, device: away.device ?? "" })} onAgent={nothing} onModel={nothing} onEffort={nothing} /> };
  }
  const { thread, choice } = target;
  // Another agent picked for the thread's next turn shows in its place (mission-163), on a computer that takes it.
  const waiting = switches && target.switch?.agent ? target.switch : null;
  const selection = waiting ?? target.selection;
  if (agents && selection) {
    // A thread whose agent the computer no longer offers draws no bar, as the desktop's does not.
    const chosen = deskChosenAgent(selection, agents);
    if (chosen === undefined) return { bar: null, pickFirst: false, sends: false };
    return {
      pickFirst: false,
      sends: deskBoxSends(chosen),
      next: waiting?.agent ?? null,
      bar: switches ? (
        <SwitchAgentBar
          size="phone" agents={agents} onLoadModels={loadBotModels} current={target.selection ?? selection} waiting={waiting} choice={choice}
          onSwitch={(pick) => selectBot({ thread, ...pick })} onModel={(model) => selectBot({ thread, model })} onEffort={(effort) => selectBot({ thread, effort })}
        />
      ) : (
        <DeskAgentBar size="phone" fixed agents={agents} onLoadModels={loadBotModels} selection={selection} choice={choice} onAgent={(_, profile) => selectBot({ thread, profile })} onModel={(model) => selectBot({ thread, model })} onEffort={(effort) => selectBot({ thread, effort })} />
      ),
    };
  }
  if (!target.agent) return OLDER;
  return { ...OLDER, bar: <DeskAgentBar size="phone" agents={[namedAgent(target.agent, null, null)]} selection={{ agent: target.agent, model: null, effort: null }} still={t("mobile.bots.modelHint")} onAgent={nothing} onModel={nothing} onEffort={nothing} /> };
}

/** A box's bar, and what it decides before a send: whether it asks for an agent (`pickFirst`) and whether send goes (`sends`); `next`, the agent it shows that takes over from the next message. */
type BotBar = { bar: ReactNode; pickFirst: boolean; sends: boolean; next?: DeskAgentId | null };

/** A computer that takes no pick from the phone decides a send itself: the box sends, and says its refusal. */
const OLDER: BotBar = { bar: null, pickFirst: false, sends: true };

const nothing = () => undefined;

/**
 * The voice key of a bot's box, or null where it does not dictate: an app without its own recognizer (the hosted site, an
 * older app), and a card's answer, whose words go to the card.
 */
export function phoneVoiceKey(box: BotBox): string | null {
  return box.kind === "answer" || !hasOwnVoice() ? null : `phone:${boxKey(box)}`;
}

/** Whether a bot's box talks: the bot's conversation and a thread, not a new thread started from a message. */
const TALKS: ReadonlySet<BotBox["kind"]> = new Set(["talk", "post", "reply"]);

/**
 * Gives the keyboard to box `box`: within the press, as a phone's browser raises it for nothing later. A press in a sheet (`inSheet`)
 * gives it again a frame later, once the sheet let go of it; any other press does not, as the person may have left the box by then.
 */
export function focusBotBox(box: string, inSheet = false): void {
  const give = () => [...document.querySelectorAll<HTMLElement>("[data-phone-bot-input]")].find((field) => field.dataset.phoneBotInput === box)?.focus();
  give();
  if (inSheet) requestAnimationFrame(give);
}

const NO_AGENTS: readonly DeskAgent[] = [];

/**
 * A bot's box. Its agent bar stands in the row under its words, and its session's context share at the left under the box, with the
 * amounts as its name since a phone has no hover (`PhoneContextMeter`).
 *
 * While `blocked` holds it up it is never a dead end (contract, Q-5): what is written waits on the computer and goes once, the line
 * under it says why and that a sign-in is done there, since the phone opens no terminal, and `다른 에이전트로 이어 가기` goes on
 * with another agent, with what waits (`waiting`) and what the box holds. With neither, the next message goes with the pick.
 */
export function BotBoxComposer({ box, placeholder, label, agent = null, bar = null, pickFirst = false, sends = true, takesOver = null, context = null, tray = null, blocked = null, limit: stoppedAt, agents = NO_AGENTS, waiting = false, busy: answering = false, onStop, stopping = false }: { box: BotBox; placeholder: string; label: string; agent?: string | null; /** What stands over the box (`ThreadAsks`), as over the desktop's, in a place of its own (`OverBox`). */ tray?: ReactNode; /** The box's agent bar (`useBotBar`), in the row under its words. */ bar?: ReactNode; /** No agent chosen: the line under the box asks for one and nothing is sent until one is. */ pickFirst?: boolean; /** Whether send goes now (`useBotBar`): it waits while the chosen agent takes no message. */ sends?: boolean; /** The bar's agent, where it takes over from the next message. */ takesOver?: DeskAgentId | null; context?: DeskContextUsage | null; /** What holds the conversation's agent up, that only a person can undo. */ blocked?: DeskThreadBlocked | null; /** The usage limit its agent's last turn stopped at. */ limit?: DeskLimit; /** The agents another can be picked from; none from a computer that takes no pick from the phone. */ agents?: readonly DeskAgent[]; /** Messages wait on the computer for the block to lift. */ waiting?: boolean; /** The conversation answers now (its turn runs, or messages wait): talk mode's 답하는 중. */ busy?: boolean; /** ■ beside send while the conversation's turn runs, as the agent's reply bar has it; send then puts the words in the waiting line. */ onStop?: () => void; /** ■ was pressed and is on its way. */ stopping?: boolean }) {
  const { t, i18n } = useInterfaceTranslation();
  const key = boxKey(box);
  const draft = usePhone((s) => s.botDrafts[key]);
  const text = draft?.text ?? "";
  const quote = draft?.quote ?? null;
  const sending = usePhone((s) => s.botSending?.box === key);
  // A message waits for the one before it by itself; what is drawn nowhere meanwhile (`sendBot`) waits in the box.
  const full = usePhone((s) => box.kind !== "post" && sentFull(s, key));
  const posting = usePhone((s) => box.kind === "post" && s.botSending !== null);
  const busy = full || posting;
  const refused = usePhone((s) => (s.botRefusal?.box === key ? s.botRefusal.code : null));
  const away = usePhone(outOfReach);
  // A computer that takes a bot's files offers the `+` on a message's box; a card's answer is words alone.
  const takesFiles = usePhone((s) => s.takesFiles && s.sentFiles) && box.kind !== "answer";
  const { files, notices } = useBoxFiles(key);
  const refusal = refused ?? (draft?.unsent && standsWithBox(draft.unsent, text, files) ? draft.unsent : null);
  // The agent picked to go on with while nothing was there to send: the next message goes with it, unless its own came back first.
  const picked = draft?.next ?? null;
  const next = agentContinues(blocked) ? picked : null;
  useEffect(() => {
    if (picked !== null && blocked === null) setBotDraft(key, { next: undefined });
  }, [picked, blocked, key]);
  const stuck = blocked !== null && next === null;
  // Who takes the words once they name a bot with `@`, said before they go (mission-194, M7).
  const takesIt = useTakesWords(box, draft);
  const says = text.trim().length > 0 || files.length > 0;
  const words = quote && says ? withQuote(quote, t, i18n.language, text) : text;
  const tooLong = says && !botSendFits(box, words, files.length);
  const name = agent ? agentProductName(agent) : null;
  const notice = tooLong ? t("mobile.bots.refusal.tooLong") : full && says ? t("mobile.kept.full") : refusal ? botRefusalText(refusal, agent, t) : null;
  // What is said in a conversation or a thread waits for the link on this phone, its files too (`later.ts`); with another agent picked for it, it does not.
  const keeps = box.kind !== "post" && box.kind !== "answer";
  const waits = keeps && next === null;
  const linked = usePhone((s) => s.connected);
  const filesReady = filesMayGo(files, linked || !waits);
  const now = useMinuteClock();
  // Past its agent's limit the box still sends; another agent goes on with the message that turn was cut in.
  const limit = limitStands(stoppedAt, now) ? stoppedAt : null;
  const offered = (limit && !limit.fixed) || agentContinues(blocked) ? <ContinueWith size="phone" agents={agents} current={limit?.agent ?? agent} onPick={(id) => { if (!says && !waiting && !limit) { setBotDraft(key, { next: id }); return focusBotBox(key); } sendBot(box, says ? words : "", draft, id); }} /> : null;
  const nextName = next === null ? null : (agents.find((one) => one.id === next)?.label ?? agentProductName(next) ?? next);
  // Dictation fills the box after what is written, unsent; talk sends each turn itself, marked spoken.
  const voiceKey = phoneVoiceKey(box);
  const dictation = usePhoneDictation(voiceKey, () => usePhone.getState().botDrafts[key]?.text ?? "", (next) => setBotDraft(key, { text: next }), TALKS.has(box.kind) ? talkBot(box) : undefined);
  const talking = dictation?.talk ?? null;
  const talkingNow = talking !== null;
  // Said of the agent the bar names, so it goes with the bar.
  const comes = blocked || dictation?.session ? null : takesOver;
  useEffect(() => {
    if (answering && talkingNow && voiceKey) talkBusy(voiceKey);
  }, [answering, talkingNow, voiceKey]);
  return (
    <>
    <OverBox>{tray}</OverBox>
    <BoxFoot data-phone-bot-box={key}>
      <div className="pb-md">
        {quote ? <div className="pb-sm"><QuoteBand quote={quote} size="phone" onRemove={() => setBotDraft(key, { quote: undefined })} /></div> : null}
        {takesFiles ? (
          <>
            <ComposerFiles files={files} onRemove={takeOff} onRetry={retryFile} />
            <FileNoticeLines notices={notices} />
          </>
        ) : null}
        <BotPicks box={box} boxKey={key} draft={draft} />
        <div className="relative min-w-0">
        {dictation?.session ? <DictationBox dictation={dictation} /> : (
        <Composer
          value={text}
          onChange={(value) => {
            dictation?.typed();
            setBotDraft(key, { text: value });
          }}
          onSubmit={() => sendBot(box, words, draft, next)}
          lines
          placeholder={stuck ? t("desk.talk.blockedWrite") : quote?.asks !== undefined ? t("desk.asks.write") : placeholder}
          disabled={false}
          away={away}
          keeps={keeps}
          lead={takesFiles ? <AttachButton disabled={away} onPick={() => pickInto(key)} /> : undefined}
          bar={blocked ? undefined : bar}
          sendDisabled={(away && !waits) || busy || !(sends || blocked !== null) || !says || !filesReady || tooLong}
          trail={dictation ? <DictateButton dictation={dictation} /> : undefined}
          sendPlace={dictation?.talks && !says && !stuck && !away && sends ? <TalkButton size="phone" chord={null} onPress={dictation.talkPress} /> : undefined}
          input={{
            onFocus: dictation?.warm,
            "aria-label": label,
            "aria-invalid": tooLong || undefined,
            "data-phone-bot-input": key,
          }}
          send={{ "data-phone-bot-send": sending ? "sending" : "true", ...(stuck ? { "aria-label": t("desk.talk.sendWaits") } : {}) }}
          onStop={onStop}
          stopping={stopping}
        />
        )}
        </div>
        {context || blocked || limit || comes ? (
          <div className="flex min-w-0 items-center gap-sm pt-xs">
            {context ? <PhoneContextMeter usage={context} /> : null}
            {comes ? <SwitchNext agent={comes} className="text-caption" /> : null}
            {blocked || limit ? offered : null}
          </div>
        ) : null}
      </div>
      {dictation ? <TalkSheet phase={talking ? talkPhase(talking.state, talking.session, answering || sending) : null} line={dictation.spoken} onEnd={dictation.endTalk} /> : null}
      {notice ? (
        <p role="alert" className="-mt-sm pb-md text-body text-destructive" data-phone-bot-refusal={tooLong ? "too_long" : (refusal ?? undefined)}>
          {notice}
        </p>
      ) : dictation?.spoken ? (
        <DictationLine dictation={dictation} className="-mt-sm pb-md" />
      ) : answeredThread(quote) !== null ? (
        <p role="status" className="-mt-sm pb-md text-body text-muted-foreground" data-phone-bot-goes-to={answeredThread(quote)}>{t("desk.asks.goesTo", { thread: answeredThread(quote)! })}</p>
      ) : nextName !== null ? (
        <p role="status" className="-mt-sm pb-md text-body text-muted-foreground" data-phone-bot-next={next}>{t("desk.talk.continuesNext", { agent: withParticle(nextName, "toward", i18n.language) })}</p>
      ) : blocked ? (
        <p role="status" className="-mt-sm pb-md text-body break-keep text-warning" data-phone-bot-blocked={blocked}>{t(`desk.talk.blocked.${blocked}`, { agent: name ?? "" })}{blocked === "signed_out" ? ` · ${t("mobile.bots.signInThere")}` : null}</p>
      ) : limit ? (
        <p role="status" className="-mt-sm pb-md text-body break-keep text-warning" data-phone-bot-limit={limit.agent}>{limitWords(limit, now, t, i18n.language)}</p>
      ) : takesIt !== null ? (
        <p role="status" className="-mt-sm pb-md text-body text-muted-foreground" data-phone-bot-takes="true">{takesIt}</p>
      ) : pickFirst ? (
        <p role="status" className="-mt-sm pb-md text-body text-muted-foreground" data-phone-bot-pick="true">{t("desk.composer.pickAgent")}</p>
      ) : null}
    </BoxFoot>
    </>
  );
}
