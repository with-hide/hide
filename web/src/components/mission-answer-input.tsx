import { PencilIcon } from "lucide-react";
import { useState } from "react";
import { useInterfaceTranslation } from "../i18n/translator";
import { composingKey } from "../keys";
import { ANSWER_LIMIT, writtenAnswer } from "../missionAnswer";
import { Button } from "./ui/button";
import { Input } from "./ui/input";

/** Decisions and gates send the same written answer. Only an explicit press to write takes focus from the current box. */
export function MissionAnswerInput({ disabled, onSend, toggle, alternative = !!toggle }: {
  disabled: boolean;
  alternative?: boolean;
  onSend: (text: string) => void;
  toggle?: { writing: boolean; setWriting: (writing: boolean) => void };
}) {
  const { t } = useInterfaceTranslation();
  const [draft, setDraft] = useState("");
  const [returnFocus, setReturnFocus] = useState(false);
  if (toggle && !toggle.writing) {
    return (
      <Button autoFocus={returnFocus} size="sm" variant="outline" disabled={disabled} onClick={() => toggle.setWriting(true)} data-mission-write="true">
        <PencilIcon aria-hidden="true" />{t("mission.banner.write")}
      </Button>
    );
  }
  const left = ANSWER_LIMIT - draft.length;
  return (
    <span className="flex w-full min-w-0 items-center gap-xs">
      <Input
        autoFocus={!!toggle}
        disabled={disabled}
        aria-label={t("mission.banner.input")}
        placeholder={t(alternative ? "mission.banner.other" : "mission.banner.write")}
        maxLength={ANSWER_LIMIT}
        value={draft}
        onChange={(event) => setDraft(event.target.value)}
        onKeyDown={(event) => {
          if (composingKey(event)) return;
          if (event.key === "Escape" && toggle) {
            event.preventDefault();
            event.stopPropagation();
            setReturnFocus(true);
            toggle.setWriting(false);
          } else if (event.key === "Enter") {
            event.preventDefault();
            const text = writtenAnswer(draft);
            if (text && !disabled) onSend(text);
          }
        }}
        className="h-(--size-control-sm)"
        data-mission-answer-input="true"
      />
      {draft ? <span className="shrink-0 text-caption text-muted-foreground tabular-nums" data-mission-answer-left={left}>
        {t("mission.banner.left", { count: left })}
      </span> : null}
    </span>
  );
}
