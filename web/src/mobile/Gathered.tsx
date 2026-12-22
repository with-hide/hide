// The list tabs of a phone paired with two computers or more (PRD
// device-connect-iroh D-56, D-69, B55, B62; mission-131): the device line,
// `모든 기기 · N ▾`, that folds open in place into 모든 기기, each computer and
// 기기 추가, and under 모든 기기 every computer's groups of that tab in one list.
// Another computer is watched only while 모든 기기 is on screen, each on its
// own connection, so one that is slow or out of reach shows its own line and
// never holds the others back. `gather.ts` holds the rules.

import { useEffect, useMemo, useRef, useState } from "react";
import { CheckIcon, ChevronDownIcon, LaptopIcon, Loader2Icon, PlusIcon, XIcon } from "lucide-react";
import { tileMonogram } from "../tileMonogram";
import { DeviceTile } from "../components/device-tile";
import { Button } from "../components/ui/button";
import { RowButton, RowOverlayButton } from "../components/ui/row-button";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { StatusMark } from "../components/status-mark";
import { SubagentLine } from "../components/subagent-row";
import { AutomationAskBody, AutomationLookBody } from "./AutomationRows";
import { BotAskRow, BotReadRow } from "./BotsScreen";
import { OtherMissionAskRow } from "./MissionsScreen";
import { OwnRows } from "./OwnRows";
import { computerChip, drawnGroups, gatherGroups, groupLines, hereLine, hostLine, ownLinesOf, ownRowsOf, ownRunKey, rowsShown, turnBeyond, type GatheredGroup, type GatheredHost, type GatheredRow, type HostLine, type KindRows } from "./gather";
import { openAddress } from "./connection";
import { ADD_DEVICE_LINK, automationLink, botLink, dropHostPush, hostLink, hostStore, missionLink, onHostsChanged, removeHost, type PairedHost } from "./hosts";
import { TwoLines } from "./HostList";
import { useRestFold } from "./keptFold";
import { FoldButton, GatheredRowItem, GroupHead } from "./ListRows";
import { OtherRowMissions } from "./rowMissions";
import { keptFrames } from "./keptList";
import { atRest, keptPresence, overLast, watchHost, type Presence } from "./presence";
import { botAskTag, keyTag, ownCount, type PhoneNotices } from "./protocol";
import { foldKey, openFold, patch, quietRetry, setListScope, useOwnRows, usePhone } from "./store";

/** A saved computer this phone can connect to: one that refused this phone's credential is not listed. */
export type ConnectableHost = PairedHost & { credential: string };

/** What the list says of its computers, apart from when each was last seen. */
const told = (hosts: readonly PairedHost[]) => JSON.stringify(hosts.map((host) => ({ ...host, lastSeen: null })));

/** What was last read of them: a list screen come back to starts as it was left, not as one computer's list until they are read again. */
let lastRead: PairedHost[] | null = null;
/** A change was saved since, so a list opened before it is read again starts from nothing rather than from a computer removed. */
let stale = false;

/** Forgets what was read of them, for tests. */
export function forgetReadHosts(): void {
  lastRead = null;
  stale = false;
}

/** The computers this phone keeps, in the order it keeps them; null until they were read or when they cannot be. */
function useSavedHosts(): PairedHost[] | null {
  const [hosts, setHosts] = useState(() => (stale ? null : lastRead));
  // Read again for each computer the page opens on and after every change saved since, such as the name a hello gave a computer.
  const room = usePhone((s) => s.room);
  useEffect(() => {
    let live = true;
    const read = () => void hostStore().list().then(
      (next) => {
        if (!live) return;
        // The same list again keeps its identity, so reading it again reconnects no watched computer.
        const same = lastRead && told(lastRead) === told(next) ? lastRead : next;
        lastRead = same;
        stale = false;
        setHosts(same);
      },
      () => { if (live) { lastRead = null; setHosts(null); } },
    );
    read();
    const stop = onHostsChanged(() => { stale = true; read(); });
    return () => { live = false; stop(); };
  }, [room]);
  return hosts;
}

const connectable = (hosts: PairedHost[] | null): ConnectableHost[] | null => hosts?.filter((host): host is ConnectableHost => host.credential !== null) ?? null;

/** The computers this phone keeps that can connect. */
export function useConnectableHosts(): ConnectableHost[] | null {
  const saved = useSavedHosts();
  return useMemo(() => connectable(saved), [saved]);
}

/**
 * The device line of a list tab (mission-131, in place of the sideways chips): `모든 기기 · N ▾`, or the chosen computer's name,
 * which folds open in place into 모든 기기, each computer with its tile, name and 내 차례 count while it is known, and 기기 추가.
 * 모든 기기 and this computer stay on this page; another computer opens its own list in its place (`openAddress`), or through the
 * start page when it needs another phone protocol's bundle (B55).
 */
export function DeviceFold({ hosts, activeRoom, needs }: { hosts: readonly GatheredHost[]; activeRoom: string; /** Each computer's 내 차례 count, by room, while it is known. */ needs: Readonly<Record<string, number>> }) {
  const { t } = useInterfaceTranslation();
  const scope = usePhone((s) => s.listScope);
  const [open, setOpen] = useState(false);
  const chosen = scope === "all" ? "all" : activeRoom;
  const choose = (value: string) => {
    setOpen(false);
    if (value === "all") setListScope("all");
    else if (value === activeRoom) setListScope("one");
    else openAddress(hostLink({ room: value }, undefined, true));
  };
  const row = "min-h-(--size-touch-target) gap-sm px-sm text-body text-foreground";
  return (
    <div className="mt-xs" data-phone-device-fold={open ? "open" : "closed"}>
      <Button variant="secondary" size="sm" aria-expanded={open} aria-label={t("mobile.gather.computers")} className="max-w-full gap-xs font-normal text-subtle-foreground" data-phone-device-fold-toggle={chosen} onClick={() => setOpen(!open)}>
        <span className="min-w-0 truncate text-foreground">{chosen === "all" ? t("mobile.gather.all") : hosts.find((host) => host.room === activeRoom)?.name}</span>
        {chosen === "all" ? <span className="shrink-0">· {hosts.length}</span> : null}
        <ChevronDownIcon aria-hidden="true" className={cn("size-(--size-icon) shrink-0 text-muted-foreground transition-transform", open && "rotate-180")} />
      </Button>
      {open ? (
        <div role="group" aria-label={t("mobile.gather.computers")} className="mt-xs flex flex-col rounded-md bg-secondary px-xs py-xxs" data-phone-computers={scope}>
          <RowButton className={row} aria-pressed={chosen === "all"} data-phone-computer-choice="all" onClick={() => choose("all")}>
            <span className="flex size-(--size-control) shrink-0 items-center justify-center">{chosen === "all" ? <CheckIcon aria-hidden="true" className="size-(--size-icon) text-primary" /> : null}</span>
            <span className={cn("min-w-0 flex-1 truncate", chosen === "all" && "font-semibold")}>{t("mobile.gather.all")}</span>
          </RowButton>
          {hosts.map((host) => {
            const here = chosen === host.room;
            const count = needs[host.room];
            return (
              <RowButton key={host.room} className={row} aria-pressed={here} data-phone-computer-choice={host.room} onClick={() => choose(host.room)}>
                <span className="flex size-(--size-control) shrink-0 items-center justify-center">{here ? <CheckIcon aria-hidden="true" className="size-(--size-icon) text-primary" /> : null}</span>
                {/* The letters a row of this computer leads its place line with (`DeviceTag`), beside its name to learn them by. */}
                <DeviceTile letters={tileMonogram(host.name)} compact />
                <span className={cn("min-w-0 flex-1 truncate", here && "font-semibold")} data-phone-computer-name="">{host.name}</span>
                {count ? <span className="shrink-0 font-mono text-caption text-warning" data-phone-computer-needs={count}>{count}</span> : null}
              </RowButton>
            );
          })}
          <RowButton className={row} data-phone-add="true" onClick={() => window.location.assign(ADD_DEVICE_LINK)}>
            <span className="flex size-(--size-control) shrink-0 items-center justify-center"><PlusIcon aria-hidden="true" className="size-(--size-icon)" /></span>
            <span className="min-w-0 flex-1 truncate">{t("mobile.relay.add")}</span>
          </RowButton>
        </div>
      ) : null}
    </div>
  );
}

/** The name a row's computer chip shows, or none while the list holds one computer's rows (`computerChip`). */
type Chip = (host: GatheredHost) => string | undefined;

/** How the view watches another computer; the gallery passes values in place of sockets. */
export type Watch = (host: ConnectableHost, changed: (presence: Presence) => void) => () => void;

/** The gallery's: the computer the page is open on and how other computers are watched, in place of the address and sockets. */
export type GatheredStage = { room: string; watch: Watch };

/**
 * The computers a tab's `모든 기기 ▾` line chooses between, with what the line counts (mission-131): a hosted phone paired with
 * two computers or more whose open one offers connections between Hides (PRD device-connect-iroh B55), else none. The other
 * computers are watched only while 모든 기기 is on screen (B62), for the list and the line's counts alike.
 */
export function useDeviceLine(hosted: boolean, gathered?: GatheredStage) {
  const saved = useSavedHosts();
  const hosts = useMemo(() => connectable(saved), [saved]);
  const room = usePhone((s) => s.room);
  const scope = usePhone((s) => s.listScope);
  const deviceConnect = usePhone((s) => s.deviceConnect);
  // A computer in the fold counts what choosing it shows: its whole 내 차례, its connected machines' included.
  const local = usePhone((s) => s.notices?.needs_you);
  const activeRoom = gathered?.room ?? room;
  const open = hosts?.find((host) => host.room === activeRoom);
  // Before this computer's hello on this page, its saved answer stands, so a computer that is off still gathers the others (B62).
  const offered = deviceConnect ?? open?.deviceConnect === true;
  const computers = offered && hosted && open && activeRoom && hosts && hosts.length > 1 ? hosts : null;
  const presence = usePresences(computers ?? [], activeRoom ?? "", gathered?.watch, computers !== null && scope === "all");
  const needs: Record<string, number> = {};
  for (const [one, seen] of Object.entries(presence)) if (seen.notices) needs[one] = seen.notices.needs_you;
  if (activeRoom && local !== undefined) needs[activeRoom] = local;
  // The computers that let this phone go: one that just said so is still among `hosts` until its credential is gone from the phone.
  const revoked = saved?.filter((host) => host.credential === null || presence[host.room]?.revoked) ?? [];
  // The head's dot (`LinkDot`) speaks for every computer whose rows the list draws.
  const retrying = usePhone(quietRetry) || (scope === "all" && Object.values(presence).some((seen) => !seen.online && seen.away === "retrying" && seen.gathered));
  return { hosts, computers, revoked, activeRoom, presence, needs, retrying, line: computers && activeRoom ? <DeviceFold hosts={computers} activeRoom={activeRoom} needs={needs} /> : null };
}

/** What a watcher connects with: a change to anything else of a computer, such as its name, keeps its watcher as it is. */
const linkOf = (host: ConnectableHost) => JSON.stringify([host.room, host.noiseKey, host.credential, host.protocol, host.direct ?? null]);

/**
 * Watches every other computer while the view is on screen and the page is visible, each on its own connection; a computer that
 * refused this phone is dropped from the phone as the device list does, and is not watched again. A computer whose hello gives
 * it another name is saved by that name, which every list on screen then reads (`onHostsChanged`). Each starts from the list this
 * phone kept of it, and what it last said stands through a short loss (`overLast`).
 */
export function usePresences(hosts: readonly ConnectableHost[], activeRoom: string, watch: Watch = watchHost, enabled = true): Record<string, Presence> {
  const [presence, setPresence] = useState<Record<string, Presence>>({});
  const latest = useRef(hosts);
  useEffect(() => { latest.current = hosts; });
  const links = hosts.map(linkOf).join("\n");
  useEffect(() => {
    const others = latest.current.filter((host) => host.room !== activeRoom);
    let live = true;
    // What they last said is not what they say now, nor how long they have been away what the person has waited: each stands as a kept
    // list does until it says its own, from when nobody looks and again as the watch starts.
    const rest = () => setPresence((all) => Object.fromEntries(others.flatMap((host) => {
      const last = all[host.room] && atRest(all[host.room]!);
      return last ? [[host.room, last]] : [];
    })));
    const recall = () => {
      for (const host of others) {
        void keptFrames(host).then((frames) => {
          const kept = keptPresence(host, frames);
          if (live && kept) setPresence((all) => ({ ...all, [host.room]: all[host.room] ? overLast(kept, all[host.room]!) : kept }));
        });
      }
    };
    let stops: (() => void)[] = [];
    const renamed = new Set<string>();
    const stop = () => { for (const close of stops) close(); stops = []; };
    const follow = () => {
      stop();
      rest();
      if (document.hidden || !enabled) return;
      recall();
      stops = others.map((host) => watch(host, (next) => {
        if (next.revoked) {
          void hostStore().revoke(host.room).catch((error: unknown) => console.warn("phone.revoke_failed", { room: host.room, error: String(error) }));
          void dropHostPush(host.room);
        } else if (next.name && next.name !== host.name && !renamed.has(host.room)) {
          // A computer that now calls itself otherwise is kept by that name, once, as the open computer's hello renames it (`connection.ts`).
          renamed.add(host.room);
          void hostStore().save({ ...host, name: next.name }).catch((error: unknown) => console.warn("phone.rename_failed", { room: host.room, error: String(error) }));
        }
        setPresence((all) => ({ ...all, [host.room]: overLast(all[host.room], next) }));
      }));
    };
    follow();
    document.addEventListener("visibilitychange", follow);
    return () => { live = false; stop(); document.removeEventListener("visibilitychange", follow); };
  }, [links, activeRoom, watch, enabled]);
  return presence;
}

/** One computer's own lines of one kind in one group, as its notice list stands them (`ownRowsOf`), with the computer they belong to. */
type HostRows = { host: GatheredHost; here: boolean; own: KindRows; notices: PhoneNotices | null };

/**
 * 모든 기기: the groups of this computer and of every other one whose list arrived, each row with its computer's
 * mark, then one line for each computer still connecting, out of reach or speaking another phone protocol (B62), this one included,
 * so a page opened on a computer that is off still gathers the others; and one line for each computer whose list left agents out.
 * `presence` is what the other computers last said (`usePresences`), watched by the list screen while this is on screen.
 */
export function GatheredList({ hosts, activeRoom, dim, presence }: { hosts: readonly ConnectableHost[]; activeRoom: string; dim: boolean; presence: Readonly<Record<string, Presence>> }) {
  const { t } = useInterfaceTranslation();
  const groups = usePhone((s) => s.groups);
  const rowsHere = useOwnRows();
  const noticesHere = usePhone((s) => s.notices);
  const omittedHere = usePhone((s) => s.agentsOmitted);
  const unreachable = usePhone((s) => !s.connected && s.away === "unreachable");
  const here = hosts.find((host) => host.room === activeRoom);
  const others = hosts.filter((host) => host.room !== activeRoom && !presence[host.room]?.revoked);
  const listed = others.filter((host) => presence[host.room]?.gathered);
  const gathered = gatherGroups([
    ...(here && groups ? [{ host: here, here: true, groups }] : []),
    ...listed.map((host) => ({ host, here: false, groups: presence[host.room]!.gathered! })),
  ]);
  const rowMissions = Object.fromEntries(listed.map((host) => [host.room, { missions: presence[host.room]?.frames?.missions ?? [], notices: presence[host.room]?.notices ?? null }]));
  // Every computer's own lines, each in the group its own core's notice list stands it in (operator decision 2026-12-03,
  // mission-135), read by the one rule the open computer's list reads (`ownRowsOf`).
  const allRows: HostRows[] = [
    ...(here ? rowsHere.map((own) => ({ host: here, here: true, own, notices: noticesHere })) : []),
    ...listed.flatMap((host) => {
      const one = presence[host.room]!;
      const frames = one.frames ?? { missions: null, automations: null, bots: null };
      return ownRowsOf(one.notices ?? null, frames).map((own) => ({ host, here: false, own, notices: one.notices ?? null }));
    }),
  ];
  const ownLines = ownLinesOf(allRows.map(({ own }) => own));
  // The 에이전트 tab's number is every computer's 내 차례 as its core counts it, whichever tab is on screen; one whose list has not
  // come counts none yet.
  const needsYou = [
    ...(here ? [noticesHere?.needs_you ?? 0] : []),
    ...listed.map((host) => presence[host.room]?.notices?.needs_you ?? 0),
  ].reduce((sum, count) => sum + count, 0);
  useEffect(() => {
    patch({ gatheredNeedsYou: needsYou });
  }, [needsYou]);
  // Whether rows carry their computer's chip is the whole list's (`computerChip`), whichever tab is on screen.
  // A computer's rows are dimmed as the open one's are, once its loss has lasted (`link.ts`).
  const dimmed = (host: GatheredHost): boolean => {
    if (host.room === activeRoom) return dim;
    const seen = presence[host.room];
    return seen?.online === false && seen.away !== "retrying";
  };
  const chip = computerChip([
    ...gathered.flatMap((group) => [...group.rows, ...group.more]),
    ...allRows.filter(({ own }) => own.rows.length > 0),
  ]);
  const ownLine = here ? hereLine(groups !== null, unreachable) : null;
  const lines = [
    ...(here && ownLine ? [{ host: here, line: ownLine }] : []),
    ...others.flatMap((host) => {
      const line = hostLine(presence[host.room]);
      return line ? [{ host, line }] : [];
    }),
  ];
  // 내 차례 counts what every computer's core counts there; what a computer's frames did not carry stands as one dim line of its own.
  const beyond = [
    ...(here ? [{ host: here, count: turnBeyond(noticesHere, groups, rowsHere) }] : []),
    ...listed.map((host) => ({ host, count: turnBeyond(presence[host.room]!.notices ?? null, presence[host.room]!.gathered!, allRows.filter((rows) => rows.host.room === host.room).map(({ own }) => own)) })),
  ].filter(({ count }) => count > 0);
  const beyondCount = beyond.reduce((sum, { count }) => sum + count, 0);
  const omitted = [
    ...(here && groups && omittedHere > 0 ? [{ host: here, count: omittedHere }] : []),
    ...listed.flatMap((host) => {
      const count = presence[host.room]?.omitted ?? 0;
      return count > 0 ? [{ host, count }] : [];
    }),
  ];
  return (
    <OtherRowMissions.Provider value={rowMissions}>
      <div data-phone-gathered-list="">
        {drawnGroups(gathered.map((group) => group.group), ownLines, beyondCount).map((id) => {
          const group = gathered.find((one) => one.group === id);
          const own = ownCount(ownLines, id) + (id === "needs_you" ? beyondCount : 0);
          const beyondLines = id === "needs_you" ? beyond.map(({ host, count }) => <TurnBeyondLine key={host.room} name={host.name} count={count} />) : null;
          return <GatheredSection key={id} group={group ?? { group: id, count: 0, rows: [], more: [], moreAsleep: 0 }} own={own} owns={allRows.filter(({ own }) => own.group === id)} dimmed={dimmed} chip={chip} beyond={beyondLines} />;
        })}
        {gathered.length === 0 && ownLines.every((line) => line.count === 0) && beyondCount === 0 && (groups || listed.length > 0) ? (
          <p className="px-lg py-xxl text-center text-title text-muted-foreground" data-phone-gathered-empty="">{t("mobile.noAgents")}</p>
        ) : null}
        {omitted.map(({ host, count }) => (
          <p key={host.room} className="px-xl pt-md text-body text-muted-foreground" data-phone-gathered-omitted={host.room}>{t("mobile.gather.omitted", { name: host.name, count })}</p>
        ))}
        {lines.length > 0 ? (
          <ul className="flex flex-col px-xl pt-lg" data-phone-host-lines="">
            {lines.map(({ host, line }) => <HostLineRow key={host.room} name={host.name} line={line} room={host.room} />)}
          </ul>
        ) : null}
      </div>
    </OtherRowMissions.Provider>
  );
}

/** One computer's own lines of one kind that stand together: this computer's open here, another's on that computer. */
function OwnLineRun({ run, chip }: { run: HostRows; chip: Chip }) {
  const { host, here, own, notices } = run;
  return here ? <OwnRows own={own} computer={chip(host)} /> : <OtherOwnRows host={host} own={own} notices={notices} computer={chip(host)} />;
}

/** Another computer's own lines of one kind, each opening that computer where its own line would. */
function OtherOwnRows({ host, own, notices, computer }: { host: GatheredHost; own: KindRows; notices: PhoneNotices | null; computer: string | undefined }) {
  const { t } = useInterfaceTranslation();
  if (own.rows.length === 0) return null;
  const key = (id: string | number) => `${host.room}|${id}`;
  switch (own.kind) {
    case "desk_asks":
    case "desk_rests":
      return (
        <ul data-phone-gathered-bot-asks={own.rows.length}>
          {own.rows.map(({ ask, bot, missions }) => <BotAskRow key={key(ask.id)} ask={ask} bot={bot} missions={missions} room={host.room} onMission={(mission) => openAddress(missionLink(host, mission))} rest={own.kind === "desk_rests"} computer={computer} onOpen={() => openAddress(hostLink(host, ask.pane_id && ask.device_id ? keyTag({ device_id: ask.device_id, pane_id: ask.pane_id }) : botAskTag(ask.id)))} />)}
        </ul>
      );
    case "desk_reads":
    case "desk_works":
      return (
        <ul {...{ [own.kind === "desk_works" ? "data-phone-gathered-bot-works" : "data-phone-gathered-bot-reads"]: own.rows.length }}>
          {own.rows.map(({ row, bot }) => <BotReadRow key={key(row.number)} row={row} bot={bot} room={host.room} onMission={(mission) => openAddress(missionLink(host, mission))} work={own.kind === "desk_works"} computer={computer} onOpen={() => openAddress(botLink(host, bot.id))} />)}
        </ul>
      );
    case "automation_asks":
      return (
        <ul className="divide-y divide-border border-b border-border" data-phone-gathered-asks={own.rows.length}>
          {own.rows.map((ask) => (
            <li key={key(ask.id)} className="relative" data-phone-gathered-ask={key(ask.id)}>
              <RowOverlayButton aria-label={`${t("mobile.automations.open", { name: ask.name })}, ${host.name}`} hover={false} className="active:bg-accent" onClick={() => openAddress(automationLink(host, ask.id))} />
              <div className="pointer-events-none relative flex">
                <AutomationAskBody name={ask.name} once={ask.once} reason={ask.reason} computer={computer} />
              </div>
            </li>
          ))}
        </ul>
      );
    case "automation_looks":
      return (
        <ul data-phone-gathered-looks={own.rows.length}>
          {own.rows.map((look) => (
            <li key={key(look.id)} className="relative" data-phone-gathered-look={key(look.id)}>
              <RowOverlayButton aria-label={`${t("mobile.automations.open", { name: look.name })}, ${host.name}`} hover={false} className="active:bg-accent" onClick={() => openAddress(automationLink(host, look.id))} />
              <div className="pointer-events-none relative flex">
                <AutomationLookBody name={look.name} group={own.group} automation={look} computer={computer} />
              </div>
            </li>
          ))}
        </ul>
      );
    case "mission_asks":
      return (
        <ul data-phone-gathered-missions={own.rows.length}>
          {own.rows.map((mission) => (
            <li key={key(mission.id)} data-phone-gathered-mission={key(mission.id)}>
              <OtherMissionAskRow mission={mission} notices={notices} computer={computer} onOpen={() => openAddress(missionLink(host, mission.id))} />
            </li>
          ))}
        </ul>
      );
  }
}

/**
 * `own` and `owns`: the lines with no agent row the core counts in the group, 내 차례's asks or 읽을 것's once automation results,
 * stood among the rows drawn as the desktop's 태스크 list stands them (`groupLines`).
 */
function GatheredSection({ group, own, owns, dimmed, chip, beyond }: { group: GatheredGroup; own: number; owns: readonly HostRows[]; dimmed: (host: GatheredHost) => boolean; chip: Chip; beyond: React.ReactNode }) {
  const { t } = useInterfaceTranslation();
  const opened = usePhone((s) => s.foldsOpen[foldKey.gathered(group.group)] === true);
  const rest = useRestFold((s) => s.open);
  const id = group.group;
  const rowKey = (item: GatheredRow) => `${item.host.room}|${item.row.kind === "agent" ? `${item.row.device_id}|${item.row.pane_id}` : item.row.sleep_id}`;
  const { runs, folded } = groupLines(id, [...group.rows, ...group.more], owns, (item) => item.row, rowsShown(group, rest, opened));
  return (
    <section className="px-xl pt-lg" data-phone-group={id}>
      <GroupHead group={id} count={group.count + own} />
      {runs.map((run) => ("rows" in run ? (
        <ul key={rowKey(run.rows[0]!)} className="divide-y divide-border border-b border-border">
          {run.rows.map((item) => <GatheredRowItem key={rowKey(item)} item={item} dim={dimmed(item.host)} computer={chip(item.host)} />)}
        </ul>
      ) : <OwnLineRun key={`${run.own.host.room}|${ownRunKey(run.own.own)}`} run={run.own} chip={chip} />))}
      {folded > 0 && id !== "seen" ? (
        <FoldButton
          label={t("mobile.more", { count: folded })}
          note={group.moreAsleep > 0 ? t("mobile.moreAsleep", { count: group.moreAsleep }) : null}
          data-phone-fold={foldKey.gathered(id)}
          onOpen={() => openFold(foldKey.gathered(id))}
        />
      ) : null}
      {beyond}
    </section>
  );
}

/**
 * The dim line at the end of 내 차례 for the `count` items `name`'s core counts there that its frames did not carry (mission-135),
 * on the line the desktop's 도는 중 says `외 N개` with.
 */
export function TurnBeyondLine({ name, count }: { name: string; count: number }) {
  const { t } = useInterfaceTranslation();
  return <SubagentLine row={{ id: "more:turn", task: t("mobile.gather.turnBeyond", { name, count }) }} size="body" mark={<StatusMark mark="turn" />} className="pt-sm" data-phone-turn-beyond={count} />;
}

/**
 * Under the head, each computer that let this phone go (operator 2026-12-22): drawn as the device list draws it, with the two presses
 * that end the line, pairing it again and taking it off this phone. It leads the list, however long that is, since it stays until one
 * of them; a computer that is only out of reach comes back by itself and keeps its line at the list's end.
 */
export function LetGoLines({ hosts }: { hosts: readonly PairedHost[] }) {
  const { t } = useInterfaceTranslation();
  if (hosts.length === 0) return null;
  // Its credential is gone already, so taking it off loses nothing the QR would not give again.
  const remove = (room: string) => void removeHost(room).catch(() => patch({ relayError: "storage" }));
  return (
    <ul className="mt-xs flex flex-col px-xl" data-phone-let-go={hosts.length}>
      {hosts.map((host) => (
        <li key={host.room} className="flex min-h-(--size-touch-target) min-w-0 items-center gap-sm" data-phone-let-go-host={host.room}>
          <DeviceTile icon={LaptopIcon} />
          <TwoLines compact name={host.name} dot="off" word={t("mobile.relay.revoked")} />
          <Button variant="secondary" size="sm" className="relative shrink-0 font-normal after:absolute after:inset-x-0 after:-inset-y-sm after:content-['']" data-phone-host-reconnect={host.room} onClick={() => window.location.assign(ADD_DEVICE_LINK)}>{t("mobile.relay.reconnect")}</Button>
          <Button variant="ghost" size="icon" aria-label={t("mobile.relay.remove")} className="-mr-md size-(--size-touch-target) shrink-0 text-muted-foreground" data-phone-let-go-remove={host.room} onClick={() => remove(host.room)}>
            <XIcon aria-hidden="true" className="size-(--size-icon)" />
          </Button>
        </li>
      ))}
    </ul>
  );
}

/** One other computer whose rows are not here: connecting with the spinner, out of reach, or "<computer> 업데이트 필요" (D-69). */
function HostLineRow({ name, line, room }: { name: string; line: HostLine; room: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <li className="flex min-h-(--size-touch-target) min-w-0 items-center gap-sm text-body text-subtle-foreground" data-phone-host-line={line} data-phone-host-room={room}>
      {/* Every line keeps the spinner's place, so the names stand in one column. */}
      <span className="flex size-(--size-icon) shrink-0 items-center justify-center">{line === "connecting" ? <Loader2Icon aria-hidden="true" className="size-(--size-icon) animate-spin text-muted-foreground" /> : null}</span>
      {line === "update" ? (
        <span className="min-w-0 flex-1 break-keep">{t("mobile.gather.update", { name })}</span>
      ) : (
        <>
          <span className="min-w-0 flex-1 truncate">{name}</span>
          <span className="shrink-0 text-muted-foreground">{t(line === "connecting" ? "mobile.relay.connecting" : "mobile.disconnected")}</span>
        </>
      )}
    </li>
  );
}
