// The model of an agent that has no list to choose from, typed as its CLI knows it: one line, with why there is no list and
// what an empty line means under it. Whether a surface draws it follows from the list's state alone (`catalog.state`
// "unavailable"), never from which agent it is. The desktop opens it from the closed model menu (`ModelNameSelect`); the
// phone's page draws the line itself (`mobile/AgentChoice.tsx`). The name goes to the agent as typed, less the spaces around
// it, and the agent says in its pane when it does not know it.

import type { TFunction } from "i18next";
import { useId, useState } from "react";
import type { ModelCatalog } from "../agentPicker";
import { useInterfaceTranslation } from "../i18n/client";
import { composingKey } from "../keys";
import { cn } from "../lib/utils";
import { Input } from "./ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "./ui/popover";
import { SelectButton } from "./ui/select";

/** The longest model name a start takes (`hide_agent_adapter::valid_model`). */
const MAX_MODEL_NAME = 80;

/** Why there is no list to choose from. */
export function noListReason(catalog: Extract<ModelCatalog, { state: "unavailable" }>, t: TFunction<"translation">): string {
  return catalog.reason === null ? t("agentPicker.catalogEmpty") : t("agentPicker.catalogUnavailable", { reason: catalog.reason });
}

/** The line itself: each letter typed is chosen at once, trimmed, and an empty line is the agent's own default (null). `onDone` is an Enter. */
export function ModelNameField({ model, reason, onChange, onDone, size = "default" }: { model: string | null; reason: string; onChange: (model: string | null) => void; onDone?: () => void; size?: "default" | "phone" }) {
  const { t } = useInterfaceTranslation();
  const note = useId();
  const [typed, setTyped] = useState(model ?? "");
  // The words as typed stand while they say the chosen model; a model chosen elsewhere takes their place.
  const shown = typed.trim() === (model ?? "") ? typed : (model ?? "");
  const phone = size === "phone";
  return (
    <div className="flex min-w-0 flex-col gap-xs">
      <Input
        value={shown}
        placeholder={t("agentPicker.modelDefault")}
        aria-label={t("common.model")}
        aria-describedby={note}
        maxLength={MAX_MODEL_NAME}
        autoComplete="off"
        autoCorrect="off"
        autoCapitalize="none"
        spellCheck={false}
        enterKeyHint="done"
        className={phone ? "min-h-(--size-touch-target) text-title" : undefined}
        onChange={(event) => {
          setTyped(event.target.value);
          onChange(event.target.value.trim() || null);
        }}
        onKeyDown={(event) => {
          if (event.key !== "Enter" || composingKey(event)) return;
          event.preventDefault();
          if (onDone) onDone();
          else event.currentTarget.blur();
        }}
        data-agent-model-name="true"
      />
      <div id={note} className={cn("break-keep text-muted-foreground", phone ? "text-body" : "text-caption")}>
        <p data-agent-model-reason="true">{reason}</p>
        <p>{t("agentPicker.modelNameHint")}</p>
      </div>
    </div>
  );
}

/** The closed model menu that opens to that line. `onClose` is told once the line closed, for a surface that keeps a choice only when it is made. */
export function ModelNameSelect({ label, model, reason, disabled = false, onChange, onClose, variant, className, ...marks }: { label: string; model: string | null; reason: string; disabled?: boolean; onChange: (model: string | null) => void; onClose?: () => void; variant?: "default" | "ghost"; className?: string } & Record<`data-${string}`, string | undefined>) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const change = (next: boolean) => {
    setOpen(next);
    if (!next) onClose?.();
  };
  return (
    <Popover open={open} onOpenChange={change}>
      <PopoverTrigger asChild>
        <SelectButton variant={variant} empty={model === null} disabled={disabled} aria-label={label} className={cn("w-auto min-w-0", className)} {...marks}>
          {model ?? t("agentPicker.modelDefault")}
        </SelectButton>
      </PopoverTrigger>
      <PopoverContent align="start" className="w-(--size-picker-popover)" data-agent-model-line="true">
        <ModelNameField model={model} reason={reason} onChange={onChange} onDone={() => change(false)} />
      </PopoverContent>
    </Popover>
  );
}
