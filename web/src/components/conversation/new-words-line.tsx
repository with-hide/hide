import { useInterfaceTranslation } from "../../i18n/translator";
import { RuleLine } from "./rule-line";

/** Stands over the first words that came since the person last had the conversation in sight (the phone, mission-186): a session's and a bot's alike. */
export function NewWordsLine() {
  const { t } = useInterfaceTranslation();
  return (
    <div className="px-lg py-md" data-conversation-new-words="true">
      <RuleLine align="center" className="text-body font-normal">{t("conversation.newWords")}</RuleLine>
    </div>
  );
}
