// The phone app's screens (PRD mobile-companion D-08, B11-B16, B19-B23,
// B30, B38): pairing, the refused and unpaired guidance, and the list; the
// detail is `Detail.tsx`. Every value comes from the store the socket writes.

import { useEffect, useRef, useState, type ReactNode } from "react";
import { useInterfaceTranslation } from "../i18n/translator";
import { Button } from "../components/ui/button";
import { closeDetail, pairNow } from "./connection";
import { AutomationDetail } from "./AutomationDetail";
import { Detail } from "./Detail";
import { MissionDetail } from "./MissionDetail";
import { MissionsScreen } from "./MissionsScreen";
import { PrDetail } from "./PrDetail";
import { PrsScreen } from "./PrsScreen";
import { SettingsScreen } from "./SettingsScreen";
import { BotRoom } from "./BotRoom";
import { BotStart, BotThread } from "./BotThread";
import { BotThreadList } from "./BotThreadList";
import { REFUSAL_NOTICE, noticeText } from "./protocol";
import { useAppNotices } from "./useAppNotices";
import { automationOf, closeSettings, missionOf, outOfReach, usePhone } from "./store";
import { appHost } from "./appHost";
import { hostedPhone, PHONE_PROTOCOL } from "./relayRuntime";
import { ListScreen } from "./ListScreen";
import { OfflineText } from "./OfflineText";
import { Landing, DeviceIdentity } from "./Landing";
import { VersionScreen } from "./HostList";
import { HOST_LIST_LINK } from "./hosts";
import { DemoBar } from "./Demo";
import { StillReaderContext } from "../pageStills";
import { SentFileOpenerContext, SentPictureReaderContext } from "../sentPictures";
import { LinkOpenContext, type LinkOpener } from "../linkOpen";
import { PicturePreview } from "../components/conversation/image-preview";
import { TooltipProvider } from "../components/ui/tooltip";
import { openSentFile, phoneSentPictures, phoneStillSource } from "./stills";
import { SentFileViewer } from "./Looks";
import { KeptLookViewer } from "./KeptLooks";
import { StartSheet } from "./StartSheet";
import { openWebPage } from "./webPage";
import { ThreadAutos } from "../components/desk/thread-face";
import { PHONE_THREAD_AUTOS } from "./botAutomations";
import { PHONE_TALK_BOTS } from "./botDesk";
import { TalkBots } from "../components/desk/bot-talk";

export function App() {
  const demo = usePhone((s) => s.demo);
  useAppNotices(!demo);
  // Every screen stands in one box of its own rather than on the page, so a list bounces at its ends in the iOS app, whose page
  // does not, and a demo's bar stays over it. A browser's toolbar no longer folds away for a list, as it never did for a conversation.
  return (
    <Shared>
      <div className="flex h-full flex-col">
        {demo ? <DemoBar /> : null}
        <div className="min-h-0 flex-1 overflow-y-auto overscroll-y-contain" data-phone-scroller=""><Screens /></div>
      </div>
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
              {/* Opened from any list's `+`, and once started it goes down over the list it turns to. */}
              <StartSheet />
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
