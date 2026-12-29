import { ChoiceSelect } from "../components/agent-picker";
import { modelChoices, type AiItem } from "../hideAi";
import { useInterfaceTranslation } from "../i18n/client";

/** `알아서` in the menu; no agent names a model so. */
const AUTO = "hide:auto";

/**
 * The model one Hide AI item is asked with, for Runs on and each fallback:
 * the start menus' own list. An empty stored model runs the item's default,
 * and only an agent that can be asked without a model goes back to it. With
 * nothing else to choose the menu is off. With `onAuto`, an item that is asked
 * by name offers `알아서` first, which is what an item nobody picked for has
 * (`picked` false): Hide then asks each piece of work of the model that fits.
 */
export function HideAiModel({ item, model, label, picked = true, onChoose, onAuto, ...marks }: { item: AiItem; model: string; label: string; picked?: boolean; onChoose: (model: string) => void; onAuto?: () => void } & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  const choices = item.missing ? [] : modelChoices(item, model);
  if (onAuto && !item.cli_default && !item.missing) {
    return (
      <ChoiceSelect
        label={label}
        value={picked ? model : AUTO}
        byDefault={null}
        options={[{ id: AUTO, label: t("hideAi.modelAuto") }, ...choices.map((id) => ({ id, label: item.model_labels?.[id] ?? id }))]}
        clears={false}
        onChange={(next) => (next === AUTO || next === null ? onAuto() : onChoose(next))}
        className="w-(--size-settings-control-w)"
        {...marks}
      />
    );
  }
  const byDefault = item.cli_default_model ?? null;
  const shown = model || byDefault;
  const back = item.cli_default && model !== "";
  return (
    <ChoiceSelect
      label={label}
      placeholder={t("hideAi.model")}
      value={model || null}
      byDefault={byDefault}
      options={choices.map((id) => ({ id, label: item.model_labels?.[id] ?? id }))}
      clears={item.cli_default}
      disabled={!back && choices.every((id) => id === shown)}
      onChange={(next) => onChoose(next ?? "")}
      className="w-(--size-settings-control-w)"
      {...marks}
    />
  );
}
