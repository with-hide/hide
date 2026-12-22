// The phone's missions tab (PRD mobile-companion-ui B28, B31, B32, B45, D-14):
// every mission this Mac holds in the Mission tool's own four groups, each
// row drawn as the desktop's (list-tidy option 가, operator decision
// 2026-12-04): the sidebar's status mark, the title, one line, a cell per step
// with `n/m`, the time it has run and, away from the Mac, its device; the
// group's head says the state, so no row draws a pill. What waits on the operator,
// the groups and the line are `missionList.ts`'s rules; this draws them.

import { CheckIcon, ChevronRightIcon, XIcon } from "lucide-react";
import { ProgressCells } from "../components/mission-tone";
import { KindIcon } from "../components/kind-mark";
import { SessionRowBody } from "../components/session-row";
import { StatusMark } from "../components/status-mark";
import { useElapsed } from "../components/elapsed";
import { GateAheadCount } from "../components/mission-gate";
import { RowButton } from "../components/ui/row-button";
import { Button } from "../components/ui/button";
import { useInterfaceTranslation } from "../i18n/translator";
import { formatDateTime } from "../i18n/format";
import { requireInterfaceLanguage } from "../i18n/locale";
import { CLOSED_SHOWN, STATE_PILL, entryLineText, groupMissions, rowLine, rowMark, type MissionEntry, type MissionGroup } from "../missionList";
import { gatesAhead, missionCells } from "../missions";
import { cn } from "../lib/utils";
import { ListConnectionLine } from "./OfflineText";
import { DeviceTag } from "./parts";
import { missionEntries, openCount, progress, useMissionEntries } from "./missionModel";
import type { PhoneMission } from "./protocol";
import type { Notices } from "../notices";
import { SettingsButton, TabBar } from "./TabBar";
import { useKeptTop } from "./keptTop";
import { ScreenHead } from "./layout";
import { openMission, outOfReach, setMissionFold, usePhone } from "./store";

export function MissionsScreen() {
  const { t } = useInterfaceTranslation();
  const entries = useMissionEntries();
  const failed = usePhone((s) => s.missionsFailed);
  const omitted = usePhone((s) => s.missionsOmitted);
  // The last record stays, dimmed, under the line (B45).
  const dim = usePhone(outOfReach);
  const screen = useKeptTop(`missions:${usePhone((s) => s.room) ?? ""}`, { whole: entries !== null });
  return (
    <main ref={screen} className="flex min-h-full flex-col" data-phone-missions="true">
      <ScreenHead
        title={t("mobile.missions.title")}
        line={entries && entries.length > 0 ? <span data-phone-missions-open={openCount(entries)}>{t("mobile.missions.running", { count: openCount(entries) })}</span> : null}
        action={<SettingsButton />}
      />
      <ListConnectionLine waiting={entries === null && !failed} />
      <div className={cn("flex-1", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim}>
        {failed ? (
          // The reason is in the core's log; the operator can do nothing with it here (design principle 13).
          <p className="px-xl py-lg text-body text-muted-foreground" data-phone-missions-state="unreadable">{t("missionScreen.unreadable")}</p>
        ) : entries && entries.length === 0 ? (
          <div className="flex flex-col gap-xs px-xl py-xxl text-center" data-phone-missions-state="empty">
            <p className="text-title text-muted-foreground">{t("mobile.missions.empty")}</p>
            <p className="text-body text-subtle-foreground">{t("mobile.missions.start")}</p>
          </div>
        ) : (
          groupMissions(entries ?? []).map(({ group, entries: rows }) => <Group key={group} group={group} entries={rows} />)
        )}
        {!failed && omitted > 0 ? (
          <p className="px-xl py-md text-body text-muted-foreground" data-phone-missions-omitted={omitted}>{t("mobile.missions.omitted", { count: omitted })}</p>
        ) : null}
      </div>
      <TabBar active="missions" />
    </main>
  );
}

/** One group (B31): its name and count, its rows; 끝남 shows its last three until `모두 ›`. */
function Group({ group, entries }: { group: MissionGroup; entries: MissionEntry<PhoneMission>[] }) {
  const { t } = useInterfaceTranslation();
  const all = usePhone((s) => s.missionFolds.closed === true);
  const closed = group === "closed";
  const shown = closed && !all ? entries.slice(0, CLOSED_SHOWN) : entries;
  return (
    <section className="px-xl pt-lg" aria-label={`${t(`missionScreen.group.${group}`)} ${entries.length}`} data-phone-mission-group={group} data-phone-mission-group-count={entries.length}>
      <h2 className={cn("flex items-center gap-sm pb-xs text-body", group === "turn" ? "font-semibold text-mission-hold" : "text-muted-foreground")}>
        <span>{t(`missionScreen.group.${group}`)}</span>
        <span className="font-mono font-normal">{entries.length}</span>
        {closed && !all && entries.length > CLOSED_SHOWN ? (
          <Button variant="text" size="inline" className="ml-auto min-h-(--size-touch-target) gap-0" data-phone-fold="closed" onClick={() => setMissionFold("closed", true)}>
            {t("missionScreen.all")}
            <ChevronRightIcon aria-hidden="true" className="size-(--size-icon)" />
          </Button>
        ) : null}
      </h2>
      <ul>
        {shown.map((entry) => (
          <li key={entry.mission.id}>{closed ? <ClosedRow mission={entry.mission} /> : <OpenRow entry={entry} />}</li>
        ))}
      </ul>
    </section>
  );
}

/**
 * The missions the notice list stands in 내 차례 as their own item (`ids`, oldest first), each drawn as its row on the missions tab,
 * so the agent list's 내 차례 holds and counts them as the desktop's does; `computer` is the gathered view's mark of the computer they
 * run on.
 */
export function MissionAskRows({ ids, computer }: { ids: readonly string[]; computer?: string }) {
  const entries = useMissionEntries();
  const asking = ids.flatMap((id) => entries?.filter((entry) => entry.mission.id === id) ?? []);
  if (asking.length === 0) return null;
  return (
    <ul data-phone-mission-asks={asking.length}>
      {asking.map((entry) => (
        <li key={entry.mission.id}>
          <OpenRow entry={entry} computer={computer} />
        </li>
      ))}
    </ul>
  );
}

/** Another computer's mission that is its own 내 차례 item, in the gathered view with that computer's mark and as its list (`notices`) stands it; `onOpen` opens it there. */
export function OtherMissionAskRow({ mission, notices, computer, onOpen }: { mission: PhoneMission; notices: Pick<Notices, "items"> | null; computer: string | undefined; onOpen: () => void }) {
  const [entry] = missionEntries([mission], notices);
  return entry ? <OpenRow entry={entry} computer={computer} onOpen={onOpen} /> : null;
}

/**
 * An open mission's row (B31): its status mark, title, one line of what waits,
 * works or merges, in the operator's colour only in 내 차례, a cell per step with `n/m`, and its time; a mission whose device
 * does not answer keeps its last values dimmed and counts no time. It opens the
 * mission's page here unless `onOpen` says otherwise.
 */
function OpenRow({ entry, computer, onOpen }: { entry: MissionEntry<PhoneMission>; computer?: string; onOpen?: () => void }) {
  const { t } = useInterfaceTranslation();
  const { mission, group, lead } = entry;
  const elapsed = useElapsed(mission.stale ? null : (mission.started_at_unix_ms ?? mission.created_at_unix_ms));
  const line = rowLine(mission, lead);
  const text = entryLineText(entry, t);
  const mark = rowMark(entry);
  return (
    <RowButton
      aria-label={t("missionScreen.open", { title: mission.title })}
      data-phone-mission={mission.id}
      data-phone-mission-state={group}
      className={cn("rounded-none px-none py-none hover:bg-transparent active:bg-accent", mission.stale && "opacity-(--opacity-dimmed)")}
      onClick={onOpen ?? (() => openMission(mission.id))}
    >
      {/* On the desktop's row part, as its mission row (`SidebarMissionRow`): the mark and the mission's mark in the logo's place, the
          title and time, what waits or works on line two, and on line three the computer's letters, the cells and the device. */}
      <SessionRowBody
        size="phone"
        mark={<><StatusMark mark={mark} data-phone-mission-mark={mark ?? undefined} /><KindIcon kind="mission" className="size-(--size-agent-badge-compact)" /></>}
        head={<>
          <span className="min-w-0 flex-1 truncate text-title font-medium text-foreground">{mission.title}</span>
          {elapsed ? <span className="shrink-0 font-mono text-body text-muted-foreground">{elapsed}</span> : null}
        </>}
        // A question wraps in full; the other lines keep to two.
        detail={text ? <span className={cn("min-w-0 break-keep", group === "turn" ? "text-mission-hold" : "text-subtle-foreground", line?.kind !== "decision" && "line-clamp-2")} data-phone-mission-line={line?.kind}>{text}</span> : null}
        foot={mission.nodes.length > 0 || mission.device_label || computer ? <MissionFoot mission={mission} computer={computer} gates /> : null}
      />
    </RowButton>
  );
}

/** A mission row's line three: the computer's letters while the list mixes computers, a cell per step with `n/m` and the gates ahead, then its SSH device. */
function MissionFoot({ mission, computer, gates = false }: { mission: PhoneMission; computer?: string; gates?: boolean }) {
  const { done, total } = progress(mission);
  return (
    <>
      {computer ? <DeviceTag label={computer} computer /> : null}
      {mission.nodes.length > 0 ? (
        <>
          <ProgressCells tones={missionCells(mission)} size="chip" />
          <span className="shrink-0 font-mono" data-phone-mission-counts={`${done}/${total}`}>{done}/{total}</span>
          {gates ? <GateAheadCount count={gatesAhead(mission).length} /> : null}
        </>
      ) : null}
      {mission.device_label ? <DeviceTag label={mission.device_label} /> : null}
    </>
  );
}

/** A finished or cancelled mission (B31, Doop 13): its ✓ or grey ✕, as the desktop's row, its title and the day it closed, then its cells. */
function ClosedRow({ mission }: { mission: PhoneMission }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const closed = mission.closed_at_unix_ms;
  return (
    <RowButton
      aria-label={t("missionScreen.open", { title: mission.title })}
      data-phone-mission={mission.id}
      data-phone-mission-state="closed"
      className="rounded-none px-none py-none hover:bg-transparent active:bg-accent"
      onClick={() => openMission(mission.id)}
    >
      <SessionRowBody
        size="phone"
        mark={<>
          {mission.status === "done"
            ? <CheckIcon role="img" aria-label={t(STATE_PILL.done)} className="size-(--size-agent-mark) text-mission-done" data-phone-mission-closed="done" />
            : <XIcon role="img" aria-label={t(STATE_PILL.cancelled)} className="size-(--size-agent-mark) text-muted-foreground" data-phone-mission-closed="cancelled" />}
          <KindIcon kind="mission" className="size-(--size-agent-badge-compact)" />
        </>}
        head={<>
          <span className="min-w-0 flex-1 truncate text-title font-medium text-subtle-foreground">{mission.title}</span>
          {closed != null ? <span className="shrink-0 font-mono text-body text-muted-foreground">{formatDateTime(language, closed, { month: "numeric", day: "numeric" })}</span> : null}
        </>}
        foot={mission.nodes.length > 0 || mission.device_label ? <MissionFoot mission={mission} /> : null}
      />
    </RowButton>
  );
}
