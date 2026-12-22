import { MissionTakeOver } from "../MissionTakeOver";
import { MessageSquareIcon, SquareTerminalIcon, type LucideIcon } from "lucide-react";
import { useMemo } from "react";
import type { Actions } from "../actions";
import type { MessageKey } from "../i18n/catalogs";
import { rowBotFace } from "../deskBots";
import { BotFace } from "./bot-mark";
import { AgentMark } from "../AgentMark";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import { conductorLink, RunText, useRunWords } from "../missionParts";
import { conductorState, decisionAnswered, type ConductorState } from "../missions";
import { allAgents, agentsByPane } from "../paneAgents";
import type { Mission } from "../snapshot";
import { useShellStore } from "../store";
import { Button } from "./ui/button";

// The mission's Conductor under the map's head (PRD mission-tool D-04, B12,
// B13): its agent's mark, `Conductor`, the model its pane was launched with,
// its state, and `Conductor 열기`, which brings its pane forward with the keyboard
// in it, on whichever device it runs. An open mission no Conductor holds
// shows `Conductor 없음` and `지휘 다시 열기` instead, unless raises stand:
// the safety net card under it then says both. No record button: the task
// row and the Overview open the record.

const STATE_WORD: Record<Exclude<ConductorState, "gone" | "unknown">, MessageKey> = {
  working: "mission.conductor.state.working",
  deciding: "mission.conductor.state.deciding",
  resting: "mission.conductor.state.resting",
  asleep: "mission.conductor.state.asleep",
};

const STATE_TONE: Partial<Record<ConductorState, string>> = { working: "text-mission-working", deciding: "text-mission-hold" };

/**
 * The row under a work page's head that names who does the work: a mission's
 * Conductor, a plan's own session. One line of words on the page, with no box
 * of its own: the head above and the list below already set it apart.
 */
export const OWNER_ROW = "mx-md mb-sm flex min-w-0 items-center gap-sm text-body";

export function ConductorRow({ mission, actions }: { mission: Mission; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const thread = mission.conductor.thread;
  const bot = useShellStore((s) => thread ? rowBotFace(thread, s.desk) : null);
  if (thread && bot && mission.conductor.present) {
    const link = conductorLink(mission, actions, t);
    return (
      <div className={OWNER_ROW} data-mission-conductor="thread">
        <BotFace bot={bot} size="mark" />
        <span className="min-w-0 truncate font-semibold" title={bot.name}>{bot.name}</span>
        <span className="shrink-0 text-caption text-muted-foreground">{t("mission.threadNumber", { thread: thread.thread })}</span>
        <ConductorOpen icon={MessageSquareIcon} words={link.label} label={[link.label, bot.name, t("mission.threadNumber", { thread: thread.thread })].join(" · ")} onOpen={link.open} />
      </div>
    );
  }
  return <PaneConductor mission={mission} actions={actions} />;
}

/**
 * The way to whoever conducts the mission: a filled button with its icon and
 * its words, right after the names it opens, so it is not missed at the far
 * end of a wide page (operator decision 2026-12-22).
 */
function ConductorOpen({ icon: Icon, words, label, onOpen }: { icon: LucideIcon; words: string; label: string; onOpen: () => void }) {
  return (
    <Button size="sm" variant="secondary" className="ml-xs shrink-0" aria-label={label} onClick={onOpen} data-mission-conductor-open="true">
      <Icon aria-hidden="true" />
      {words}
    </Button>
  );
}

function PaneConductor({ mission, actions }: { mission: Mission; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const local = useShellStore((s) => s.agents);
  const remote = useShellStore((s) => s.rest?.status?.remote);
  const row = useMemo(() => agentsByPane(allAgents(local, remote)).get(mission.conductor.pane_id) ?? null, [local, remote, mission.conductor.pane_id]);
  const state = conductorState(mission, row);
  // Only the launch Hide proved for the Conductor's pane names its model, by the name its item's list shows; the plan names none for it.
  const run = useRunWords(mission, mission.conductor.pane_id, mission.device_id, null, mission.conductor.agent_kind);
  if (!state) return null;
  const frame = OWNER_ROW;
  if (state === "gone") {
    // With raises standing, the safety net card under it says there is no Conductor and holds 지휘 다시 열기, so this row steps aside.
    if (mission.safety_net) return null;
    return (
      <div className={frame} data-mission-conductor="gone">
        <span aria-hidden="true" className="size-(--size-agent-mark) shrink-0 rounded-full border border-dashed border-muted-foreground" />
        <span className="min-w-0 flex-1 truncate text-muted-foreground">{t("mission.noConductor")}</span>
        <MissionTakeOver mission={mission} actions={actions} />
      </div>
    );
  }
  const word = state === "unknown" ? null : t(STATE_WORD[state]);
  const words = t("mission.conductor.open");
  return (
    <div className={frame} data-mission-conductor={state}>
      <AgentMark kind={mission.conductor.agent_kind} profile={row?.profile} />
      <span className="shrink-0 font-semibold">{t("mission.conductor")}</span>
      <span className="flex min-w-0 items-center gap-xs text-caption text-muted-foreground">
        {run ? <RunText run={run} className="min-w-0 shrink" /> : null}
        {run && word ? <span aria-hidden="true" className="shrink-0">·</span> : null}
        {/* The decision's word stays in the operator's colour only while they owe the answer; once answered it is grey (B3). */}
        {word ? <span className={cn("shrink-0", state === "deciding" && decisionAnswered(mission) ? "text-muted-foreground" : STATE_TONE[state])} data-mission-conductor-state={state}>{word}</span> : null}
      </span>
      <ConductorOpen icon={SquareTerminalIcon} words={words} label={[words, run?.text, word].filter(Boolean).join(" · ")} onOpen={() => actions.openAgent(mission.conductor.pane_id)} />
    </div>
  );
}
