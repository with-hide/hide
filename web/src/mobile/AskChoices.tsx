// The choices of a question and the 답하기 that sends the marked one, wherever the phone asks: an agent's own question in its
// conversation (`AskCard`) and a mission's over its steps (`MissionDetail`). A press marks a choice and sends nothing; none is marked
// beforehand, the recommended one says so in words. The desktop's conversation draws the same ask as rows with a radio (`size` left out).

import { Button } from "../components/ui/button";
import { PRESS_DIM, PRESS_FADE } from "../components/ui/press";
import { RadioGroup, RadioGroupItem } from "../components/ui/radio-group";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { Unfold } from "../components/ui/unfold";

export type AskChoice = { id: string; label: string; note: string | null; recommended: boolean };

export function AskChoices({ size, name, choices, picked, disabled, dimmed = false, answer, onPick }: {
  size?: "phone";
  /** The question, as a screen reader names the choices. */
  name: string;
  choices: readonly AskChoice[];
  picked: string | null;
  disabled: boolean;
  /** Choices to read only: they are picked elsewhere. */
  dimmed?: boolean;
  /** Sends the marked choice; null where nothing more is sent from here. */
  answer: { disabled: boolean; onAnswer: (id: string) => void } | null;
  onPick: (id: string) => void;
}) {
  const { t } = useInterfaceTranslation();
  const phone = size === "phone";
  const send = answer ? (
    <Button
      variant={picked !== null ? "default" : "secondary"}
      className={cn("min-h-(--size-touch-target)", phone && "mt-md w-full rounded-lg text-body font-semibold")}
      disabled={answer.disabled || picked === null}
      data-phone-ask-send="true"
      onClick={() => picked !== null && answer.onAnswer(picked)}
    >
      {t("mobile.ask.answer")}
    </Button>
  ) : null;
  return (
    <div className={cn("flex min-w-0 flex-col", !phone && "gap-sm")}>
      {choices.length ? (
        <RadioGroup value={picked ?? ""} onValueChange={onPick} disabled={disabled} className={phone ? "gap-sm" : "gap-xs"} aria-label={name}>
          {choices.map(({ id, label, note, recommended }) => (
            <label
              key={id}
              className={cn(
                "flex min-h-(--size-touch-target) min-w-0 text-body",
                dimmed || (phone && disabled && picked === null) ? "opacity-(--opacity-secondary)" : "cursor-pointer",
                phone
                  ? cn("relative items-center gap-md rounded-lg px-lg py-md font-medium has-[:focus-visible]:ring-1 has-[:focus-visible]:ring-ring", PRESS_FADE, PRESS_DIM, picked === id ? "bg-foreground font-semibold text-background" : "bg-secondary")
                  : cn("items-start gap-sm rounded-md border px-md py-sm", picked === id ? "border-primary bg-accent" : "border-border"),
              )}
            >
              {/* On the phone the row's fill says which is marked, and the radio is there for a screen reader and the keys. */}
              <RadioGroupItem value={id} className={phone ? "absolute inset-0 size-full opacity-0 disabled:opacity-0" : "mt-xxs shrink-0"} data-phone-ask-choice={id} />
              <span className="flex min-w-0 flex-1 flex-col">
                <span className="break-keep">{label}</span>
                {note ? <span className={cn("break-keep text-subhead", phone && picked === id ? "font-normal opacity-(--opacity-secondary)" : "font-normal text-muted-foreground")}>{note}</span> : null}
              </span>
              {recommended ? (
                <span className={cn("shrink-0", phone ? cn("text-micro font-normal", picked === id ? "opacity-(--opacity-secondary)" : "text-muted-foreground") : "rounded-full bg-secondary px-sm text-caption font-semibold text-subtle-foreground")} data-phone-ask-recommended="true">
                  {t("mobile.ask.recommended")}
                </span>
              ) : null}
            </label>
          ))}
        </RadioGroup>
      ) : null}
      {!send ? null : phone ? <Unfold open={picked !== null}>{send}</Unfold> : (
        <div className="flex min-w-0 flex-wrap items-center justify-end gap-sm">
          {picked !== null ? <span className="break-keep text-caption text-muted-foreground" data-phone-ask-hint="true">{t("mobile.ask.marked")}</span> : null}
          {send}
        </div>
      )}
    </div>
  );
}
