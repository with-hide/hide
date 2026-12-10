import { EllipsisIcon } from "lucide-react";
import { useMemo, useState } from "react";
import { useAgentLogosShown } from "../agentLogoMode";
import type { Actions } from "../actions";
import { deviceScope } from "../agentScope";
import { useShallow } from "zustand/react/shallow";
import { frontDeviceId, tileDevices } from "../devices";
import { machineName } from "../screenMachine";
import type { TFunction } from "i18next";
import { useInterfaceTranslation } from "../i18n/client";
import { MissionTakeOver } from "../MissionTakeOver";
import { cn } from "../lib/utils";
import { missionAsks, projectAsks, safetyNetKey, safetyNetWayOut, type MissionAsk, type MissionAskOf } from "../missions";
import { missionAskMore, missionAskText } from "../missionList";
import { pressOwnAsk } from "../ownAsks";
import type { Digit } from "../shortcuts";
import { Keycap } from "./ui/keycap";
import { catalogWorkspaces, type MissionBrief, type SnapshotRest } from "../snapshot";
import { useShellStore } from "../store";
import { DeviceChip } from "./device-chip";
import { EntryContextMenu, EntryDropdown, type MenuEntry } from "./entry-menu";
import { Elapsed } from "./elapsed";
import { KindIcon } from "./kind-mark";
import { Button } from "./ui/button";
import { Hint } from "./ui/tooltip";
import { FoldLane } from "./sidebar-agent-row";
import { NetHandBack, useNetParentName } from "./safety-net-choices";
import { RowPlace, SessionRowBody } from "./session-row";
import { StatusMark } from "./status-mark";
import { ToolLabel } from "./tool-mark";

/**
 * The missions `deviceId`'s scope names as its own Needs You items, the ones
 * its Needs You number counts; with `projectId`, only that project's.
 */
export function useMissionAsks(deviceId: string | null | undefined, projectId: string | null = null): MissionAsk[] {
  const ids = useShellStore((s) => (deviceId ? deviceScope(s.rest, deviceId)?.mission_asks : undefined));
  const missions = useShellStore((s) => (s.rest?.missions?.failed ? null : s.rest?.missions?.items) ?? null);
  return useMemo(() => (missions && ids ? projectAsks(missionAsks(missions, ids), projectId) : []), [missions, ids, projectId]);
}

/**
 * The missions the front device's tile counts as Needs You items
 * (`tileDevices`, operator decision 2026-12-03), its own first, each mission
 * row naming a device not in front.
 */
export function useFrontMissionAsks(frontId: string): MissionAsk[] {
  const devices = useShellStore(useShallow((s) => tileDevices(s.rest, frontId)));
  const missions = useShellStore((s) => (s.rest?.missions?.failed ? null : s.rest?.missions?.items) ?? null);
  return useMemo(() => (missions ? devices.flatMap((device) => missionAsks(missions, device.agent_scope.mission_asks ?? [])) : []), [missions, devices]);
}

/** The name of the device a mission works on while another device is in front, for its row's chip. */
function useMissionDevice(ask: MissionAsk): string | null {
  const { t } = useInterfaceTranslation();
  const deviceId = ask.mission.device_id;
  return useShellStore((s) => (deviceId === frontDeviceId(s.rest) ? null : machineName(s.rest?.navigator?.devices, deviceId, t)));
}

/** `useMissionAsks` read once from a snapshot, for a count drawn outside a render's subscription. */
export function deviceMissionAsks(rest: SnapshotRest | null, deviceId: string): MissionAsk[] {
  const missions = rest?.missions?.failed ? null : rest?.missions?.items;
  const ids = deviceScope(rest, deviceId)?.mission_asks;
  return missions && ids ? missionAsks(missions, ids) : [];
}

/** The project a mission works in, as a row's place line names it; none while the catalog does not hold it. */
export function useMissionPlace(ask: MissionAsk): string | null {
  const { workspace_id, device_id } = ask.mission;
  return useShellStore((s) => catalogWorkspaces(s.rest).find((row) => row.id === workspace_id && row.device_id === device_id)?.label ?? null);
}

/**
 * The row's one line (mission-126 A1): what the mission asks first, in the words the Missions list's row says it, then
 * `외 N건 (<the next ask>)` for the rest, so one row says everything the mission asks without a second row for it.
 */
export function MissionAskLine({ ask, className }: { ask: Pick<MissionAskOf<MissionBrief>, "mission" | "lead" | "more" | "next">; className?: string }) {
  const { t } = useInterfaceTranslation();
  const parentName = useNetParentName(ask.mission.safety_net);
  const what = missionAskText(ask, t, parentName);
  const more = missionAskMore(ask, t, parentName);
  return (
    <span className={cn("flex min-w-0 items-baseline gap-xs text-caption", className)} data-ask-line="mission" data-mission-ask-lead={ask.lead.kind}>
      <span className="min-w-0 truncate text-warning" title={what}>{what}</span>
      {more ? <span className="min-w-0 shrink truncate text-muted-foreground" data-ask-more={ask.more}>· {more}</span> : null}
    </span>
  );
}

/**
 * 확인하기, which opens the mission where its 내 차례 card says what waits
 * and offers its choices, wherever the mission is its own Needs You item;
 * led by 지휘 다시 열기 while no Conductor holds the mission, and for a safety
 * net by the card's own way out (`safetyNetWayOut`, mission-144 E3):
 * `Conductor에게 다시 맡기기`, or 터미널로 이동 from an older core that lists
 * no choice. A node's choices are not drawn here: read without the card's
 * context they left the operator guessing (operator report on M41).
 */
export function MissionAskChoices({ ask, actions, className }: { ask: MissionAsk; actions: Actions; className?: string }) {
  const { t } = useInterfaceTranslation();
  const present = ask.mission.conductor.present;
  return (
    <span className={cn("flex min-w-0 flex-wrap items-center gap-xs", className)} data-mission-ask-choices={ask.mission.id}>
      {present ? null : <MissionTakeOver mission={ask.mission} actions={actions} />}
      {present && ask.lead.kind === "safety_net" ? (
        safetyNetWayOut(ask.lead.net) === "hand_back" ? (
          <RowHandBack key={safetyNetKey(ask.lead.net)} mission={ask.mission} since={ask.lead.net.since_unix_ms} actions={actions} />
        ) : (
          <Button size="sm" variant="secondary" onClick={() => actions.openAgent(ask.mission.conductor.pane_id)} data-mission-ask-conductor={ask.mission.id}>
            {t("mission.toTerminal")}
          </Button>
        )
      ) : null}
      <Button size="sm" variant="secondary" onClick={() => actions.openMission(ask.mission.id)} data-mission-ask-look={ask.mission.id}>
        {t("missionScreen.pill.attention")}
      </Button>
    </span>
  );
}

/** The safety net's `Conductor에게 다시 맡기기` on the row: one `mission_attention` event for the card the row stands for, then off until the core's next card. */
function RowHandBack({ mission, since, actions }: { mission: MissionAsk["mission"]; since: number; actions: Actions }) {
  const [sent, setSent] = useState(false);
  return (
    <NetHandBack
      disabled={sent || mission.stale === true}
      onPress={() => {
        setSent(true);
        actions.settleMissionNode(mission.id, "", "hand_back", since);
      }}
    />
  );
}

/**
 * A mission's one Needs You row (PRD mission-node-simple D-19, mission-126
 * A1): everything the mission asks of the operator stands here, and never on
 * its Conductor's or a worker's row as well, so the mission's title is the
 * row, with the Needs You mark and the line of what it asked first, the rest
 * counted after it with the next one named (`MissionAskLine`). Under it
 * are 지휘 다시 열기 while no Conductor holds the mission, which starts one,
 * `Conductor에게 다시 맡기기` for a safety net its Conductor holds, and 확인하기; opening
 * the row, or 확인하기, opens the mission's map.
 * It reads as the agent rows beside it do, on a session row's three lines
 * (mission-132 ②): the mission's mark in the logo's place (shown as the logos
 * are), how long the node has waited at the end of the title line, what it
 * asks, the project (or the connection that started the mission) and the device chip on
 * line three, and the buttons on the columns of the lines above.
 * The 프로젝트 list's Needs You and the 태스크 list's 내 차례 both draw it;
 * A mission of another device than the one in front names it with the
 * device chip, as an agent row of that device does.
 * `place` is false where the group already names the project, and `data-*`
 * lands on the row's open button, such as the 태스크 list's arrow-key mark.
 */
/** `motionKey` names the row for a list that slides its rows (`ListMotion`). */
export function SidebarMissionRow({ ask, inset, actions, place: placed = true, motionKey, number = null, ...data }: { ask: MissionAsk; inset: string; actions: Actions; place?: boolean; motionKey?: string; /** The digit an ⌥ hold shows on it (`numbering.ts`). */ number?: Digit | null } & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  const logos = useAgentLogosShown();
  const project = useMissionPlace(ask);
  const place = placed ? project : null;
  const device = useMissionDevice(ask);
  const tool = ask.mission.tool;
  const parentName = useNetParentName(ask.mission.safety_net);
  const name = [ask.mission.title, device, t("mission.attention"), missionAskText(ask, t, parentName), missionAskMore(ask, t, parentName), place].filter(Boolean).join(", ");
  const menu = missionRowMenu(ask, actions, t);
  const more = t("taskLens.more", { name: ask.mission.title });
  return (
    <EntryContextMenu asChild label={more} title={ask.mission.title} items={menu.items} onSelect={menu.select} data-mission-ask-context={ask.mission.id}>
    <li data-motion-key={motionKey} data-mission-ask={ask.mission.id} data-mission-ask-node={"node" in ask.lead ? ask.lead.node.key : ask.lead.kind === "landing" ? ask.lead.nodes[0]?.key : undefined} data-mission-ask-net={ask.lead.kind === "safety_net" || undefined} className="group/row relative flex items-start gap-xs rounded-sm pr-xs text-body hover:bg-accent" style={{ paddingLeft: inset }}>
      <Hint label={name} reveals>
        <Button
          variant="text"
          size="inline"
          aria-label={name}
          data-mission-ask-open={ask.mission.id}
          {...data}
          className="absolute inset-0 rounded-sm focus-visible:ring-inset"
          onClick={() => pressOwnAsk(actions, { kind: "mission", ask })}
        />
      </Hint>
      <SessionRowBody
        markClassName="pointer-events-none"
        mark={<>
          <StatusMark mark="turn" />
          {logos ? <KindIcon kind="mission" className="size-(--size-agent-badge-compact)" /> : null}
        </>}
        head={<>
          <span aria-hidden="true" className="pointer-events-none min-w-0 flex-1 truncate text-foreground">{ask.mission.title}</span>
          <MissionRowTime ask={ask} label={more} menu={menu} />
          <FoldLane />
        </>}
        detail={<span aria-hidden="true" className="pointer-events-none flex min-w-0 flex-1"><MissionAskLine ask={ask} className="min-w-0 flex-1" /></span>}
        foot={tool || place || device ? <>
          {tool ? <ToolLabel tool={tool} separated={false} className="pointer-events-none" /> : place ? <RowPlace data-mission-ask-place={place}>{place}</RowPlace> : null}
          {device ? <DeviceChip label={device} className="pointer-events-none max-w-2/5" /> : null}
        </> : null}
      >
        <MissionAskChoices ask={ask} actions={actions} className="relative z-10 mt-xs" />
      </SessionRowBody>
      {number !== null ? <Keycap number={number} /> : null}
    </li>
    </EntryContextMenu>
  );
}

type MissionRowMenuId = "look" | "terminal" | "put_away";
type MissionRowMenu = { items: () => MenuEntry<MissionRowMenuId>[]; select: (id: MissionRowMenuId) => void };

/**
 * The row's ⋯ and right-click menu, as an agent row in 내 차례 has one
 * (operator decision 2026-11-20): 확인하기, 터미널로 이동 while a Conductor
 * holds the mission, and 치우기, which takes the row out of 내 차례 until
 * something newer asks the operator (`mission_put_away`).
 */
function missionRowMenu(ask: MissionAsk, actions: Actions, t: TFunction<"translation">): MissionRowMenu {
  const present = ask.mission.conductor.present;
  const items = (): MenuEntry<MissionRowMenuId>[] => [
    { id: "look", icon: "overview", label: t("missionScreen.pill.attention"), unavailable: null },
    ...(present ? [{ id: "terminal" as const, icon: "terminal" as const, label: t("mission.toTerminal"), unavailable: null }] : []),
    { id: "put_away", icon: "put_away", label: t("taskLens.menu.putAway"), unavailable: null, separated: true },
  ];
  const select = (id: MissionRowMenuId) => {
    if (id === "look") return actions.openMission(ask.mission.id);
    if (id === "terminal") return actions.openAgent(ask.mission.conductor.pane_id);
    return actions.putAwayMission(ask.mission.id);
  };
  return { items, select };
}

/** How long the mission has waited, and in its place under the pointer or focus, or while its menu is open, the row's `⋯`. */
function MissionRowTime({ ask, label, menu }: { ask: MissionAsk; label: string; menu: MissionRowMenu }) {
  const [open, setOpen] = useState(false);
  return (
    <span className="relative z-10 flex shrink-0 items-center">
      <Elapsed since={ask.since_unix_ms} aria-hidden="true" className={cn("pointer-events-none shrink-0 font-mono text-caption text-muted-foreground", open ? "hidden" : "group-hover/row:hidden group-focus-within/row:hidden hoverless:hidden")} data-mission-ask-elapsed="true" />
      <span className={cn("items-center", open ? "flex" : "hidden group-hover/row:flex group-focus-within/row:flex hoverless:flex")}>
        <EntryDropdown label={label} title={ask.mission.title} items={menu.items} onSelect={menu.select} onOpenChange={setOpen} data-mission-ask-menu={ask.mission.id}
          trigger={
            <Button variant="row-action" size="icon-xs" aria-label={label} data-mission-ask-more={ask.mission.id}>
              <EllipsisIcon />
            </Button>
          } />
      </span>
    </span>
  );
}
