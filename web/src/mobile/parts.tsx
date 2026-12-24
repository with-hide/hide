// The pieces a phone row and its detail share (PRD mobile-companion B20,
// B24): the status mark the desktop row draws, the provider mark, the
// task name, and the project · branch with the SSH device's chip.

import type { ReactNode } from "react";
import { AgentMark } from "../AgentMark";
import { StatusMark } from "../components/status-mark";
import { RevisitStarShape } from "../components/revisit-mark";
import { RowDevice } from "../components/session-row";
import { Badge } from "../components/ui/badge";
import { tileMonogram } from "../tileMonogram";
import { HumanTurnCopy, type CopyText } from "../components/human-turn-copy";
import { browserClipboard } from "../clipboard";
import { Button } from "../components/ui/button";
import { humanTurnText } from "../humanTurn";
import { useInterfaceTranslation } from "../i18n/client";
import { finishHumanTurn } from "./connection";
import type { Presence } from "./presence";
import { rowOpens, type PhoneAgent, type PhoneBot, type PhoneDevice } from "./protocol";
import { BotFace } from "./BotFace";
import { outOfReach, usePhone } from "./store";
import { cn } from "../lib/utils";
import { MissionChipFace, TONE_TEXT } from "../components/mission-tone";
import { chipWords, missionStalled, missionToneOf } from "../missions";
import type { PhoneMission } from "./protocol";

/** The phone's own clipboard, which Copy of a person's turn's place writes; a refusal is the log's. */
const clipboard = browserClipboard((message) => console.warn("phone.copy_failed", { message }));

/** Puts words on this phone's clipboard: a bot thread's message, a code block, as the desktop's copy does on its own. */
export const copyOnPhone: CopyText = (text, what) => clipboard.write(text, what);


/** The desktop row's mark for an agent; a read turn is dimmed as it is there, and a starred row waiting in 다시 볼 것 wears its ★ in the mark's place (PRD revisit-group D-03). */
export function AgentStatusMark({ agent }: { agent: PhoneAgent }) {
  if (agent.starred && agent.group === "revisit") return <RevisitStarShape slot data-phone-mark="star" />;
  if (agent.read) return <StatusMark mark="turn" read human={agent.human_turn != null} data-phone-mark="turn" />;
  return <StatusMark mark={agent.mark} human={agent.human_turn != null} className={(agent.mark === "turn" || agent.mark === "look") && !agent.emphasized ? "opacity-(--opacity-read-turn)" : undefined} data-phone-mark={agent.mark} />;
}

/**
 * A mission's chip on a list row, line one before the time as on the desktop: `!` for the operator's turn and `k/n`, in its
 * state's colour, edged in the warning colour while the operator's turn waits on a Hide Bot thread's row (`edge`), as the
 * desktop's chip is. With `onOpen` it is its own press over the row, in a touch target, opening the mission (a thread's row,
 * which stands for the mission, mission-147); without, the row is the press, as a Conductor's row is.
 */
export function MissionRowChip({ mission, turn, edge = false, onOpen }: { mission: PhoneMission; turn: boolean; edge?: boolean; onOpen?: (mission: string) => void }) {
  const { t } = useInterfaceTranslation();
  const chip = (
    <PhoneChip aria-hidden="true" raised={edge && turn} className={cn("shrink-0 font-mono", TONE_TEXT[missionToneOf(mission.status, turn, missionStalled(mission))])} data-phone-row-mission={mission.id} data-phone-row-mission-turn={turn ? "true" : undefined}>
      <MissionChipFace turn={turn} delay={false} status={mission.status} counts={chipWords(mission).counts} icon="size-(--size-icon)" />
    </PhoneChip>
  );
  if (!onOpen) return chip;
  return (
    <Button variant="ghost" className="pointer-events-auto relative -my-sm h-auto min-h-(--size-touch-target) shrink-0 px-none py-none font-normal hover:bg-transparent" aria-label={`${t("mission.chip.open")} · ${mission.title}`} data-phone-row-mission-open={mission.id} onClick={(event) => { event.stopPropagation(); onOpen(mission.id); }}>
      {chip}
    </Button>
  );
}

/**
 * The phone's one chip, in the desktop chip's shape (a small-cornered fill): the children chip, a mission's and a pull request's
 * on the list and the detail all wear it, each with the face the desktop draws inside (`TreeChipFace`, `MissionChipFace`, the PR
 * mark). Its border shows only when a child asks the operator (`raised`); the caller makes it a press.
 */
export function PhoneChip({ raised = false, className, children, ...data }: { raised?: boolean; className?: string; children: ReactNode } & Record<`data-${string}`, string | undefined>) {
  return (
    <span className={cn("flex min-w-0 shrink-0 items-center gap-xxs rounded-xs border bg-secondary px-xs py-xxs text-body font-normal", raised ? "border-warning/60" : "border-transparent", className)} {...data}>
      {children}
    </span>
  );
}

/** What leads an agent's row and its detail's title: the status mark and the agent's logo, as the desktop's row draws them (mission-131). */
export function AgentLead({ agent, here = true }: { agent: PhoneAgent; here?: boolean }) {
  const conductor = useOpensBot(agent, here);
  return (
    <>
      <AgentStatusMark agent={agent} />
      {conductor ? <span className="flex shrink-0" data-phone-conductor-bot={conductor.id}><BotFace bot={conductor} size="mark" /></span> : <AgentMark kind={agent.agent_kind} />}
    </>
  );
}

/**
 * The bot of the thread a press on the row opens (`rowOpens`, the computer's), as the open computer sent it: its face stands in
 * the row's logo's place and the press opens its thread, as on the desktop (operator 2026-12-10). None for any other row, a row of
 * another computer in the gathered list (`here` false), and a bot the open computer did not send.
 */
export function useOpensBot(agent: PhoneAgent, here = true): PhoneBot | null {
  return useThreadBot(here ? rowOpens(agent) : null);
}

export function useThreadBot(opens: ReturnType<typeof rowOpens>): PhoneBot | null {
  return usePhone((state) => (opens ? state.bots?.bots.find((bot) => (opens.bot === undefined ? bot.default : bot.id === opens.bot)) ?? null : null));
}

/** A list row's title, cut to one line, with the ★ small after it anywhere but 다시 볼 것. */
export function AgentTitle({ agent }: { agent: PhoneAgent }) {
  return (
    <>
      <span className={`min-w-0 truncate text-title font-medium ${agent.emphasized ? "text-foreground" : "text-subtle-foreground"}`}>{agent.title}</span>
      {agent.starred && agent.group !== "revisit" ? <RevisitStarShape /> : null}
    </>
  );
}

/**
 * A device on a row's place line (mission-131). The SSH device an agent or a mission runs on is the desktop row's own (`RowDevice`)
 * after the project. `computer`, the gathered view's mark of the paired computer whose work the row
 * is (`gather.ts`), is its short form, the letters the desktop's device rail draws for it (`tileMonogram`), at the head of the line
 * before the project, and only while the list mixes computers (`computerChip`); the `모든 기기 ▾` list pairs each computer's letters
 * with its name.
 */
export function DeviceTag({ label, computer = false }: { label: string; computer?: boolean }) {
  if (computer) {
    // The rail tile's face at the line's size: its fill, its weight and its colour, without the badge's border.
    return <Badge aria-hidden="true" variant="secondary" className="border-transparent font-semibold" data-phone-computer={label}>{tileMonogram(label)}</Badge>;
  }
  return <RowDevice label={label} data-phone-device={label} />;
}

/**
 * Where an agent works, as pieces of a line its caller lays out: the tool whose work the row is, leading as on the desktop's sidebar row (PRD hide-external-control B46), the place, and the SSH device's chip. A
 * list row names the project alone (`project`), from a Mac that predates it the whole place; the detail names project and branch.
 * A row's place keeps at most half its line, for the words after it; a line the place has to itself (`alone`, the detail's) gives it all.
 */
export function PlaceParts({ agent, project = false, alone = false }: { agent: PhoneAgent; project?: boolean; alone?: boolean }) {
  const place = project ? (agent.project ?? agent.place) : agent.place;
  return (
    <>
      {/* The tool whose work this is leads the line, as on the desktop's sidebar row (PRD hide-external-control B46). */}
      {agent.tool ? (
        <span className="flex min-w-0 max-w-2/5 shrink-0 items-baseline gap-xs text-muted-foreground" data-phone-tool={agent.tool}>
          <span className="min-w-0 truncate">{agent.tool}</span>
          {place ? <span aria-hidden="true">·</span> : null}
        </span>
      ) : null}
      {place ? <span className={cn("min-w-0 truncate text-muted-foreground", alone ? "shrink" : "max-w-1/2 shrink-0")} data-phone-place={place}>{place}</span> : null}
      {agent.device_label ? <DeviceTag label={agent.device_label} /> : null}
    </>
  );
}

/** A phone sheet's select: one touch target tall, the same in every sheet. */
export const SELECT_CLASS =
  "h-(--size-touch-target) w-full min-w-0 truncate rounded-lg border border-border bg-input px-md text-title text-foreground outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:opacity-50";

/** A phone sheet's labelled field. */
export function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="flex min-w-0 flex-col gap-xs text-body text-muted-foreground">
      <span>{label}</span>
      {children}
    </label>
  );
}

/** Another computer's row in the gathered view: whether that computer is out of reach, its devices, and the way its Done goes there. */
export type Elsewhere = { away: boolean; devices: readonly PhoneDevice[]; finish: Presence["finishTurn"] };

/**
 * A person's turn on the phone (PRD ask-human B9, B10, B19, B21): its kind
 * and place as text the operator can select, cut to one line on a list's
 * `row`, Copy beside the place, which puts it whole on this phone's
 * clipboard, and Done, which waits while the computer or the device it waits
 * on is away and says when a press did not land. The device is named by the
 * row's or the page's own place line.
 */
export function PhoneHumanTurn({ agent, inset, row = false, elsewhere }: { agent: PhoneAgent; inset?: string; row?: boolean; elsewhere?: Elsewhere }) {
  const { t } = useInterfaceTranslation();
  const turn = agent.human_turn;
  const offline = usePhone(outOfReach);
  const reached = usePhone((state) => state.devices);
  const pending = usePhone((state) => (turn && state.humanTurn?.declaration === turn.id ? state.humanTurn : null));
  if (!turn) return null;
  const what = humanTurnText(t, turn);
  const deviceAway = (elsewhere?.devices ?? reached).some((device) => device.device_id === agent.device_id && !device.connected);
  const away = (elsewhere ? elsewhere.away || !elsewhere.finish : offline) || deviceAway;
  const copy = <HumanTurnCopy turn={turn} copy={clipboard.write} touch className={row ? "-my-md" : "-my-md ml-xxs align-middle"} />;
  return (
    <div className={cn("flex min-w-0 flex-col gap-xs", row && "pointer-events-auto mt-xs", inset)} data-phone-human-turn={turn.id}>
      <span className="flex min-w-0 items-center gap-xxs text-body">
        {/* On a page Copy follows the place's last word, however the place wraps. */}
        <span className={cn("min-w-0 text-warning select-text", row ? "truncate" : "break-words")} data-phone-human-place={turn.id}>{what}{row ? null : copy}</span>
        {row ? copy : null}
      </span>
      <span className="flex min-w-0 items-center gap-sm">
        {/* An install an agent asked for is confirmed on the computer, where its files show (PRD skill-mcp-manager B32). */}
        {turn.kind === "install" ? <span className="min-w-0 break-words text-subhead text-muted-foreground" data-phone-human-install={turn.id}>{t("mobile.humanTurn.installOnComputer")}</span> : <Button
          variant="secondary"
          className="min-h-(--size-touch-target) shrink-0 text-body"
          disabled={away || !!pending?.requestId}
          aria-label={t("agents.human.doneName", { what })}
          data-phone-human-done={turn.id}
          onClick={() => finishHumanTurn(agent, elsewhere?.finish)}
        >
          {t("agents.human.done")}
        </Button>}
        {turn.kind === "install" ? null : away ? <span className="min-w-0 truncate text-subhead text-muted-foreground">{t("devices.rail.notConnected")}</span> : pending?.failed ? <span role="status" className="min-w-0 break-words text-subhead text-warning">{t("mobile.humanTurn.failed")}</span> : null}
      </span>
    </div>
  );
}
