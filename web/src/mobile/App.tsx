import { ConnectionLine, OfflineText } from "./OfflineText";
// The phone app's screens (PRD mobile-companion D-08, B11-B16, B19-B23,
// B30, B38): pairing, the refused and unpaired guidance, and the list; the
// detail is `Detail.tsx`. Every value comes from the store the socket writes.

import { PlusIcon, XIcon } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useInterfaceTranslation } from "../i18n/translator";
import { Button } from "../components/ui/button";
import { closeDetail, openStartSheet, pairNow } from "./connection";
import { AutomationDetail } from "./AutomationDetail";
import { Detail } from "./Detail";
import { GroupHead, GroupRows } from "./ListRows";
import { MissionDetail } from "./MissionDetail";
import { MissionsScreen } from "./MissionsScreen";
import { PrDetail } from "./PrDetail";
import { PrsScreen } from "./PrsScreen";
import { SettingsScreen } from "./SettingsScreen";
import { StartSheet } from "./StartSheet";
import { UsageRings } from "./UsageRings";
import { SettingsButton, TabBar } from "./TabBar";
import { BotRoom } from "./BotRoom";
import { BotSection, botTileItems } from "./BotsScreen";
import { BotStart, BotThread } from "./BotThread";
import { BotThreadList } from "./BotThreadList";
import { useKeptTop } from "./keptTop";
import { ScreenHead } from "./layout";
import {
  REFUSAL_NOTICE,
  headerLine,
  machinesName,
  noticeText,
  ownCount,
  type OwnListed,
} from "./protocol";
import { closeStaleNotifications } from "./push";
import { useAppNotices } from "./useAppNotices";
import { drawnGroups, hostLine, ownLinesOf, turnBeyond } from "./gather";
import { automationOf, closeSettings, heardLists, missionOf, outOfReach, ownListed, patch, useOwnRows, usePhone } from "./store";
import { appHost } from "./appHost";
import { hostedPhone, PHONE_PROTOCOL } from "./relayRuntime";
import { HostPicker } from "./HostPicker";
import { Landing, DeviceIdentity } from "./Landing";
import { VersionScreen } from "./HostList";
import { ADD_DEVICE_LINK, HOST_LIST_LINK, type PairedHost } from "./hosts";
import { hintedMachine, markHinted, readHinted } from "./addHint";
import { DemoBar } from "./Demo";
import { GatheredList, HostLines, TurnBeyondLine, useDeviceLine, type GatheredStage } from "./Gathered";
import { StillReaderContext } from "../pageStills";
import { SentFileOpenerContext, SentPictureReaderContext } from "../sentPictures";
import { LinkOpenContext, type LinkOpener } from "../linkOpen";
import { PicturePreview } from "../components/conversation/image-preview";
import { TooltipProvider } from "../components/ui/tooltip";
import { openSentFile, phoneSentPictures, phoneStillSource } from "./stills";
import { SentFileViewer } from "./Looks";
import { KeptLooks, KeptLookViewer } from "./KeptLooks";
import { openWebPage } from "./webPage";
import { ThreadAutos } from "../components/desk/thread-face";
import { PHONE_THREAD_AUTOS } from "./botAutomations";
import { PHONE_TALK_BOTS } from "./botDesk";
import { TalkBots } from "../components/desk/bot-talk";

export function App() {
  const demo = usePhone((s) => s.demo);
  useAppNotices(!demo);
  // The bar sits over the screen the sample host draws, which scrolls beneath it as it does alone.
  return (
    <Shared>
      {demo ? (
        <div className="flex h-full flex-col">
          <DemoBar />
          <div className="min-h-0 flex-1 overflow-y-auto" data-phone-scroller=""><Screens /></div>
        </div>
      ) : <Screens />}
    </Shared>
  );
}

/**
 * What the desktop's parts the phone draws with need around them: the hints of a part's buttons (`ImagePreview`'s ‹ ›, which
 * a press never opens), the readers of a mission step's kept pictures and of the pictures the operator sent, over the phone
 * link (`pageStills.ts`, `sentPictures.ts`, `stills.ts`), the second only from a computer that sends them, and the one picture
 * a conversation has open large (`PicturePreview`), which a session's and a bot thread's messages open theirs in.
 */
function Shared({ children }: { children: ReactNode }) {
  // A picture is read only over a live link, so a short loss spends none of its tries; what is drawn stays, and a file stays a press.
  const reads = usePhone((s) => s.sentFiles && s.connected);
  const opens = usePhone((s) => s.sentFiles && !outOfReach(s));
  return (
    <TooltipProvider>
      <StillReaderContext.Provider value={phoneStillSource}>
        <SentPictureReaderContext.Provider value={reads ? phoneSentPictures : null}>
          {/* A sent file the conversation draws no picture of opens full screen over the screen it was pressed on (mission-135 tray-phone). */}
          <SentFileOpenerContext.Provider value={opens ? openSentFile : null}>
            <LinkOpenContext.Provider value={PHONE_LINKS}>
              <ThreadAutos.Provider value={PHONE_THREAD_AUTOS}>
                <TalkBots.Provider value={PHONE_TALK_BOTS}>
                  <PicturePreview>{children}</PicturePreview>
                </TalkBots.Provider>
              </ThreadAutos.Provider>
              <SentFileViewer />
              <KeptLookViewer />
            </LinkOpenContext.Provider>
          </SentFileOpenerContext.Provider>
        </SentPictureReaderContext.Provider>
      </StillReaderContext.Provider>
    </TooltipProvider>
  );
}

/**
 * Where a link in an agent's words goes on the phone (`MarkdownText`, a session's conversation and a Hide Bot thread, and the phone's
 * own Markdown): where a page an agent opened as a View goes (`openWebPage`).
 */
const PHONE_LINKS: LinkOpener = {
  open: openWebPage,
  modifier: () => false,
};

function Screens() {
  const { t } = useInterfaceTranslation();
  const screen = usePhone((s) => s.screen);
  const detail = usePhone((s) => s.detail);
  const name = usePhone((s) => s.macName);
  const deviceProtocol = usePhone((s) => s.deviceProtocol);
  const tab = usePhone((s) => s.tab);
  const settingsOpen = usePhone((s) => s.settingsOpen);
  const missionOpen = usePhone((s) => s.missionOpen);
  const missionHere = usePhone((s) => missionOf(s.missions, s.missionOpen) !== null);
  const automationHere = usePhone((s) => automationOf(s.automations, s.automationOpen) !== null);
  const prOpen = usePhone((s) => s.prOpen);
  const automationOpen = usePhone((s) => s.automationOpen);
  const bot = usePhone((s) => s.bots?.bots.find((one) => one.id === s.botOpen) ?? null);
  const thread = usePhone((s) => s.threadOpen);
  const start = usePhone((s) => s.startOpen);
  const threads = usePhone((s) => s.threadsOpen);
  const pendingOpen = usePhone((s) => s.pendingOpen);
  const away = usePhone(outOfReach);
  const relayError = usePhone((s) => s.relayError);
  // A notification that opens the app opens the detail, not the list that happens to arrive before it. An offline or refused
  // connection still exposes its normal recovery controls rather than leaving a steady surface forever. Once the page has drawn a
  // computer's screen, another computer switched to on an agent keeps its head and tabs while the agent waits for the new list.
  const drawn = useRef(false);
  const waiting = appHost() && pendingOpen !== null && !detail && !away && !relayError && !drawn.current;
  useEffect(() => { if (screen === "app" && !waiting) drawn.current = true; });
  if (screen === "starting") return <main className="min-h-full" />;
  if (screen === "version") return <VersionScreen t={t} name={name} protocol={deviceProtocol} app={String(PHONE_PROTOCOL)} />;
  if (screen === "pair") return <PairScreen />;
  if (screen === "refused") return <Guidance refused />;
  if (screen === "unpaired") return <Guidance refused={false} />;
  if (waiting) return <main className="min-h-full" />;
  // A worker or a Conductor opened from a mission step is the agent's own detail, on either tab (B36).
  if (detail) return <Detail onBack={closeDetail} />;
  // Settings opens from the button at the top of every list (PRD Hide Bot 2 B35), over whichever tab it was pressed on.
  if (settingsOpen) return <SettingsScreen onBack={closeSettings} />;
  // A page asked for before its computer's list came, or one the kept list is from before, waits on that list's screen, head and tabs drawn.
  if (tab === "missions") return missionOpen && missionHere ? <MissionDetail /> : <MissionsScreen />;
  if (tab === "prs") return prOpen ? <PrDetail /> : <PrsScreen />;
  // An automation's page and a bot's room open over the 에이전트 tab, whose bot section leads its list (mission-131).
  if (automationOpen && automationHere) return <AutomationDetail />;
  // One page of the bot at a time, over its conversation (contract B21).
  if (bot) {
    if (thread !== null) return <BotThread bot={bot} thread={thread} />;
    if (start !== null && bot.conversation) return <BotStart bot={bot} conversation={bot.conversation.number} item={start} />;
    return threads ? <BotThreadList bot={bot} /> : <BotRoom bot={bot} />;
  }
  return <ListScreen />;
}

/** The page the QR opens (B11). */
function PairScreen() {
  const { t } = useInterfaceTranslation();
  const macName = usePhone((s) => s.macName);
  const [pairing, setPairing] = useState(false);
  const away = usePhone(outOfReach);
  return (
    <Landing note={<>{hostedPhone() ? <>{t("mobile.relay.encrypted")}<br /></> : null}{t("mobile.pair.expiry")}</>}>
      <DeviceIdentity name={macName || t("mobile.mac")} large />
      <p className="max-w-(--size-mobile-copy) text-subhead leading-relaxed text-subtle-foreground">{t("mobile.pair.description")}</p>
      <Button
        variant="secondary"
        className="h-(--size-touch-target) rounded-lg px-xl text-subhead"
        disabled={pairing}
        data-phone-pair="true"
        onClick={() => { setPairing(true); pairNow(); }}
      >
        {t("mobile.pair.connect")}
      </Button>
      {away && hostedPhone() ? <p role="status" className="text-body text-muted-foreground"><OfflineText /></p> : null}
    </Landing>
  );
}

/** No credential, or one hided refused for good (B13, B14, B16). */
function Guidance({ refused }: { refused: boolean }) {
  const { t } = useInterfaceTranslation();
  const refusal = usePhone((s) => s.refusal);
  const relayError = usePhone((s) => s.relayError);
  const text = noticeText(t, refused && refusal ? REFUSAL_NOTICE[refusal] : REFUSAL_NOTICE.no_credential);
  return (
    <Landing>
      <p role={refused ? "alert" : undefined} className="max-w-(--size-mobile-copy) break-keep text-title leading-relaxed text-foreground" data-phone-guidance={refused ? (refusal ?? "revoked") : "unpaired"}>
        {relayError ? t(`mobile.relay.${relayError}`) : text}
      </p>
      {refused && refusal !== "phone_limit" && refusal !== "no_credential" ? <p className="text-subhead text-muted-foreground">{noticeText(t, REFUSAL_NOTICE.no_credential)}</p> : null}
      {hostedPhone() ? <Button variant="secondary" className="min-h-(--size-touch-target) px-xl text-subhead" onClick={() => location.assign(HOST_LIST_LINK)}>{t("mobile.relay.choose")}</Button> : null}
    </Landing>
  );
}

function standalone(): boolean {
  // The app is installed by being the app.
  if (appHost()) return true;
  const iosStandalone = (navigator as Navigator & { standalone?: boolean }).standalone === true;
  return iosStandalone || window.matchMedia("(display-mode: standalone)").matches;
}

/**
 * `hosted` and `picker` are the gallery's: the list as a hosted phone draws it,
 * with the device sheet already open on the Mac it names. A phone passes none.
 */
export function ListScreen({ hosted = hostedPhone(), picker, gathered }: { hosted?: boolean; picker?: { room: string; open: boolean }; /** The gallery's: the computer the page is open on and how other computers are watched, in place of the address and sockets. */ gathered?: GatheredStage }) {
  const { t } = useInterfaceTranslation();
  const macName = usePhone((s) => s.macName);
  const otherPhones = usePhone((s) => s.otherPhones);
  const connected = usePhone((s) => s.connected);
  const groups = usePhone((s) => s.groups);
  const omitted = usePhone((s) => s.agentsOmitted);
  const devices = usePhone((s) => s.devices);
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
  const demo = usePhone((s) => s.demo);
  // A hosted phone paired with two computers or more chooses between all of them and this one (PRD device-connect-iroh B55).
  const { hosts, computers, revoked, activeRoom, presence, retrying, line: deviceLine } = useDeviceLine(hosted, gathered);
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
  const screen = useKeptTop(gatheredView ? "agents:all" : `agents:${activeRoom ?? ""}`, {
    turn: activeRoom,
    whole: groups !== null && (!gatheredView || computers!.every((host) => host.room === activeRoom || presence[host.room]?.gathered || hostLine(presence[host.room]) !== "connecting")),
  });
  return (
    <main ref={screen} className="flex min-h-full flex-col">
      {/* The computer's name is the screen's title (Doop 01); on the hosted phone it opens the device sheet. */}
      <ScreenHead
        retrying={retrying}
        ownDot={hosted && !(computers && activeRoom)}
        data-phone-connected={connected ? "true" : "false"}
        data-phone-header={!hosted && macName ? headerLine(t, macName, otherPhones, devices) : undefined}
        title={computers && activeRoom ? t("mobile.tab.agents") : hosted ? <HostPicker name={macName} activeRoom={picker?.room} defaultOpen={picker?.open} /> : <span className="block truncate pr-xs">{macName ? machinesName(macName, devices) : "hide"}</span>}
        line={deviceLine ?? (otherPhones > 0 ? t("mobile.otherPhonesLine", { count: otherPhones }) : null)}
        action={
          <>
            <UsageRings
              grouped={gatheredView}
              computers={gatheredView && computers ? computers.map((host) => ({ key: host.room, name: host.name, usage: host.room === activeRoom ? usage : presence[host.room]?.usage })) : [{ key: "open", name: macName ?? "hide", usage }]}
            />
            <Button variant="ghost" size="icon" aria-label={t("mobile.start.title")} data-phone-start="true" className="-mr-xs size-(--size-touch-target) text-foreground" onClick={openStartSheet}>
              <PlusIcon aria-hidden="true" className="size-(--size-icon-lg)" />
            </Button>
            <SettingsButton />
          </>
        }
      />
      {/* Out of reach, or with nothing of the computer to draw yet (its first opening): one line says which. */}
      <ConnectionLine waiting={groups === null && !(computers && activeRoom && scope === "all")} className="mt-md" />
      <KeptLooks />
      {relayError === "storage" || relayError === "loadError" ? <p role="alert" className="px-lg text-warning">{t(`mobile.relay.${relayError}`)}</p> : null}
      {installHint && !standalone() ? <InstallHint /> : null}
      {hosted && hosts ? <AddMachineHint hosts={hosts} /> : null}
      {/* The bots lead the 에이전트 tab, as the desktop sidebar's bots stand above its task list (mission-131, 2026-12-06). */}
      <BotSection tiles={botTileItems(bots?.bots, computers && activeRoom && scope === "all" ? { hosts: computers, activeRoom, presence } : undefined)} dim={dim} />
      {computers && activeRoom && scope === "all" ? <GatheredList hosts={computers} revoked={revoked} activeRoom={activeRoom} dim={dim} presence={presence} /> : <div className={dim ? "opacity-(--opacity-dimmed)" : undefined} aria-busy={dim}>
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
              <GroupHead group={id} count={count} />
              <GroupRows group={group ?? { group: id, count: 0, rows: [] }} own={ownRows.filter((rows) => rows.group === id)} />
              {id === "needs_you" && beyond > 0 ? <TurnBeyondLine name={macName ?? "hide"} count={beyond} /> : null}
            </section>
          );
        }) : null}
        {groups && omitted > 0 ? (
          <p className="px-xl py-md text-body text-muted-foreground" data-phone-agents-omitted={omitted}>{t("mobile.omitted", { count: omitted })}</p>
        ) : null}
      </div>}
      {/* The last computer left to gather from shows its own list; the one that let this phone go still says so under it. */}
      {hosted && !demo && !computers ? <HostLines lines={revoked.map((host) => ({ host, line: "revoked" }))} /> : null}
      <TabBar active="agents" />
      <StartSheet />
    </main>
  );
}

/** Shown once after pairing, in a browser tab: keep hide on the Home Screen (B11). */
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

