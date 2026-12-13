// The operator's answer to a mission's question, as one line of a Hide Bot thread's conversation (mission-149):
// `M148 물음: <question> → 나: <answer>`, where the core wrote it, so it stands in time order among the thread's items.
// While the mission still holds that answer, where it is stands on the same line (`보냄 · 차례 기다림`,
// `Conductor가 읽는 중`, `전달 확인 안 됨` with `다시 보내기`, `지금 보내기`). The desktop's thread and the phone's draw this
// one part; each screen hands in where its press goes and the answer's state as its own store holds it.

import { CheckIcon, CircleAlertIcon } from "lucide-react";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import type { AnswerView } from "../../missionAnswer";
import { missionNumber } from "../../missions";
import { KindIcon } from "../kind-mark";
import { Button } from "../ui/button";
import { RowOverlayButton } from "../ui/row-button";

/** What the line says: the mission, its question in its own words, the answer, and the question's key. */
export type MissionAnswerText = { mission: string; question: string; answer: string; key: number };

/**
 * Where the screen holds the answer now and what a press does: `sent` while the mission holds the answer under this
 * question's key (the screen's `answerView`), else null; `unreachable` greys out `다시 보내기`. With no `onOpen` the
 * line presses nothing (a mission the screen does not hold).
 */
export type MissionAnswerLook = {
  sent: AnswerView["sent"];
  unreachable: boolean;
  onOpen?: () => void;
  onResend?: () => void;
  onNow?: () => void;
  /** Why the screen's last press on this line did not reach the core (the phone's hided refused it, or it was offline), in the screen's words. */
  failure?: string | null;
};

/** A mission's name on the line: `M148`, or its id for a mission of another shape (the line holds no title). */
function missionName(id: string): string {
  return missionNumber(id) ?? id;
}

export function MissionAnswerLine({ answer, look, size = "compact" }: { answer: MissionAnswerText; look: MissionAnswerLook | null; size?: "compact" | "phone" }) {
  const { t } = useInterfaceTranslation();
  const mission = missionName(answer.mission);
  const sent = look?.sent ?? null;
  const whole = t("desk.thread.mission.answerLine", { mission, question: answer.question, answer: answer.answer });
  const text = size === "phone" ? "text-body" : "text-caption";
  return (
    <div
      className={cn("relative flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xxs rounded-xs px-xs py-xxs", text, size === "phone" ? "min-h-(--size-touch-target)" : null)}
      title={whole}
      data-desk-item="mission_answer"
      data-mission-answer={answer.mission}
      data-mission-answer-state={sent?.state ?? "settled"}
    >
      {look?.onOpen ? <RowOverlayButton aria-label={whole} reach={size === "phone" ? "touch" : "row"} onClick={look.onOpen} data-mission-answer-open="true" /> : null}
      <span className="pointer-events-none relative flex min-w-0 flex-1 basis-(--size-flow-title) flex-wrap items-center gap-xs">
        <KindIcon kind="mission" className="size-(--size-icon-sm)" />
        <span className="shrink-0 whitespace-nowrap text-muted-foreground">{t("desk.thread.mission.asked", { mission })}</span>
        <span className="min-w-0 break-keep wrap-anywhere text-muted-foreground" data-mission-answer-question="true">{answer.question}</span>
        <span className="shrink-0 whitespace-nowrap text-muted-foreground">{t("desk.thread.mission.me")}</span>
        <span className="min-w-0 break-keep wrap-anywhere font-medium text-foreground" data-mission-answer-text="true">{answer.answer}</span>
      </span>
      {look?.onOpen && !sent?.line ? <span className="pointer-events-none relative shrink-0 text-muted-foreground underline">{t("desk.thread.mission.map")}</span> : null}
      {sent?.line ? (
        <span className="pointer-events-none relative flex min-w-0 items-center gap-xs text-muted-foreground" data-mission-answer-sent={sent.line}>
          {sent.line === "delivered" ? <CheckIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-mission-done" /> : <CircleAlertIcon aria-hidden="true" className={cn("size-(--size-icon-sm) shrink-0", sent.line === "unreadable" ? "text-mission-failed" : "text-mission-hold")} />}
          <span className="min-w-0 break-keep">{t(sent.word)}</span>
          {sent.line === "unconfirmed" && look?.onResend ? <Button variant="text-link" size="inline" className="pointer-events-auto" disabled={look.unreachable} onClick={look.onResend} data-mission-answer-resend="true">{t("mission.banner.resend")}</Button> : null}
          {sent.canNow && look?.onNow ? <Button variant="text-link" size="inline" className="pointer-events-auto" onClick={look.onNow} data-mission-answer-now="true">{t("mission.banner.now")}</Button> : null}
        </span>
      ) : null}
      {look?.failure ? <span role="alert" className="relative min-w-0 basis-full break-keep text-mission-failed" data-mission-answer-failure="true">{look.failure}</span> : null}
    </div>
  );
}
