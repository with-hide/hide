import { useState } from "react";
import type { Actions } from "./actions";
import { AgentMark } from "./AgentMark";
import { itemLeftWord } from "./components/agent-picker";
import { AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "./components/ui/alert-dialog";
import { Button } from "./components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuTrigger } from "./components/ui/dropdown-menu";
import type { StartItem } from "./agentProfiles";
import { useInterfaceTranslation } from "./i18n/client";
import { requireInterfaceLanguage } from "./i18n/locale";
import { continueAccounts, limitOpensAt, limitWords } from "./limitStop";
import type { AgentRow } from "./snapshot";
import { useShellStore } from "./store";

/** What the row of an agent at its usage limit says (`limitWords`); null for any other agent. */
export function useLimitWords(agent: AgentRow | undefined): string | null {
  const { t, i18n } = useInterfaceTranslation();
  const rest = useShellStore((state) => (agent?.limit_stop ? state.rest : null));
  const usage = useShellStore((state) => (agent?.limit_stop ? state.usage : null));
  if (!agent?.limit_stop) return null;
  const now = Date.now();
  return limitWords(t, requireInterfaceLanguage(i18n.language), agent, limitOpensAt(rest, usage, agent, now), now);
}

/**
 * `이어하기` on an agent its account's usage limit stopped (docs/ui-behavior/pane-asks.md): the other accounts of its
 * agent on its machine with what each has left, and the one picked takes the conversation over in the same pane. The
 * first time a conversation goes to an account Hide asks, since what the agent read goes there with it. Nothing is
 * drawn with no other account to go to.
 */
export function ContinueElsewhere({ agent, actions }: { agent: AgentRow | undefined; actions: Actions }) {
  return agent?.limit_stop && agent.limit_stop.elsewhere.length > 0 ? <ContinueMenu agent={agent} known={agent.limit_stop.known} actions={actions} /> : null;
}

function ContinueMenu({ agent, known, actions }: { agent: AgentRow; known: readonly string[]; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const rest = useShellStore((state) => state.rest);
  const usage = useShellStore((state) => state.usage);
  const [asking, setAsking] = useState<StartItem | null>(null);
  const others = continueAccounts(rest, usage, agent, Date.now());
  const go = (item: StartItem) => actions.continueAgent(agent.pane_id, item.profile);
  const accountName = (item: StartItem) => item.name ?? t("agentProfiles.builtIn");
  const name = asking ? accountName(asking) : "";
  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button size="sm" className="pointer-events-auto shrink-0" onMouseDown={(event) => event.preventDefault()} data-pane-continue={agent.pane_id}>{t("agents.continue.action")}</Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" data-pane-continue-menu={agent.pane_id}>
          <DropdownMenuLabel>{t("agents.continue.accounts")}</DropdownMenuLabel>
          {others.map((item) => (
            <DropdownMenuItem key={item.profile} onSelect={() => (known.includes(item.profile) ? go(item) : setAsking(item))} trailing={itemLeftWord(t, item.left)} data-pane-continue-to={item.profile}>
              <AgentMark kind={item.kind} profile={item.name} />
              {accountName(item)}
            </DropdownMenuItem>
          ))}
        </DropdownMenuContent>
      </DropdownMenu>
      <AlertDialog open={asking !== null} onOpenChange={(open) => { if (!open) setAsking(null); }}>
        <AlertDialogContent data-pane-continue-ask={agent.pane_id}>
          <AlertDialogHeader>
            <AlertDialogTitle>{t("agents.continue.ask", { name })}</AlertDialogTitle>
            <AlertDialogDescription>{t("agents.continue.askNote", { name })}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t("common.cancel")}</AlertDialogCancel>
            <AlertDialogAction variant="default" onClick={() => { if (asking) go(asking); }}>{t("agents.continue.action")}</AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
