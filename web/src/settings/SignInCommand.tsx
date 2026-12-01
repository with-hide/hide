import type { Actions } from "../actions";
import { agentSignIn } from "../agentAdapters";
import { useInterfaceTranslation } from "../i18n/client";
import { FixCommand } from "./FixCommand";

/**
 * The command that signs an agent in, from its definition, where to run it and
 * with Copy, as the GitHub row shows `gh auth login`. Nothing for an agent
 * whose definition declares no sign-in, so the caller keeps its own sentence.
 */
export function SignInCommand({ agent, machine, actions }: { agent: string; machine: string | null; actions: Pick<Actions, "copyText"> }) {
  const { t } = useInterfaceTranslation();
  const command = agentSignIn(agent);
  if (!command) return null;
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xxs" data-sign-in-command={agent} data-sign-in-on={machine ?? "here"}>
      <span className="text-body text-muted-foreground">{machine ? t("settings.fixOn", { machine }) : t("githubReason.fixHere")}</span>
      <FixCommand command={command} what={`${agent} sign-in command`} actions={actions} data-sign-in-run="true" />
    </span>
  );
}
