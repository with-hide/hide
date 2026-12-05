// The box a bot's room and a thread write in (PRD Hide Bot 2 B36): its words
// are kept per box on this phone until the core took them, so a lost
// connection, a closed page or a refusal keeps them; out of reach the box
// waits as the agent's reply bar does, and a refusal says why under it.

import type { ReactNode } from "react";
import { agentProductName } from "../agentAdapters";
import { PhoneContextMeter } from "../components/desk/context-meter";
import { useInterfaceTranslation } from "../i18n/translator";
import { boxKey, botSendFits, sendBot, type BotBox } from "./botThreads";
import { Composer } from "./layout";
import type { DeskContextUsage } from "../snapshot";
import { setBotDraft, usePhone } from "./store";

type T = ReturnType<typeof useInterfaceTranslation>["t"];

/** A send's refusal in words: the desktop's for what the core refused, the phone's for the way there. */
export function botRefusalText(code: string, agent: string | null, t: T): string {
  switch (code) {
    case "desk_posts_full":
    case "desk_queued_full":
    case "desk_thread_blocked":
    case "desk_threads_unreadable":
    case "desk_ask_not_waiting":
      return t(`desk.send.${code}`);
    case "desk_command_left_out":
      return t("desk.send.desk_command_left_out", { agent: agent ? agentProductName(agent) : "" });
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
      return t("desk.send.failed");
  }
}

/** A bot's box; a thread's draws its session's context share before send, as the desktop's reply box does, with the amounts as its name since a phone has no hover (`PhoneContextMeter`). */
export function BotBoxComposer({ box, placeholder, label, agent = null, chip, context = null }: { box: BotBox; placeholder: string; label: string; agent?: string | null; chip?: ReactNode; context?: DeskContextUsage | null }) {
  const { t } = useInterfaceTranslation();
  const key = boxKey(box);
  const text = usePhone((s) => s.botDrafts[key] ?? "");
  const sending = usePhone((s) => s.botSending?.box === key);
  const busy = usePhone((s) => s.botSending !== null);
  const refusal = usePhone((s) => (s.botRefusal?.box === key ? s.botRefusal.code : null));
  const connected = usePhone((s) => s.connected);
  const tooLong = text.length > 0 && !botSendFits(box, text);
  const notice = tooLong ? t("mobile.bots.refusal.tooLong") : refusal ? botRefusalText(refusal, agent, t) : null;
  return (
    <footer className="phone-safe-bottom shrink-0 border-t border-border bg-background px-lg pt-sm" data-phone-bot-box={key}>
      {chip ? <div className="flex min-w-0 pb-sm">{chip}</div> : null}
      <div className="pb-md">
        <Composer
          value={text}
          onChange={(value) => setBotDraft(key, value)}
          onSubmit={() => sendBot(box, text)}
          lines
          placeholder={placeholder}
          disabled={!connected}
          trail={context ? <PhoneContextMeter usage={context} /> : null}
          sendDisabled={!connected || busy || text.trim().length === 0 || tooLong}
          input={{ "aria-label": label, "aria-invalid": tooLong || undefined, "data-phone-bot-input": key }}
          send={{ "data-phone-bot-send": sending ? "sending" : "true" }}
        />
      </div>
      {notice ? (
        <p role="alert" className="-mt-sm pb-md text-body text-destructive" data-phone-bot-refusal={tooLong ? "too_long" : (refusal ?? undefined)}>
          {notice}
        </p>
      ) : null}
    </footer>
  );
}
