import type { DeskAgent, DeskAgentId, DeskSelection } from "../../desk";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { ThreadChoice } from "../../snapshot";
import { DeskAgentBar, type UnableAgent } from "./desk-composer";

/** What a switching bar sends: the agent picked, and its profile, model and effort when they were picked with it. */
export type SwitchPick = { agent: DeskAgentId; model?: string; effort?: string; profile?: string };

/** That the bar's agent takes over from the next message: before the desktop's bar, and under the phone's box, whose bar has no room for it. */
export function SwitchNext({ agent, className }: { agent: string; className?: string }) {
  const { t } = useInterfaceTranslation();
  return <span className={cn("min-w-0 truncate text-muted-foreground", className)} data-desk-switch-next={agent}>{t("desk.switch.next")}</span>;
}

/**
 * A thread's and the room's agent bar, the desktop's and the phone's at its size (mission-163): the agent, its profile, model
 * and effort the next turn runs on. Another agent picked here waits for the next turn and the thread moves once its session
 * opened (`DeskThreadPage.switch`), so the bar shows that pick behind `다음 메시지부터`, and a model or effort picked
 * meanwhile goes with it; picking the thread's own agent again drops the wait (`desk_select`).
 */
export function SwitchAgentBar({ agents, unable: given, current, waiting, choice, usage = null, size = "desktop", open = null, onLoadModels, onSwitch, onModel, onEffort }: {
  agents: readonly DeskAgent[];
  /** The added agents its menu lists dimmed (`DeskAgentBar`, which reads the core's when not given). */
  unable?: readonly UnableAgent[];
  /** The thread's own agent, profile, model and effort. */
  current: DeskSelection;
  /** Another agent chosen for the next turn; null while none waits. */
  waiting: DeskSelection | null;
  choice?: ThreadChoice;
  usage?: Parameters<typeof DeskAgentBar>[0]["usage"];
  size?: "desktop" | "phone";
  /** A menu drawn open, for the gallery and a test. */
  open?: "agent" | "model" | "effort" | null;
  onLoadModels?: Parameters<typeof DeskAgentBar>[0]["onLoadModels"];
  onSwitch: (pick: SwitchPick) => void;
  onModel: (model: string) => void;
  onEffort: (effort: string) => void;
}) {
  const shown = waiting?.agent ? waiting : null;
  const selection = shown ?? current;
  const keep = (over: Partial<SwitchPick>): SwitchPick => ({
    agent: shown!.agent!,
    ...(shown!.model ? { model: shown!.model } : {}),
    ...(shown!.effort ? { effort: shown!.effort } : {}),
    ...(shown!.profile ? { profile: shown!.profile } : {}),
    ...over,
  });
  return (
    <span className="flex min-w-0 items-center gap-xs" data-desk-switch={shown?.agent ?? undefined}>
      {shown && size !== "phone" ? <SwitchNext agent={shown.agent!} className="text-micro" /> : null}
      <DeskAgentBar
        size={size}
        agents={agents}
        unable={given}
        selection={selection}
        choice={shown ? undefined : choice}
        usage={usage}
        open={open}
        onLoadModels={onLoadModels}
        onAgent={(agent, profile) => onSwitch({ agent, profile })}
        onModel={(model) => (shown ? onSwitch(keep({ model })) : onModel(model))}
        onEffort={(effort) => (shown ? onSwitch(keep({ effort })) : onEffort(effort))}
      />
    </span>
  );
}
