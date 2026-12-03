// A Hide Bot thread's question to the operator (PRD Hide Bot 2 B18, B46): its agent asks with `hide thread ask`, and
// the card stands in the thread on the ask surface the approval card stands on, until the operator answers, across
// restarts. Who asks (Hide Bot, and the session it is about, whose chip goes there), the question, the agent's choices,
// then `세션으로 가기` and `직접 답하기` as words under them. An answer, a choice's words or the operator's own, goes to
// the thread as their reply; the core gives the agent the question with it. Once answered, or replaced by the agent's
// next question, the card folds to one dim line.

import { CornerDownLeftIcon, MessageCircleQuestionIcon } from "lucide-react";
import { useState } from "react";
import type { DeskSessionRef } from "../../desk";
import { DESK_ANSWER_MAX } from "../../desk";
import { useInterfaceTranslation } from "../../i18n/client";
import { composingKey } from "../../keys";
import type { DeskItem } from "../../snapshot";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { SessionChip } from "./session-chip";

export type DeskBotAsk = Extract<DeskItem, { kind: "ask" }>;

export function DeskBotAskCard({ item, onAnswer, onSession, defaultOwn }: {
  item: DeskBotAsk;
  /** Sends `text` as the thread's reply; false when the core refused it, so the card can be answered again. */
  onAnswer: (text: string) => Promise<boolean>;
  /** Opens the session the question is about beside the thread. */
  onSession: (paneId: string) => void;
  /** Opens with `직접 답하기`'s field already holding these words, for the gallery. */
  defaultOwn?: string;
}) {
  const { t } = useInterfaceTranslation();
  // A card with no choices opens its own field at once, without taking the box's focus.
  const [own, setOwn] = useState<string | null>(defaultOwn ?? (item.choices.length === 0 ? "" : null));
  const [pressed, setPressed] = useState(false);
  const [sending, setSending] = useState(false);
  if (item.answer || item.replaced) {
    const answer = item.answer;
    return (
      <p className="flex min-w-0 items-center gap-xs text-micro text-muted-foreground" title={item.question} data-desk-item="ask" data-desk-ask-card={answer ? "answered" : "replaced"} data-desk-ask-answer={answer ? (answer.choice === null ? "own" : String(answer.choice)) : undefined}>
        <MessageCircleQuestionIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
        <span className="shrink-0">{t(answer ? "desk.botAsk.answered" : "desk.botAsk.replaced")}</span>
        <span aria-hidden="true">·</span>
        <span className="min-w-0 truncate">{item.question}</span>
      </p>
    );
  }
  const session: DeskSessionRef | null = item.session ? { name: item.session.name, mark: null, agent_kind: null, pane_id: item.session.pane_id } : null;
  const answer = (text: string) => {
    const words = text.trim();
    if (sending || !words) return;
    setSending(true);
    void onAnswer(words).then((taken) => {
      if (!taken) setSending(false);
    });
  };
  return (
    <section className="flex min-w-0 flex-col gap-xs rounded-lg border border-warning/50 bg-warning/10 px-md py-sm" aria-label={t("desk.botAsk.title")} data-desk-item="ask" data-desk-ask-card="waiting">
      <p className="flex min-w-0 items-baseline gap-sm">
        <span className="shrink-0 text-micro font-semibold text-warning">{t("desk.botAsk.kind")}</span>
        <span className="min-w-0 shrink-0 font-medium text-foreground">{t("desk.botAsk.title")}</span>
        {session ? <span className="min-w-0 truncate text-caption" data-desk-ask-session="true"><SessionChip session={session} onPress={() => onSession(item.session!.pane_id)} /></span> : null}
      </p>
      <p className="min-w-0 whitespace-pre-wrap break-keep text-body text-foreground [overflow-wrap:anywhere]" data-desk-ask-question="true">{item.question}</p>
      {item.choices.length > 0 ? (
        <div className="flex flex-wrap items-center justify-end gap-xs pt-xxs">
          {item.choices.map((choice, at) => (
            <Button key={at} variant="secondary" size="sm" className="max-w-full" disabled={sending} data-desk-ask-choice={at} onClick={() => answer(choice)}>
              <span className="min-w-0 truncate">{choice}</span>
            </Button>
          ))}
        </div>
      ) : null}
      {own !== null ? (
        <div className="flex min-w-0 items-center gap-xs pt-xxs">
          <Input
            autoFocus={pressed}
            value={own}
            maxLength={DESK_ANSWER_MAX}
            disabled={sending}
            placeholder={t("desk.botAsk.ownPlaceholder")}
            aria-label={t("desk.botAsk.ownLabel")}
            data-desk-ask-own="true"
            onChange={(event) => setOwn(event.target.value)}
            onKeyDown={(event) => {
              if (composingKey(event)) return;
              if (event.key === "Enter") { event.preventDefault(); answer(own); }
              else if (event.key === "Escape" && item.choices.length > 0) { event.preventDefault(); event.stopPropagation(); setOwn(null); }
            }}
          />
          <Button variant="secondary" size="sm" disabled={sending || !own.trim()} data-desk-ask-send="true" onClick={() => answer(own)}>
            {t("desk.botAsk.send")}<CornerDownLeftIcon aria-hidden="true" />
          </Button>
        </div>
      ) : null}
      {session || own === null ? (
        <div className="flex flex-wrap items-center justify-end gap-sm">
          {session ? <Button variant="text" size="inline" className="text-caption" data-desk-ask-go="true" onClick={() => onSession(item.session!.pane_id)}>{t("desk.botAsk.session")}</Button> : null}
          {own === null ? <Button variant="text" size="inline" className="text-caption" disabled={sending} data-desk-ask-own-open="true" onClick={() => { setPressed(true); setOwn(""); }}>{t("desk.botAsk.own")}</Button> : null}
        </div>
      ) : null}
    </section>
  );
}
