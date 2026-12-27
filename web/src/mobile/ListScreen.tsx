// The 에이전트 tab: one computer's list or every computer's together, under its head and the hints that stand over it once.

import { XIcon } from "lucide-react";
import { useEffect, useMemo, useState, type RefObject } from "react";
import { useInterfaceTranslation } from "../i18n/translator";
import { ListMotion, arrive } from "../components/list-motion";
import { Button } from "../components/ui/button";
import { GroupHead, GroupRows, rowMotion } from "./ListRows";
import { UsageRings } from "./UsageRings";
import { TabBar } from "./TabBar";
import { BotSection, botTileItems } from "./BotsScreen";
import { ListConnectionLine } from "./OfflineText";
import { scrollerOf, useKeptTop } from "./keptTop";
import { ScreenHead } from "./layout";
import { ownCount, type OwnListed } from "./protocol";
import { closeStaleNotifications } from "./push";
import { drawnGroups, hostLine, ownLinesOf, turnBeyond } from "./gather";
import { heardLists, outOfReach, ownListed, patch, useOwnRows, usePhone } from "./store";
import { appHost } from "./appHost";
import { hostedPhone } from "./relayRuntime";
import { HostPicker } from "./HostPicker";
import { ADD_DEVICE_LINK, type PairedHost } from "./hosts";
import { hintedMachine, markHinted, readHinted } from "./addHint";
import { GatheredList, TurnBeyondLine, useComputers, type GatheredStage } from "./Gathered";
import { KeptLooks } from "./KeptLooks";

function standalone(): boolean {
  // The app is installed by being the app.
  if (appHost()) return true;
  const iosStandalone = (navigator as Navigator & { standalone?: boolean }).standalone === true;
  return iosStandalone || window.matchMedia("(display-mode: standalone)").matches;
}

/** `hosted` and `devicesOpen` are the gallery's: the list as a hosted phone draws it, with the device sheet already open. A phone passes none. */
export function ListScreen({ hosted = hostedPhone(), devicesOpen, gathered }: { hosted?: boolean; devicesOpen?: boolean; /** The gallery's: the computer the page is open on and how other computers are watched, in place of the address and sockets. */ gathered?: GatheredStage }) {
  const { t } = useInterfaceTranslation();
  const macName = usePhone((s) => s.macName);
  const connected = usePhone((s) => s.connected);
  const groups = usePhone((s) => s.groups);
  const omitted = usePhone((s) => s.agentsOmitted);
  const installHint = usePhone((s) => s.installHint);
  const relayError = usePhone((s) => s.relayError);
  // The lines with no agent row, each in the group the core puts it in: an automation stopped for a person, a mission's own item and a
  // Hide Bot thread that asks in 내 차례 (PRD automations D-12, B23; Hide Bot 2 B37), a once automation's result in 읽을 것 (2026-12-03).
  const ownRows = useOwnRows();
  const own = useMemo(() => ownLinesOf(ownRows), [ownRows]);
  // 내 차례 counts what the core counts there; what the frames did not carry stands as one dim line at its end (mission-135).
  const notices = usePhone((s) => s.notices);
  const beyond = turnBeyond(notices, groups, ownRows);
  const scope = usePhone((s) => s.listScope);
  const bots = usePhone((s) => s.bots);
  const usage = usePhone((s) => s.usage);
  // A hosted phone paired with two computers or more chooses between all of them and this one (PRD device-connect-iroh B55).
  const { hosts, computers, activeRoom, presence, retrying } = useComputers(hosted, gathered);
  // A notice of a line that is no agent's stands while its own frame lists it whole (PRD Hide Bot 2 B37, mission-126), and an
  // agent's while the list left agents out.
  const listed = usePhone((s) => JSON.stringify(ownListed(s)));
  const heard = usePhone(heardLists);
  useEffect(() => {
    if (groups && heard) void closeStaleNotifications(groups, JSON.parse(listed) as OwnListed, omitted === 0);
  }, [groups, heard, listed, omitted]);
  const dim = usePhone(outOfReach);
  // The 에이전트 tab's number follows the list shown: one computer's list hands it back to that computer's own count.
  const gatheredView = Boolean(computers && activeRoom && scope === "all");
  useEffect(() => {
    if (!gatheredView) patch({ gatheredNeedsYou: null });
  }, [gatheredView]);
  // 모든 기기 is one list whichever of its computers is open, whole once each has given its rows or said why not.
  const list = gatheredView ? "agents:all" : `agents:${activeRoom ?? ""}`;
  const whole = groups !== null && (!gatheredView || computers!.every((host) => host.room === activeRoom || presence[host.room]?.gathered || hostLine(presence[host.room]) !== "connecting"));
  const screen = useKeptTop(list, { turn: activeRoom, whole });
  useArrival(screen);
  return (
    <main ref={screen} className="flex min-h-full flex-col" data-phone-list="agents">
      {/* The computer's name, or 모든 기기, is the screen's title and opens the device sheet. */}
      <ScreenHead
        retrying={retrying}
        data-phone-connected={connected ? "true" : "false"}
        title={<HostPicker name={macName} activeRoom={activeRoom} gathers={computers !== null} presence={presence} defaultOpen={devicesOpen} />}
        action={
          <UsageRings
            grouped={gatheredView}
            computers={gatheredView && computers ? computers.map((host) => ({ key: host.room, name: host.name, usage: host.room === activeRoom ? usage : presence[host.room]?.usage })) : [{ key: "open", name: macName ?? "hide", usage }]}
          />
        }
      />
      {/* Out of reach, or with nothing of the computer to draw yet (its first opening): one line says which. */}
      <ListConnectionLine waiting={groups === null && !(computers && activeRoom && scope === "all")} />
      {relayError === "storage" || relayError === "loadError" ? <p role="alert" className="px-lg pt-md text-warning">{t(`mobile.relay.${relayError}`)}</p> : null}
      {installHint && !standalone() ? <InstallHint /> : null}
      {/* The bots lead the 에이전트 tab, as the desktop sidebar's bots stand above its task list (mission-131, 2026-12-06). */}
      <BotSection tiles={botTileItems(bots?.bots, computers && activeRoom && scope === "all" ? { hosts: computers, activeRoom, presence } : undefined)} dim={dim} />
      {/* A row whose state changes slides to its new place, once the list is whole: until then its rows come in and it is put back where it was left. */}
      <ListMotion key={list} root={whole ? screen : STILL}>
      {computers && activeRoom && scope === "all" ? <GatheredList hosts={computers} activeRoom={activeRoom} dim={dim} presence={presence} /> : <div className={dim ? "opacity-(--opacity-dimmed)" : undefined} aria-busy={dim}>
        {/* Empty only when no group has a line either: an automation, a mission, a bot's question or a once automation's result is one. */}
        {groups && groups.every((group) => group.count === 0) && own.every((line) => line.count === 0) && beyond === 0 ? (
          <p className="px-lg py-xxl text-center text-title text-muted-foreground" data-phone-empty="agents">
            {t("mobile.noAgents")}
          </p>
        ) : null}
        {groups ? drawnGroups(groups.map((group) => group.group), own, beyond).map((id) => {
          const group = groups.find((one) => one.group === id);
          const count = (group?.count ?? 0) + ownCount(own, id) + (id === "needs_you" ? beyond : 0);
          if (count === 0) return null;
          return (
            <section key={id} className="px-xl pt-lg" data-phone-group={id}>
              <GroupHead group={id} count={count} holds={[...(group?.rows ?? []), ...(group?.more ?? [])].map((row) => rowMotion(row))} />
              <GroupRows group={group ?? { group: id, count: 0, rows: [] }} own={ownRows.filter((rows) => rows.group === id)} />
              {id === "needs_you" && beyond > 0 ? <TurnBeyondLine name={macName ?? "hide"} count={beyond} /> : null}
            </section>
          );
        }) : null}
        {groups && omitted > 0 ? (
          <p className="px-xl py-md text-body text-muted-foreground" data-phone-agents-omitted={omitted}>{t("mobile.omitted", { count: omitted })}</p>
        ) : null}
      </div>}
      </ListMotion>
      {/* After the list: each comes and goes on its own time, and the rows over it stay where they are. */}
      {hosted && hosts ? <AddMachineHint hosts={hosts} /> : null}
      <KeptLooks />
      <TabBar active="agents" />
    </main>
  );
}

/** A list that moves nothing: the root `ListMotion` reads no row of. */
const STILL: RefObject<HTMLElement | null> = { current: null };

/** How long a started agent may take to come into the list and still be shown as it does. */
const ARRIVES_MS = 15_000;

/** The row of the agent started from this phone comes into the list in sight, lit once (mission-184). */
function useArrival(screen: RefObject<HTMLElement | null>): void {
  const started = usePhone((s) => s.startedAgent);
  const groups = usePhone((s) => s.groups);
  // A row that does not come, or comes once the person left this list, brings nobody back to it.
  useEffect(() => {
    if (!started) return;
    const give = () => { if (usePhone.getState().startedAgent === started) patch({ startedAgent: null }); };
    const timer = window.setTimeout(give, ARRIVES_MS);
    return () => { window.clearTimeout(timer); give(); };
  }, [started]);
  useEffect(() => {
    const list = screen.current;
    const scroller = list && scrollerOf(list);
    const name = started && rowMotion({ kind: "agent", ...started });
    const row = name && [...(list?.querySelectorAll<HTMLElement>("[data-motion-key]") ?? [])].find((one) => one.dataset.motionKey === name);
    if (!row || !list || !scroller) return;
    patch({ startedAgent: null });
    arrive(list, row, scroller);
  }, [screen, started, groups]);
}

/**
 * One line, once: "<machine>도 폰에 추가할 수 있어요" for a machine the open computer opens that runs work of its own and that this
 * phone keeps under no saved computer (PRD device-connect-iroh B56). [추가] starts adding a computer; either it or the close ends
 * that machine's hint for good.
 */
function AddMachineHint({ hosts }: { hosts: readonly PairedHost[] }) {
  const { t } = useInterfaceTranslation();
  const others = usePhone((s) => s.otherMachines);
  const [hinted, setHinted] = useState<readonly string[] | null>(() => {
    try { return readHinted(localStorage); } catch { return null; }
  });
  useEffect(() => { if (hinted === null) patch({ relayError: "storage" }); }, [hinted]);
  const machine = hinted ? hintedMachine(others, hosts, hinted) : null;
  if (!machine) return null;
  const done = () => {
    try { markHinted(localStorage, machine.machine); setHinted(readHinted(localStorage)); return true; }
    catch { patch({ relayError: "storage" }); return false; }
  };
  return (
    <div className="mx-xl mt-md flex items-center gap-sm text-body leading-relaxed text-subtle-foreground" data-phone-add-hint={machine.machine}>
      <span className="min-w-0 flex-1 break-keep">{t("mobile.addHint", { name: machine.name })}</span>
      <Button variant="text" className="min-h-(--size-touch-target) shrink-0 px-none text-body" data-phone-add-hint-add="true" onClick={() => { if (done()) window.location.assign(ADD_DEVICE_LINK); }}>
        {t("mobile.addHintAdd")}
      </Button>
      <Button variant="ghost" size="icon" aria-label={t("common.close")} className="size-(--size-touch-target) text-muted-foreground" data-phone-add-hint-close="true" onClick={() => { done(); }}>
        <XIcon aria-hidden="true" className="size-(--size-icon)" />
      </Button>
    </div>
  );
}

/** Shown once after pairing, in a browser tab: keep hide on the Home Screen (B11). */
function InstallHint() {
  const { t } = useInterfaceTranslation();
  return (
    <div className="mx-xl mt-lg flex items-start gap-sm text-body leading-relaxed text-subtle-foreground" data-phone-install-hint="true">
      <span className="min-w-0 flex-1 break-keep">{t("mobile.installHint")}</span>
      <Button variant="ghost" size="icon" aria-label={t("common.close")} className="size-(--size-touch-target) text-muted-foreground" onClick={() => {
        patch({ installHint: false });
        if (hostedPhone()) { try { localStorage.setItem("hide.phone.installed-hint", "seen"); } catch { patch({ relayError: "storage" }); } }
      }}>
        <XIcon aria-hidden="true" className="size-(--size-icon)" />
      </Button>
    </div>
  );
}

