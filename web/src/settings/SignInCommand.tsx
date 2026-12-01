import type { Actions } from "../actions";
import { agentSignIn } from "../agentAdapters";
import { useInterfaceTranslation } from "../i18n/client";
import { FixCommand } from "./FixCommand";

/**
 * The command that signs an agent in, from its definition, where to run it and
 * with Copy, as the GitHub row shows `gh auth login`; then what to do once it
 * runs. Nothing for an agent whose definition declares no sign-in, so the
 * caller keeps its own sentence.
 */
export function SignInCommand({ agent, machine, actions }: { agent: string; machine: string | null; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const signIn = agentSignIn(agent);
  if (!signIn) return null;
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xxs" data-sign-in-command={agent} data-sign-in-on={machine ?? "here"}>
      <span className="text-body text-muted-foreground">{machine ? t("settings.fixOn", { machine }) : t("githubReason.fixHere")}</span>
      <FixCommand command={signIn.run} what={`${agent} sign-in command`} actions={actions} data-sign-in-run="true" />
      {signIn.then ? (
        <span className="text-body text-muted-foreground" data-sign-in-then="true">
          {t("settings.signInThen")} <code className="font-mono text-foreground">{signIn.then}</code>
        </span>
      ) : null}
    </span>
  );
}
