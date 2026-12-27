// The phone app's screens (PRD mobile-companion D-08, B11-B16, B19-B23,
// B30, B38): which one the store has on view, with the pairing screen and the
// refused and unpaired guidance; the others have files of their own.

import { useState } from "react";
import { Button } from "../components/ui/button";
import { useInterfaceTranslation } from "../i18n/translator";
import { AutomationDetail } from "./AutomationDetail";
import { BotRoom } from "./BotRoom";
import { BotStart, BotThread } from "./BotThread";
import { BotThreadList } from "./BotThreadList";
import { goBack, pairNow } from "./connection";
import { Detail } from "./Detail";
import { VersionScreen } from "./HostList";
import { HOST_LIST_LINK } from "./hosts";
import { DeviceIdentity, Landing } from "./Landing";
import { ListScreen } from "./ListScreen";
import { MissionDetail } from "./MissionDetail";
import { MissionsScreen } from "./MissionsScreen";
import { OfflineText } from "./OfflineText";
import { PrDetail } from "./PrDetail";
import { PrFilePage } from "./PrFilePage";
import { REFUSAL_NOTICE, noticeText } from "./protocol";
import { PrsScreen } from "./PrsScreen";
import { hostedPhone, PHONE_PROTOCOL } from "./relayRuntime";
import { SettingsScreen } from "./SettingsScreen";
import { automationOf, missionOf, outOfReach, usePhone } from "./store";

/** The one screen the store says is on view; a screen under another draws the one it was covered as (`DrawnFrom`). */
export function Screens() {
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
  const prFile = usePhone((s) => s.prFile);
  const automationOpen = usePhone((s) => s.automationOpen);
  const bot = usePhone((s) => s.bots?.bots.find((one) => one.id === s.botOpen) ?? null);
  const thread = usePhone((s) => s.threadOpen);
  const start = usePhone((s) => s.startOpen);
  const threads = usePhone((s) => s.threadsOpen);
  if (screen === "starting") return <main className="min-h-full" />;
  if (screen === "version") return <VersionScreen t={t} name={name} protocol={deviceProtocol} app={String(PHONE_PROTOCOL)} />;
  if (screen === "pair") return <PairScreen />;
  if (screen === "refused") return <Guidance refused />;
  if (screen === "unpaired") return <Guidance refused={false} />;
  // A worker or a Conductor opened from a mission step is the agent's own detail, on either tab (B36).
  if (detail) return <Detail onBack={goBack} />;
  // Settings opens from the foot of the device sheet, over the list whose title opened it, and back returns there.
  if (settingsOpen) return <SettingsScreen onBack={goBack} />;
  // A page asked for before its computer's list came, or one the kept list is from before, waits on that list's screen, head and tabs drawn.
  if (tab === "missions") return missionOpen && missionHere ? <MissionDetail /> : <MissionsScreen />;
  if (tab === "prs") return !prOpen ? <PrsScreen /> : prFile === null ? <PrDetail /> : <PrFilePage />;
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
