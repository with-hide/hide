// What a device reached over SSH or WSL alone cannot offer, in the words its
// rows and tabs give for being off. Such a device runs no Hide of its own:
// Hide Bot, automations, the mission screen and account usage are the core's
// machine's, while its panes, projects, tasks and pull requests are its own.

import type { TFunction } from "i18next";
import { directDevice, directWay } from "./devices";
import { coreMachineName, machineName } from "./screenMachine";
import { machineSystem } from "./settings/agentRows";
import type { Device } from "./snapshot";

/** Each part's reason, one line per sentence, and what the settings button names while the device is in front. */
export type DirectWords = { desk: string[]; missions: string[]; automations: string[]; usage: string[]; settings: string };

/** The words for `deviceId`, or null for a device that runs its own Hide and for this core's own machine. */
export function directWords(devices: readonly Device[] | undefined, deviceId: string, t: TFunction<"translation">): DirectWords | null {
  const direct = directDevice(devices, deviceId);
  const reached = directWay(direct);
  if (!direct || !reached) return null;
  const way = t(`devices.badge.${reached}`);
  const device = machineName(devices, deviceId, t);
  const core = coreMachineName(devices, t);
  // Windows is not switched to a server by the button, so its reason names no way there (UI_BEHAVIOR, Settings › Devices).
  const server = machineSystem(direct) === "Windows" ? [] : [t("devices.direct.server", { device })];
  return {
    desk: [t("devices.direct.desk", { way }), ...server],
    automations: [t("devices.direct.automations", { way }), ...server],
    missions: [t("devices.direct.missions", { way }), t("devices.direct.missionsHome", { device, core })],
    usage: [t("devices.direct.usage", { core }), t("devices.direct.usageHome", { core })],
    settings: t("devices.direct.settings", { core }),
  };
}
