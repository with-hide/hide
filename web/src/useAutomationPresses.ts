import { useMemo } from "react";
import type { Actions } from "./actions";
import { callAutomations } from "./automationCall";
import type { AutoChange } from "./components/desk/auto-card";
import type { AutomationPresses, AutomationRowAction } from "./components/desk/glance-automations";
import { useShellStore } from "./store";

/**
 * What an automation card's presses do inside the room: the automation screen's actions, its 알림 and 끝 changed through its
 * edit call (a refusal is the core's to log; the card draws what the section then says), `고치기` as the edit window with
 * 지침 focused, and words put into the bot's box.
 */
export function useAutomationPresses(actions: Actions, bot: string): AutomationPresses {
  return useMemo(() => ({
    onAction: (id: string, action: AutomationRowAction) => (action === "edit" ? actions.editAutomation(id, "bot") : actions.automation(action, id)),
    onChange: (id: string, change: AutoChange) => {
      void callAutomations({ call: "edit", id, ...change }).then((answer) => {
        if (!answer.ok) useShellStore.getState().noteDiagnostic(`automation card change: ${answer.code}`);
      });
    },
    onEditTask: (id: string) => actions.editAutomation(id, "bot", true),
    onCompose: (text: string) => actions.deskCompose(bot, text),
  }), [actions, bot]);
}

