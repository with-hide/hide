// Where a blocked box goes on (contract, Q-5: never a dead end), the desktop's box and the phone's alike: which blocks another
// agent can take over from, and the agents that can start now.

import { useInterfaceTranslation } from "../../i18n/client";
import type { DeskAgent, DeskThreadBlocked } from "../../snapshot";
import { cn } from "../../lib/utils";
import { AgentItemLabel } from "../agent-picker";
import { Button } from "../ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "../ui/dropdown-menu";

/** Why a conversation's or a thread's agent cannot go on that another agent can take over from (contract, Q-5). */
const CONTINUES: ReadonlySet<DeskThreadBlocked> = new Set<DeskThreadBlocked>(["signed_out", "agent_off", "not_installed"]);

export const agentContinues = (blocked: DeskThreadBlocked | null): boolean => blocked !== null && CONTINUES.has(blocked);

/** The agents that can take a message now, but `current`. */
export const readyAgents = (agents: readonly DeskAgent[], current: string | null): readonly DeskAgent[] => agents.filter((one) => one.id !== current && one.state === "ready" && one.signed_in !== false);

/**
 * `다른 에이전트로 이어 가기` in a blocked conversation's or thread's box (contract, Q-5): the agents that can start now; a pick goes on with
 * that one, which reads the conversation so far, and sends what waited and the words in the box. Nothing is switched by
 * itself, and with no agent to pick it is not offered. `phone`: each press a finger's height. `ask`: the first answer of a
 * question in `확인할 것`, drawn as one.
 */
export function ContinueWith({ agents, current, size = "desktop", look = "link", disabled = false, onPick }: { agents: readonly DeskAgent[]; current: string | null; size?: "desktop" | "phone"; look?: "link" | "ask"; disabled?: boolean; onPick: (agent: DeskAgent["id"]) => void }) {
  const { t } = useInterfaceTranslation();
  const ready = readyAgents(agents, current);
  if (ready.length === 0) return null;
  const phone = size === "phone";
  return (
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger asChild>
        {look === "ask"
          ? <Button variant="ask" size="sm" className={cn("max-w-full", phone && "min-h-(--size-touch-target)")} disabled={disabled} data-desk-talk-continue="true"><span className="min-w-0 truncate">{t("desk.talk.continueWith")}</span></Button>
          : <Button variant="text-link" size="inline" className={cn("min-w-0 truncate", phone ? "min-h-(--size-touch-target) text-body" : "text-caption")} disabled={disabled} data-desk-talk-continue="true">{t("desk.talk.continueWith")}</Button>}
      </DropdownMenuTrigger>
      {/* The box takes the cursor for the words that go with the pick, not the menu's button. */}
      <DropdownMenuContent align="start" side="top" className="min-w-(--size-tab-preferred)" onCloseAutoFocus={(event) => event.preventDefault()}>
        {ready.map((one) => <DropdownMenuItem key={one.id} className={cn(phone && "min-h-(--size-touch-target)")} onSelect={() => onPick(one.id)} data-desk-talk-continue-with={one.id}><AgentItemLabel kind={one.id} label={one.label} profile={null} className="truncate" /></DropdownMenuItem>)}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
