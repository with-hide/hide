// Where the agent compacted its conversation (operator 2026-12-04): one gray divider, `대화를 요약함`, between the
// messages it kept and the ones after it. A session beside Desk, a pane's conversation mode, a Hide Bot thread and the
// phone draw it through this part; it says nothing more, no count, no summary and nothing to press.

import { useInterfaceTranslation } from "../../i18n/translator";
import { RuleLine } from "./rule-line";

export function CompactionLine() {
  const { t } = useInterfaceTranslation();
  return (
    <RuleLine align="center" data-conversation-compaction="true">
      {t("conversation.compacted")}
    </RuleLine>
  );
}
