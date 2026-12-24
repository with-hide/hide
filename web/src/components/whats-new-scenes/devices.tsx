// What's new scene for connecting devices (1.4.0), drawn as Settings › Devices
// draws them: every device one row, its tile, its name with the word for how
// it is reached, one line and its state. Slowly, one step at a time: the
// pointer comes to 기기 추가 and presses it; the window asks what to connect
// with three tiles (폰, SSH 서버, Hide가 있는 컴퓨터) and holds; the pointer
// presses SSH 서버; the window lists the Hosts of ~/.ssh/config, the pointer
// picks one, its card checks whether Hide runs there, then says so with
// 서버로 연결, which the pointer presses; the window closes and the machine's
// row rises in the list, connected as a paired Hide. The phone's QR is the
// phone card's (2), so this card adds a server. The page's intro line and the
// window's are left out so the picture keeps few words. The page's own parts
// and words (`Group`, `DeviceListRow`, `WayBadge`, `AddChoice`, `HostRow`,
// `HostCard`, `HostRead`, `peerLine`, `phoneRowLine`, `devices.*`,
// `pairing.*`). The window is drawn in the picture, not opened as a layer,
// since the scene is a drawing in a window and not the window; the devices
// and the Hosts are examples, never the operator's.

import { LaptopIcon, MonitorIcon, PlusIcon, ServerIcon, SmartphoneIcon } from "lucide-react";
import { useRef } from "react";
import { useInterfaceTranslation } from "../../i18n/translator";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { cn } from "../../lib/utils";
import type { Peer } from "../../pairing";
import { HostCard, HostRead, HostRow } from "../../settings/AddDevice";
import { DeviceListRow } from "../../settings/DeviceListRow";
import { WayBadge } from "../../settings/DeviceWays";
import { AddChoice } from "../../settings/DevicesTab";
import { peerLine, phoneRowLine } from "../../settings/rowLines";
import type { RowLine } from "../../settings/rowLines";
import { Group, Status } from "../settings-rows";
import { Button } from "../ui/button";
import { RadioGroup } from "../ui/radio-group";
import { ScenePointer, usePointerAt } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const DEVICES_LOOP_MS = 13_500;
/** The pointer comes in over the list, then goes to 기기 추가 and presses it. */
const POINTER_IN = 1_000;
const ADD_POINT = 1_600;
const ADD = 2_300;
/** The window asks what to connect; its three tiles hold. */
const CHOOSE = 2_600;
/** The pointer goes to SSH 서버 and presses it. */
const SSH_POINT = 4_000;
const SSH = 4_700;
/** The window lists the Hosts; the pointer picks one, whose card checks it. */
const HOSTS = 5_000;
const HOST_POINT = 5_600;
const HOST = 6_200;
/** The Host answered: Hide runs there, and the card offers 서버로 연결. */
const READ = 7_200;
const CONNECT_POINT = 7_800;
const CONNECT = 8_500;
/** The two Hides connected: the window closes and the machine's row rises in the list. */
const PAIRED = 9_500;
/** The moment a still picture shows: the three tiles. */
export const DEVICES_STILL_MS = 3_200;

const HOST_ALIAS = "home-server";
const NOW = Date.UTC(2026, 11, 6, 6, 10);

type Beat = "list" | "choose" | "hosts" | "paired";

function beatOf(at: number): Beat {
  if (at >= PAIRED) return "paired";
  if (at >= HOSTS) return "hosts";
  if (at >= CHOOSE) return "choose";
  return "list";
}

/** The chosen Host's card: none yet, checking, read, then connecting once 서버로 연결 was pressed. */
function cardOf(at: number): "none" | "looking" | "read" | "connecting" {
  if (at < HOST) return "none";
  if (at < READ) return "looking";
  return at < CONNECT ? "read" : "connecting";
}

/** Where the pointer is, by the part's mark; with no mark, or a part gone, it stays where it was. */
function pointerTarget(at: number): string | null {
  if (at < ADD_POINT) return '[data-scene-device="mini"]';
  if (at < SSH_POINT) return "[data-scene-add]";
  if (at < HOST_POINT) return '[data-add-choice="ssh"]';
  if (at < CONNECT_POINT) return `[data-ssh-host="${HOST_ALIAS}"]`;
  if (at < PAIRED) return "[data-scene-connect]";
  return null;
}

const pressedAt = (at: number) => [ADD, SSH, HOST, CONNECT].some((press) => at >= press && at < press + 500);

export function DevicesScene({ at }: SceneProps) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const scene = useRef<HTMLDivElement>(null);
  const beat = beatOf(at);
  const card = cardOf(at);
  const point = usePointerAt(scene, pointerTarget(at), { left: 60, top: 40 }, at);
  const live = (line: string | null): RowLine => ({ line, warn: false, dimmed: false, status: { tone: "live", text: t("devices.line.ready") } });
  const phone = phoneRowLine({ id: "iphone", name: "iPhone", last_seen_ms: NOW, connected: true, road: "direct", notifications: "on", revoke_at_ms: NOW + 7 * 86_400_000 }, NOW, t, language);
  const joined = peerLine(PEER, "Linux", undefined, false, t);
  return (
    <div ref={scene} className={cn("relative overflow-hidden bg-popover p-lg text-foreground", STAGE_SHAPE)} data-whats-new-scene="devices" data-scene-beat={beat} aria-hidden inert>
      <style>{SCENE_CSS}</style>
      <div className="mb-lg flex justify-end">
        <Button variant="secondary" className="shrink-0" data-scene-add="">
          <PlusIcon aria-hidden="true" />
          {t("devices.addTitle")}
        </Button>
      </div>
      <Group title={t("devices.section.computers")} data-device-section="computers">
        <DeviceListRow icon={LaptopIcon} name="MacBook Pro" say={{ line: `macOS · ${t("devices.line.thisComputer")}`, warn: false, dimmed: false, status: null }} />
        <DeviceListRow icon={ServerIcon} name="Mac mini" badge={<WayBadge way="server" deviceId="mini" />} say={live("macOS")} data-scene-device="mini" />
        {beat === "paired" ? (
          <div className="wns-rise" data-scene-joined={HOST_ALIAS}>
            <DeviceListRow icon={MonitorIcon} name={HOST_ALIAS} say={joined} />
          </div>
        ) : null}
      </Group>
      <Group title={t("mobileSetup.group")} data-device-section="phones">
        <DeviceListRow icon={SmartphoneIcon} name="iPhone" say={phone} />
      </Group>
      {beat === "choose" || beat === "hosts" ? (
        <div className="wns-fade absolute inset-0 flex items-center justify-center bg-scrim p-lg backdrop-blur-(--blur-scrim)" data-scene-window={beat}>
          <div className="flex w-(--size-dialog-wide) max-w-full flex-col gap-md rounded-dialog border border-dialog-border bg-dialog p-lg shadow-modal">
            <span className="text-title font-semibold">{beat === "choose" ? t("devices.addTitle") : t("devices.addKind.ssh")}</span>
            {beat === "choose" ? (
              <>
                <p className="text-body text-muted-foreground">{t("devices.addQuestion")}</p>
                <div className="grid grid-cols-3 gap-sm" data-add-choose="true">
                  <AddChoice icon={SmartphoneIcon} title={t("devices.addKind.phone")} line={t("devices.addKind.phoneLine")} onPick={noop} data-add-choice="phone" />
                  <AddChoice icon={ServerIcon} title={t("devices.addKind.ssh")} line={t("devices.addKind.sshLine")} onPick={noop} data-add-choice="ssh" />
                  <AddChoice icon={LaptopIcon} title={t("devices.addKind.hide")} line={t("devices.addKind.hideLine")} onPick={noop} data-add-choice="hide" />
                </div>
              </>
            ) : (
              <RadioGroup value={card === "none" ? "" : HOST_ALIAS} aria-label={t("devices.hostsAria")} className="wns-fade gap-none divide-y divide-border rounded-md border border-border bg-card" data-scene-card={card}>
                <div>
                  <HostRow choice={{ kind: "available", alias: HOST_ALIAS, address: "me@192.168.0.20:22" }} disabled={false} onShow={null} />
                  {card === "none" ? null : (
                    <HostCard data-add-device-card={HOST_ALIAS}>
                      {card === "looking" ? (
                        <Status tone="pending" data-ssh-look="looking">{t("pairing.ssh.looking")}</Status>
                      ) : (
                        <>
                          <HostRead way={{ kind: "connect", system: "linux", signInAfterRestart: false, then: null }} name={HOST_ALIAS} />
                          <div className="flex flex-wrap items-center gap-md">
                            <Button disabled={card === "connecting"} data-scene-connect="">
                              {card === "connecting" ? t("pairing.ssh.connecting") : t("devices.ways.server")}
                            </Button>
                            {card === "connecting" ? null : <Button variant="text" size="inline">{t("pairing.add.sshOnly")}</Button>}
                          </div>
                        </>
                      )}
                    </HostCard>
                  )}
                </div>
                <HostRow choice={{ kind: "available", alias: "nas", address: "me@192.168.0.30:22" }} disabled={false} onShow={null} />
              </RadioGroup>
            )}
          </div>
        </div>
      ) : null}
      <ScenePointer {...point} shown={at >= POINTER_IN && at < PAIRED} pressed={pressedAt(at)} />
    </div>
  );
}

/** The machine the Host connected as: a paired Hide, each opening the other, connected. */
const PEER: Peer = { key: "scene-home-server", device_id: "home-server", name: HOST_ALIAS, named: false, settings_copy: false, reason: null, update: null, ssh: null, system: "linux", opens: "active", opened_by: "active", connected: true, path: "direct" };

const noop = () => undefined;
