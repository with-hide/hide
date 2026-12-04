// The agents tab of a phone paired with two computers or more (PRD
// device-connect-iroh D-56, D-69, B55, B62): the row of computers, 모두 and
// each one by name, and under 모두 every computer's groups in one list.
// Another computer is watched only while 모두 is on screen, each on its own
// connection, so one that is slow or out of reach shows its own line and never
// holds the others back. `gather.ts` holds the rules.

import { useEffect, useRef, useState } from "react";
import { ChevronRightIcon, Loader2Icon } from "lucide-react";
import { RowOverlayButton } from "../components/ui/row-button";
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group";
import { useInterfaceTranslation } from "../i18n/translator";
import { AutomationMark } from "../components/automation-mark";
import { StatusMark } from "../components/status-mark";
import { AskLine, PhoneLookLine } from "./AutomationsScreen";
import { BotAskRow } from "./BotsScreen";
import { OtherMissionAskRow } from "./MissionsScreen";
import { OwnRows } from "./OwnRows";
import { computerChip, gatherGroups, hereLine, hostLine, type GatheredAsk, type GatheredBotAsk, type GatheredGroup, type GatheredHost, type GatheredLook, type HostLine } from "./gather";
import { openAddress } from "./connection";
import { automationLink, dropHostPush, hostLink, hostStore, missionLink, onHostsChanged, type PairedHost } from "./hosts";
import { FoldButton, GatheredRowItem } from "./ListRows";
import { DeviceTag } from "./parts";
import { watchHost, type Presence } from "./presence";
import { botAskTag, GROUP_TITLE, LEGACY_OWN_GROUPS, OWN_LINE_KINDS, ownCount, ownGroups, ownMark, pinnedFirst, type GroupId, type OwnLineKind, type OwnLines, type PhoneMission } from "./protocol";
import { setListScope, useOwnLines, usePhone } from "./store";

/** A saved computer this phone can connect to: one that refused this phone's credential is not listed. */
export type ConnectableHost = PairedHost & { credential: string };

/** What the list says of its computers, apart from when each was last seen. */
const told = (hosts: readonly ConnectableHost[]) => JSON.stringify(hosts.map((host) => ({ ...host, lastSeen: null })));

/** The computers this phone keeps that can connect, in the order it keeps them; null while they are read or when they cannot be. */
export function useConnectableHosts(): ConnectableHost[] | null {
  const [hosts, setHosts] = useState<ConnectableHost[] | null>(null);
  // Read again for each computer the page opens on and after every change saved since, such as the name a hello gave a computer.
  const room = usePhone((s) => s.room);
  useEffect(() => {
    let live = true;
    const read = () => void hostStore().list().then(
      (saved) => {
        if (!live) return;
        const next = saved.filter((host): host is ConnectableHost => host.credential !== null);
        // The same list again keeps its identity, so reading it again reconnects no watched computer.
        setHosts((now) => (now && told(now) === told(next) ? now : next));
      },
      () => { if (live) setHosts(null); },
    );
    read();
    const stop = onHostsChanged(read);
    return () => { live = false; stop(); };
  }, [room]);
  return hosts;
}

/**
 * 모두 and each computer by name. 모두 and this computer stay on this page; another computer opens its own list in its place
 * (`openAddress`), or through the start page when it needs another phone protocol's bundle (B55).
 */
export function ComputerChoice({ hosts, activeRoom }: { hosts: readonly GatheredHost[]; activeRoom: string }) {
  const { t } = useInterfaceTranslation();
  const scope = usePhone((s) => s.listScope);
  return (
    // One line that scrolls sideways: a phone paired with many computers keeps its list where it was.
    <div className="-mx-xl mt-sm overflow-x-auto px-xl pb-xs [scrollbar-width:none]">
    <ToggleGroup
      type="single"
      variant="pill"
      aria-label={t("mobile.gather.computers")}
      className="flex-nowrap"
      value={scope === "all" ? "all" : activeRoom}
      data-phone-computers={scope}
      onValueChange={(value) => {
        // Pressing the chosen chip again unselects it in a toggle group; the list stays where it is.
        if (!value) return;
        if (value === "all") setListScope("all");
        else if (value === activeRoom) setListScope("one");
        else openAddress(hostLink({ room: value }, undefined, true));
      }}
    >
      <ToggleGroupItem value="all" variant="pill" className="min-h-(--size-touch-target) shrink-0 px-md" data-phone-computer-choice="all">{t("mobile.gather.all")}</ToggleGroupItem>
      {hosts.map((host) => (
        <ToggleGroupItem key={host.room} value={host.room} variant="pill" className="min-h-(--size-touch-target) max-w-(--size-mobile-copy) shrink-0 px-md" data-phone-computer-choice={host.room}>
          <span className="truncate">{host.name}</span>
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
    </div>
  );
}

/** The name a row's computer chip shows, or none while the list holds one computer's rows (`computerChip`). */
type Chip = (host: GatheredHost) => string | undefined;

/** How the view watches another computer; the gallery passes values in place of sockets. */
export type Watch = (host: ConnectableHost, changed: (presence: Presence) => void) => () => void;

/** What a watcher connects with: a change to anything else of a computer, such as its name, keeps its watcher as it is. */
const linkOf = (host: ConnectableHost) => JSON.stringify([host.room, host.noiseKey, host.credential, host.protocol, host.direct ?? null]);

/**
 * Watches every other computer while the view is on screen and the page is visible, each on its own connection; a computer that
 * refused this phone is dropped from the phone as the device list does, and is not watched again. A computer whose hello gives
 * it another name is saved by that name, which every list on screen then reads (`onHostsChanged`).
 */
function usePresences(hosts: readonly ConnectableHost[], activeRoom: string, watch: Watch): Record<string, Presence> {
  const [presence, setPresence] = useState<Record<string, Presence>>({});
  const latest = useRef(hosts);
  useEffect(() => { latest.current = hosts; });
  const links = hosts.map(linkOf).join("\n");
  useEffect(() => {
    const hosts = latest.current;
    // Another computer is open: what the others last said before it is not what they say now.
    setPresence({});
    let stops: (() => void)[] = [];
    const renamed = new Set<string>();
    const stop = () => { for (const close of stops) close(); stops = []; };
    const follow = () => {
      stop();
      if (document.hidden) return;
      stops = hosts.filter((host) => host.room !== activeRoom).map((host) => watch(host, (next) => {
        if (next.revoked) {
          void hostStore().revoke(host.room).catch((error: unknown) => console.warn("phone.revoke_failed", { room: host.room, error: String(error) }));
          void dropHostPush(host.room);
        } else if (next.name && next.name !== host.name && !renamed.has(host.room)) {
          // A computer that now calls itself otherwise is kept by that name, once, as the open computer's hello renames it (`connection.ts`).
          renamed.add(host.room);
          void hostStore().save({ ...host, name: next.name }).catch((error: unknown) => console.warn("phone.rename_failed", { room: host.room, error: String(error) }));
        }
        setPresence((all) => ({ ...all, [host.room]: next }));
      }));
    };
    follow();
    document.addEventListener("visibilitychange", follow);
    return () => { stop(); document.removeEventListener("visibilitychange", follow); };
  }, [links, activeRoom, watch]);
  return presence;
}

/** Another computer's automation that stopped for a person, in the gathered view in the group its core puts it in, 내 차례, with that computer's mark. */
type OtherAsk = { host: GatheredHost; ask: GatheredAsk };

/** Another computer's once automation whose run ended, in the gathered view in the group its core puts it in, 읽을 것, with that computer's mark. */
type OtherLook = { host: GatheredHost; look: GatheredLook };

/** Another computer's mission that is its own item, in the gathered view in the group its core puts it in, 내 차례, with that computer's mark. */
type OtherMission = { host: GatheredHost; mission: PhoneMission };

/** Another computer's Hide Bot question, in the gathered view in the group its core puts it in, 내 차례, with that computer's mark (PRD Hide Bot 2 B37). */
type OtherBotAsk = { host: GatheredHost } & GatheredBotAsk;

/**
 * 모두: every group of this computer and of every other one whose list arrived, each row with its computer's mark, then one
 * line for each computer still connecting, out of reach or speaking another phone protocol (B62), this one included, so a page
 * opened on a computer that is off still gathers the others; and one line for each computer whose list left agents out.
 */
export function GatheredList({ hosts, activeRoom, dim, watch = watchHost }: { hosts: readonly ConnectableHost[]; activeRoom: string; dim: boolean; watch?: Watch }) {
  const { t } = useInterfaceTranslation();
  const groups = usePhone((s) => s.groups);
  const ownHere = useOwnLines();
  const hereGroups = usePhone((s) => s.ownLineGroups);
  const omittedHere = usePhone((s) => s.agentsOmitted);
  const unreachable = usePhone((s) => s.unreachable);
  const presence = usePresences(hosts, activeRoom, watch);
  const here = hosts.find((host) => host.room === activeRoom);
  const others = hosts.filter((host) => host.room !== activeRoom && !presence[host.room]?.revoked);
  const listed = others.filter((host) => presence[host.room]?.gathered);
  const gathered = gatherGroups([
    ...(here && groups ? [{ host: here, here: true, groups: pinnedFirst(groups) }] : []),
    ...listed.map((host) => ({ host, here: false, groups: pinnedFirst(presence[host.room]!.gathered!) })),
  ]);
  const otherAsks: OtherAsk[] = listed.flatMap((host) => (presence[host.room]?.asks ?? []).map((ask) => ({ host, ask })));
  const otherLooks: OtherLook[] = listed.flatMap((host) => (presence[host.room]?.looks ?? []).map((look) => ({ host, look })));
  const otherMissions: OtherMission[] = listed.flatMap((host) => (presence[host.room]?.missions ?? []).map((mission) => ({ host, mission })));
  const otherBots: OtherBotAsk[] = listed.flatMap((host) => (presence[host.room]?.botAsks ?? []).map((ask) => ({ host, ...ask })));
  // Each computer's own lines stand in the group its own core puts them in (operator decision 2026-12-03).
  const groupsOf = (host: GatheredHost) => presence[host.room]?.ownGroups ?? LEGACY_OWN_GROUPS;
  const ownLines: OwnLines[] = [
    ...ownHere,
    ...otherBots.map(({ host }) => ({ kind: "desk_asks" as const, group: groupsOf(host).desk_asks, count: 1 })),
    ...otherAsks.map(({ host }) => ({ kind: "automation_asks" as const, group: groupsOf(host).automation_asks, count: 1 })),
    ...otherMissions.map(({ host }) => ({ kind: "mission_asks" as const, group: groupsOf(host).mission_asks, count: 1 })),
    ...otherLooks.map(({ host }) => ({ kind: "automation_looks" as const, group: groupsOf(host).automation_looks, count: 1 })),
  ];
  const inGroup = <T extends { host: GatheredHost }>(items: readonly T[], kind: OwnLineKind, id: GroupId) => items.filter(({ host }) => groupsOf(host)[kind] === id);
  const chip = computerChip([
    ...gathered.flatMap((group) => [...group.rows, ...group.more]),
    ...(here && ownHere.some((line) => line.count > 0) ? [{ host: here }] : []),
    ...otherBots, ...otherAsks, ...otherMissions, ...otherLooks,
  ]);
  const ownLine = here ? hereLine(groups !== null, unreachable) : null;
  const lines = [
    ...(here && ownLine ? [{ host: here, line: ownLine }] : []),
    ...others.flatMap((host) => {
      const line = hostLine(presence[host.room]);
      return line ? [{ host, line }] : [];
    }),
  ];
  const omitted = [
    ...(here && groups && omittedHere > 0 ? [{ host: here, count: omittedHere }] : []),
    ...listed.flatMap((host) => {
      const count = presence[host.room]?.omitted ?? 0;
      return count > 0 ? [{ host, count }] : [];
    }),
  ];
  return (
    <div data-phone-gathered-list="">
      {ownGroups(gathered.map((group) => group.group), ownLines).map((id) => {
        const group = gathered.find((one) => one.group === id);
        const own = ownCount(ownLines, id);
        const ownRows = (
          <OwnLineRows
            id={id}
            here={here}
            hereKinds={OWN_LINE_KINDS.filter((kind) => hereGroups[kind] === id)}
            bots={inGroup(otherBots, "desk_asks", id)}
            asks={inGroup(otherAsks, "automation_asks", id)}
            missions={inGroup(otherMissions, "mission_asks", id)}
            looks={inGroup(otherLooks, "automation_looks", id)}
            chip={chip}
          />
        );
        return group ? <GatheredSection key={id} group={group} own={own} ownRows={ownRows} dim={dim} chip={chip} /> : (
          <section key={id} className="px-xl pt-lg" data-phone-group={id}>
            <GatheredHead group={id} count={own} />
            {ownRows}
          </section>
        );
      })}
      {gathered.length === 0 && ownLines.every((line) => line.count === 0) && (groups || listed.length > 0) ? (
        <p className="px-lg py-xxl text-center text-title text-muted-foreground" data-phone-gathered-empty="">{t("mobile.gather.empty")}</p>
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
  );
}

/**
 * Every computer's own lines in group `id`, kind by kind: this computer's those its core puts there (`hereKinds`), opening here, and
 * another's those its own core puts there, opening on that computer.
 */
function OwnLineRows({ id, here, hereKinds, bots, asks, missions, looks, chip }: { id: GroupId; here: GatheredHost | undefined; hereKinds: readonly OwnLineKind[]; bots: readonly OtherBotAsk[]; asks: readonly OtherAsk[]; missions: readonly OtherMission[]; looks: readonly OtherLook[]; chip: Chip }) {
  const mine = (kind: OwnLineKind) => (hereKinds.includes(kind) ? <OwnRows kind={kind} group={id} computer={here ? chip(here) : undefined} /> : null);
  return (
    <>
      {mine("desk_asks")}
      {bots.length > 0 ? (
        <ul data-phone-gathered-bot-asks={bots.length}>
          {bots.map(({ host, ask, bot }) => (
            <BotAskRow key={`${host.room}|${ask.id}`} ask={ask} bot={bot} computer={chip(host)} onOpen={() => openAddress(hostLink(host, botAskTag(ask.id)))} />
          ))}
        </ul>
      ) : null}
      {mine("automation_asks")}
      {asks.length > 0 ? (
        <ul className="divide-y divide-border border-b border-border" data-phone-gathered-asks={asks.length}>
          {asks.map(({ host, ask }) => <OtherAskRow key={`${host.room}|${ask.id}`} host={host} ask={ask} computer={chip(host)} />)}
        </ul>
      ) : null}
      {mine("mission_asks")}
      {missions.length > 0 ? (
        <ul data-phone-gathered-missions={missions.length}>
          {missions.map(({ host, mission }) => (
            <li key={`${host.room}|${mission.id}`} data-phone-gathered-mission={`${host.room}|${mission.id}`}>
              <OtherMissionAskRow mission={mission} computer={chip(host)} onOpen={() => openAddress(missionLink(host, mission.id))} />
            </li>
          ))}
        </ul>
      ) : null}
      {mine("automation_looks")}
      {looks.length > 0 ? (
        <ul data-phone-gathered-looks={looks.length}>
          {looks.map(({ host, look }) => <OtherLookRow key={`${host.room}|${look.id}`} host={host} look={look} group={id} computer={chip(host)} />)}
        </ul>
      ) : null}
    </>
  );
}

function OtherAskRow({ host, ask, computer }: OtherAsk & { computer: string | undefined }) {
  const { t } = useInterfaceTranslation();
  return (
    <li className="relative" data-phone-gathered-ask={`${host.room}|${ask.id}`}>
      <RowOverlayButton aria-label={`${t("mobile.automations.open", { name: ask.name })}, ${host.name}`} hover={false} className="active:bg-accent" onClick={() => openAddress(automationLink(host, ask.id))} />
      <div className="pointer-events-none relative flex min-h-(--size-touch-target) items-center gap-sm py-md">
        <StatusMark mark="turn" />
        <span className="flex min-w-0 flex-1 flex-col items-start gap-xs">
          <span className="flex min-w-0 items-center gap-xs"><AutomationMark kind={ask.once ? "once" : "repeat"} className="size-(--size-icon)" /><AskLine name={ask.name} reason={ask.reason} /></span>
          {computer ? <DeviceTag label={computer} computer /> : null}
        </span>
        <ChevronRightIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-muted-foreground" />
      </div>
    </li>
  );
}

function OtherLookRow({ host, look, group, computer }: OtherLook & { group: GroupId; computer: string | undefined }) {
  const { t } = useInterfaceTranslation();
  return (
    <li className="relative" data-phone-gathered-look={`${host.room}|${look.id}`}>
      <RowOverlayButton aria-label={`${t("mobile.automations.open", { name: look.name })}, ${host.name}`} hover={false} className="active:bg-accent" onClick={() => openAddress(automationLink(host, look.id))} />
      <div className="pointer-events-none relative flex min-h-(--size-touch-target) items-center gap-sm py-md">
        <StatusMark mark={ownMark(group)} />
        <span className="flex min-w-0 flex-1 flex-col items-start gap-xs">
          <span className="flex min-w-0 items-center gap-xs"><AutomationMark kind="once" className="size-(--size-icon)" /><span className="break-keep text-body font-medium text-foreground wrap-anywhere">{look.name}</span></span>
          <span className="break-keep text-body wrap-anywhere"><PhoneLookLine automation={look} /></span>
          {computer ? <DeviceTag label={computer} computer /> : null}
        </span>
        <ChevronRightIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-muted-foreground" />
      </div>
    </li>
  );
}

function GatheredHead({ group, count }: { group: GroupId; count: number }) {
  const { t } = useInterfaceTranslation();
  return (
    <h2 className={`flex gap-sm pb-xs text-subhead ${group === "needs_you" ? "font-semibold text-warning" : "text-muted-foreground"}`}>
      <span>{t(GROUP_TITLE[group])}</span>
      <span className="font-mono" data-phone-group-count={count}>{count}</span>
    </h2>
  );
}

/** `own` and `ownRows`: the lines with no agent row the core counts in the group, 내 차례's asks or 읽을 것's once automation results. */
function GatheredSection({ group, own, ownRows, dim, chip }: { group: GatheredGroup; own: number; ownRows: React.ReactNode; dim: boolean; chip: Chip }) {
  const { t } = useInterfaceTranslation();
  const [opened, setOpened] = useState(false);
  const id = group.group;
  return (
    <section className="px-xl pt-lg" data-phone-group={id}>
      <GatheredHead group={id} count={group.count + own} />
      {ownRows}
      <ul className="divide-y divide-border border-b border-border">
        {[...group.rows, ...(opened ? group.more : [])].map((item) => <GatheredRowItem key={`${item.host.room}|${item.row.kind === "agent" ? `${item.row.device_id}|${item.row.pane_id}` : item.row.sleep_id}`} item={item} dim={dim} computer={chip(item.host)} />)}
        {group.more.length > 0 && !opened ? (
          <li>
            <FoldButton
              label={t("mobile.more", { count: group.more.length })}
              note={group.moreAsleep > 0 ? t("mobile.moreAsleep", { count: group.moreAsleep }) : null}
              data-phone-fold={`gather:${id}`}
              onOpen={() => setOpened(true)}
            />
          </li>
        ) : null}
      </ul>
    </section>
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
        <span className="min-w-0 flex-1 break-keep wrap-anywhere">{t("mobile.gather.update", { name })}</span>
      ) : (
        <>
          <span className="min-w-0 flex-1 truncate">{name}</span>
          <span className="shrink-0 text-muted-foreground">{t(line === "connecting" ? "mobile.relay.connecting" : "mobile.disconnected")}</span>
        </>
      )}
    </li>
  );
}
