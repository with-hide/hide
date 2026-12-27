import { ChoiceSelect } from "../components/agent-picker";
import { modelChoices, type AiItem } from "../hideAi";
import { useInterfaceTranslation } from "../i18n/client";

/**
 * The model one Hide AI item is asked with, for Runs on and each fallback:
 * the start menus' own list. An empty stored model runs the item's default,
 * and only an agent that can be asked without a model goes back to it. With
 * nothing else to choose the menu is off.
 */
export function HideAiModel({ item, model, label, onChoose, ...marks }: { item: AiItem; model: string; label: string; onChoose: (model: string) => void } & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  const choices = item.missing ? [] : modelChoices(item, model);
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
