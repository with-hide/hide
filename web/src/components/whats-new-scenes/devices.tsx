// What's new scene for connecting devices (1.4.0), drawn as Settings › Devices
// draws them: every device one row, its tile, its name with the word for how
// it is reached, one line and its state. Slowly, one step at a time: the
// pointer comes to 기기 추가 and presses it; the window asks what to connect
// with three tiles (폰, SSH 서버, Hide가 있는 컴퓨터) and holds; the pointer
// goes to 폰 and presses it; the one QR a phone scans stands in the window and
// holds; the window closes and the phone's row rises in the list, connected.
// The page's intro line is left out so the picture keeps few words. A phone
// runs no agents, so its row has no usage beside it. The page's own parts and
// words (`Group`, `DeviceListRow`, `WayBadge`, `AddChoice`, `QrCode`,
// `phoneRowLine`, `devices.*`, `mobileSetup.*`). The window is drawn in the
// picture, not opened as a layer, since the scene is a drawing in a window and
// not the window; the devices and the code are examples, never the operator's.

import { LaptopIcon, MonitorIcon, PlusIcon, ServerIcon, SmartphoneIcon } from "lucide-react";
import { useRef } from "react";
import { useInterfaceTranslation } from "../../i18n/translator";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { cn } from "../../lib/utils";
import { DeviceListRow } from "../../settings/DeviceListRow";
import { WayBadge } from "../../settings/DeviceWays";
import { AddChoice } from "../../settings/DevicesTab";
import { QrCode } from "../../settings/PhoneRows";
import { phoneRowLine } from "../../settings/rowLines";
import type { RowLine } from "../../settings/rowLines";
import { Group } from "../settings-rows";
import { Button } from "../ui/button";
import { ScenePointer, usePointerAt } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const DEVICES_LOOP_MS = 12_500;
/** The pointer comes in over the list, then goes to 기기 추가 and presses it. */
const POINTER_IN = 1_200;
const ADD_POINT = 1_900;
const ADD = 2_700;
/** The window asks what to connect; its three tiles hold. */
const CHOOSE = 3_000;
/** The pointer goes to 폰 and presses it. */
const PHONE_POINT = 4_600;
const PHONE = 5_400;
/** The one QR stands in the window and holds. */
const QR = 5_700;
const POINTER_OUT = 6_000;
/** The phone scanned: the window closes and the phone's row rises in the list. */
const PAIRED = 8_600;
/** The moment a still picture shows: the three tiles. */
export const DEVICES_STILL_MS = 4_000;

/** An example pairing address for the QR, never a real code. */
const EXAMPLE_CODE = "https://app.withhide.dev/p#example";
const NOW = Date.UTC(2026, 11, 6, 6, 10);

function beatOf(at: number): "list" | "choose" | "qr" | "paired" {
  if (at >= PAIRED) return "paired";
  if (at >= QR) return "qr";
  if (at >= CHOOSE) return "choose";
  return "list";
}

/** Where the pointer is, by the part's mark: over the list, at 기기 추가, over the tiles, at 폰; it stays there once the window has moved on. */
function pointerTarget(at: number): string | null {
  if (at < ADD_POINT) return '[data-scene-device="pc"]';
  if (at < CHOOSE + 400) return "[data-scene-add]";
  if (at < PHONE_POINT) return '[data-add-choice="ssh"]';
  if (at < QR) return '[data-add-choice="phone"]';
  return null;
}

const pressedAt = (at: number) => [ADD, PHONE].some((press) => at >= press && at < press + 500);

export function DevicesScene({ at }: SceneProps) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const scene = useRef<HTMLDivElement>(null);
  const beat = beatOf(at);
  const point = usePointerAt(scene, pointerTarget(at), { left: 60, top: 40 }, at);
  const live = (line: string | null): RowLine => ({ line, warn: false, dimmed: false, status: { tone: "live", text: t("devices.line.ready") } });
  const phone = phoneRowLine({ id: "iphone", name: "iPhone", last_seen_ms: NOW, connected: true, road: "direct", notifications: "on", revoke_at_ms: NOW + 7 * 86_400_000 }, NOW, t, language);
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
        <DeviceListRow icon={ServerIcon} name="Mac mini" badge={<WayBadge way="server" deviceId="mini" />} say={live("macOS")} />
        <DeviceListRow icon={MonitorIcon} name="Windows PC" badge={<WayBadge way="ssh" deviceId="pc" />} say={live("Windows")} data-scene-device="pc" />
      </Group>
      {beat === "paired" ? (
        <div className="wns-rise" data-scene-phone-row="">
          <Group title={t("mobileSetup.group")} data-device-section="phones">
            <DeviceListRow icon={SmartphoneIcon} name="iPhone" say={phone} />
          </Group>
        </div>
      ) : null}
      {beat === "choose" || beat === "qr" ? (
        <div className="wns-fade absolute inset-0 flex items-center justify-center bg-scrim p-lg backdrop-blur-(--blur-scrim)" data-scene-window={beat}>
          <div className="flex w-(--size-dialog-wide) max-w-full flex-col gap-md rounded-dialog border border-dialog-border bg-dialog p-lg shadow-modal">
            <span className="text-title font-semibold">{beat === "choose" ? t("devices.addTitle") : t("mobileSetup.pair")}</span>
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
              <div className="wns-fade flex flex-wrap items-center gap-xl" data-mobile-pairing="ready">
                <QrCode text={EXAMPLE_CODE} />
                <div className="flex min-w-0 flex-1 flex-col gap-sm">
                  <span className="text-title font-semibold text-foreground">{t("mobileSetup.scan")}</span>
                  <span className="break-keep text-subhead text-subtle-foreground">{t("mobileSetup.scanApp")}</span>
                </div>
              </div>
            )}
          </div>
        </div>
      ) : null}
      <ScenePointer {...point} shown={at >= POINTER_IN && at < POINTER_OUT} pressed={pressedAt(at)} />
    </div>
  );
}

const noop = () => undefined;
