import { useState } from "react";
import type { Actions } from "./actions";
import { AgentMark } from "./AgentMark";
import { continueName } from "./agentRow";
import { itemLeftWord } from "./components/agent-picker";
import { AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "./components/ui/alert-dialog";
import { Button } from "./components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuSeparator, DropdownMenuTrigger } from "./components/ui/dropdown-menu";
import type { StartItem } from "./agentProfiles";
import { useInterfaceTranslation } from "./i18n/client";
import { requireInterfaceLanguage } from "./i18n/locale";
import { continueAccounts, continueAgents, limitOpensAt, limitWords } from "./limitStop";
import type { AgentLimitStop } from "./generated/snapshot";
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
 * agent on its machine, which take the conversation over as it is, then the other agents there, which read it and go
 * on, each with what it has left and in the same pane. The first time a conversation goes to one Hide asks, since what
 * the agent read goes there with it. Nothing is drawn with nowhere to go.
 */
export function ContinueElsewhere({ agent, actions }: { agent: AgentRow | undefined; actions: Actions }) {
  return agent?.limit_stop ? <ContinueMenu agent={agent} stop={agent.limit_stop} actions={actions} /> : null;
}

function ContinueMenu({ agent, stop, actions }: { agent: AgentRow; stop: AgentLimitStop; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const rest = useShellStore((state) => state.rest);
  const usage = useShellStore((state) => state.usage);
  const [asking, setAsking] = useState<StartItem | null>(null);
  const now = Date.now();
  const accounts = continueAccounts(rest, usage, agent, now);
  const agents = continueAgents(rest, usage, agent, now);
  if (accounts.length + agents.length === 0) return null;
  const other = (item: StartItem) => (item.kind === agent.agent_kind ? undefined : item.kind);
  const go = (item: StartItem) => actions.continueAgent(agent.pane_id, item.profile, other(item));
  const known = (item: StartItem) => (other(item) ? stop.known_agents?.includes(`${item.kind}/${item.profile}`) : stop.known.includes(item.profile));
  const name = asking ? continueName(t, { agent: other(asking), to: asking.name }) : "";
  const row = (item: StartItem, label: string, left: string | undefined) => (
    <DropdownMenuItem key={`${item.kind}/${item.profile}`} onSelect={() => (known(item) ? go(item) : setAsking(item))} trailing={left} data-pane-continue-to={other(item) ? `${item.kind}/${item.profile}` : item.profile}>
      <AgentMark kind={item.kind} profile={item.badge} />
      {label}
    </DropdownMenuItem>
  );
  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button size="sm" className="pointer-events-auto shrink-0" onMouseDown={(event) => event.preventDefault()} data-pane-continue={agent.pane_id}>{t("agents.continue.action")}</Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" data-pane-continue-menu={agent.pane_id}>
          {accounts.length > 0 ? <DropdownMenuLabel>{t("agents.continue.accounts")}</DropdownMenuLabel> : null}
          {accounts.map((item) => row(item, continueName(t, { to: item.name }), itemLeftWord(t, item.left)))}
          {accounts.length > 0 && agents.length > 0 ? <DropdownMenuSeparator /> : null}
          {agents.length > 0 ? <DropdownMenuLabel>{t("agents.continue.agents")}</DropdownMenuLabel> : null}
          {agents.map((item) => row(item, continueName(t, { agent: item.kind, to: item.name }), item.left === null ? undefined : itemLeftWord(t, item.left)))}
        </DropdownMenuContent>
      </DropdownMenu>
      <AlertDialog open={asking !== null} onOpenChange={(open) => { if (!open) setAsking(null); }}>
        <AlertDialogContent data-pane-continue-ask={agent.pane_id}>
          <AlertDialogHeader>
            <AlertDialogTitle>{t(asking && other(asking) ? "agents.continue.askAgent" : "agents.continue.ask", { name })}</AlertDialogTitle>
            <AlertDialogDescription>{t(asking && other(asking) ? "agents.continue.askAgentNote" : "agents.continue.askNote", { name })}</AlertDialogDescription>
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
