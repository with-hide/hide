// What's new scene for connecting devices (1.4.0), drawn as Settings › Devices
// draws them: every device one row, its tile, its name with the word for how
// it is reached, one line and its state. The pointer presses 기기 추가, which
// asks what to connect with three choices (폰, SSH 서버, Hide가 있는 컴퓨터);
// it presses 폰, and the one QR a phone scans stands in the window; the window
// closes and the phone joins the list, connected. The page's own parts and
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
export const DEVICES_LOOP_MS = 11_000;
/** The pointer goes to 기기 추가 and presses it; the window asks what to connect. */
const ADD_POINT = 1_600;
const ADD = 2_300;
/** It goes to 폰 and presses it; the one QR stands in the window. */
const PHONE_POINT = 4_000;
const PHONE = 4_700;
/** The phone scanned: the window closes and the phone joins the list. */
const PAIRED = 7_400;
/** The moment a still picture shows: the three choices. */
export const DEVICES_STILL_MS = 3_200;

/** An example pairing address for the QR, never a real code. */
const EXAMPLE_CODE = "https://app.withhide.dev/p#example";
const NOW = Date.UTC(2026, 11, 6, 6, 10);

function beatOf(at: number): "list" | "choose" | "qr" | "paired" {
  if (at >= PAIRED) return "paired";
  if (at >= PHONE) return "qr";
  if (at >= ADD) return "choose";
  return "list";
}

/** Where the pointer goes before each press, by the part's mark; none once the window has closed. */
function pointerTarget(at: number): string | null {
  if (at < ADD_POINT + 900) return "[data-scene-add]";
  if (at < PHONE + 300) return '[data-add-choice="phone"]';
  return null;
}

export function DevicesScene({ at }: SceneProps) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const scene = useRef<HTMLDivElement>(null);
  const beat = beatOf(at);
  const point = usePointerAt(scene, pointerTarget(at), { left: 88, top: 8 }, at);
  const live = (line: string | null): RowLine => ({ line, warn: false, dimmed: false, status: { tone: "live", text: t("devices.line.ready") } });
  const phone = phoneRowLine({ id: "iphone", name: "iPhone", last_seen_ms: NOW, connected: true, road: "direct", notifications: "on", revoke_at_ms: NOW + 7 * 86_400_000 }, NOW, t, language);
  return (
    <div ref={scene} className={cn("relative overflow-hidden bg-popover p-lg text-foreground", STAGE_SHAPE)} data-whats-new-scene="devices" data-scene-beat={beat} aria-hidden inert>
      <style>{SCENE_CSS}</style>
      <div className="mb-lg flex items-start justify-between gap-md">
        <p className="min-w-0 break-keep text-body text-muted-foreground">{t("devices.intro")}</p>
        <Button variant="secondary" className="shrink-0" data-scene-add="">
          <PlusIcon aria-hidden="true" />
          {t("devices.addTitle")}
        </Button>
      </div>
      <Group title={t("devices.section.computers")} data-device-section="computers">
        <DeviceListRow icon={LaptopIcon} name="MacBook Pro" say={{ line: `macOS · ${t("devices.line.thisComputer")}`, warn: false, dimmed: false, status: null }} />
        <DeviceListRow icon={ServerIcon} name="Mac mini" badge={<WayBadge way="server" deviceId="mini" />} say={live("macOS")} />
        <DeviceListRow icon={MonitorIcon} name="Windows PC" badge={<WayBadge way="ssh" deviceId="pc" />} say={live("Windows")} />
      </Group>
      {beat === "paired" ? (
        <div className="wns-rise" data-scene-phone-row="">
          <Group title={t("mobileSetup.group")} data-device-section="phones">
            <DeviceListRow icon={SmartphoneIcon} name="iPhone" say={phone} />
          </Group>
        </div>
      ) : null}
      {beat === "choose" || beat === "qr" ? (
        <div className="absolute inset-0 flex items-center justify-center bg-scrim p-lg" data-scene-window={beat}>
          <div className="wns-fade flex w-full flex-col gap-md rounded-dialog border border-dialog-border bg-dialog p-lg shadow-modal">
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
      <ScenePointer {...point} shown={(at >= ADD_POINT && at < ADD + 400) || (at >= PHONE_POINT && at < PHONE + 400)} pressed={(at >= ADD && at < PHONE_POINT) || at >= PHONE} />
    </div>
  );
}

const noop = () => undefined;
