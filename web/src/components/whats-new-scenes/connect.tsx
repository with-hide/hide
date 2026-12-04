// What's new scene for the two ways to connect another computer (1.3.0),
// drawn as Settings › Devices draws a device reached over SSH: its row opened
// on the two ways side by side, each with its picture of where Hide runs
// while this computer is awake and then asleep, and its rows of what keeps
// going (agents in the device's terminals go on either way; missions and
// automations stop over SSH and keep running on a server's own Hide). The
// whole row stands in the picture: the pointer presses 서버로 연결 at the
// server card's foot, the switch's steps run to their end, and the row says
// it is connected as a server. It is the page's own parts and words (`Row`, `WayBadge`,
// `DeviceWays`, `devices.*`); the device is an example, never the operator's.
// The connection moves or splits none of this computer's work, and the scene
// says nothing of the kind.

import { useRef } from "react";
import type { Actions } from "../../actions";
import { useInterfaceTranslation } from "../../i18n/translator";
import { DeviceWays, WayBadge, type WaysState } from "../../settings/DeviceWays";
import { SWITCH_STEPS } from "../../settings/switchWays";
import type { DeviceSwitchStep } from "../../snapshot";
import { Row, Status } from "../settings-rows";
import { ScenePointer, usePointerAt } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";
import { cn } from "../../lib/utils";

/** One loop, in ms: the beats below fall inside it. */
export const CONNECT_LOOP_MS = 12_500;
/** The picture's own beat (`deviceWays.css`, 8 s) runs a little faster than the scene, awake first, and holds on asleep. */
const PICTURE_RATE = 1.2;
const ASLEEP_AT = 6_400;
/** This computer falls asleep in the picture. */
const ASLEEP = 3_600;
/** The pointer comes to 서버로 연결 and presses it. */
const POINT = 5_200;
const PRESS = 5_900;
/** Each step of the switch starts this long after the one before. */
const STEP_MS = 700;
const DONE = PRESS + STEP_MS * SWITCH_STEPS.length;
/** The moment a still picture shows: this computer asleep, the two ways' rows side by side and the button under them. */
export const CONNECT_STILL_MS = 5_000;

/** Where the scene stands at `at`: the switch's step, and whether it ended. */
function connectBeat(at: number): { step: DeviceSwitchStep | null; done: boolean; beat: "awake" | "asleep" | "press" | "switching" | "server" } {
  const done = at >= DONE;
  const step = at >= PRESS && !done ? SWITCH_STEPS[Math.min(SWITCH_STEPS.length - 1, Math.floor((at - PRESS) / STEP_MS))]! : null;
  const beat = done ? "server" : step ? "switching" : at >= POINT ? "press" : at >= ASLEEP ? "asleep" : "awake";
  return { step, done, beat };
}

/** The picture's moment, in its own 8 s beat: awake first, then asleep, held there. */
function pictureAt(at: number): number {
  return Math.min(at * PICTURE_RATE, ASLEEP_AT);
}

// The page's picture keeps its own beat (`deviceWays.css`); here it is held
// to the scene's moment instead, so every frame the gallery draws is the one
// the window plays. Reduced motion draws no animation, the asleep frame.
const SCRUB_CSS = `.wns-ways .dw-ways * { animation-play-state: paused !important; animation-delay: var(--wns-picture-at) !important; }`;

/** Nothing on the page is pressed for real; the condition's command line, the one part that would act, is never drawn here. */
const NO_ACTIONS = {} as Actions;
/** The device's system, as the row names it: a product's name, in no language. */
const SYSTEM = "macOS";
const noop = () => undefined;
/** The pointer's place before the button was measured: where it stands in a Korean window. */
const POINTER_FALLBACK = { left: 42, top: 89 };

export function ConnectScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const { step, done, beat } = connectBeat(at);
  const scene = useRef<HTMLDivElement>(null);
  // Where 서버로 연결 stands: its words, and so its place, follow the language and the width.
  const button = usePointerAt(scene, at < PRESS ? "[data-device-switch]" : null, POINTER_FALLBACK, at);
  const name = t("whatsNewScene.connect.mini");
  const state: WaysState = {
    deviceId: "scene-mini",
    name,
    way: done ? "server" : "ssh",
    direct: "ssh",
    windows: false,
    connected: true,
    look: { state: "read", condition: { kind: "auto_login_on" }, user: null },
    step,
    pressed: at >= PRESS && !done,
    onRead: noop,
    onSwitch: noop,
  };
  return (
    <div ref={scene} className={cn("wns-ways relative overflow-hidden bg-popover text-foreground", STAGE_SHAPE)} style={{ "--wns-picture-at": `-${Math.round(pictureAt(at))}ms` } as React.CSSProperties} data-whats-new-scene="connect" data-scene-beat={beat} aria-hidden inert>
      <style>{SCENE_CSS}{SCRUB_CSS}</style>
      <div data-scene-page>
        <Row
          data-scene-device-row
          fold={{ open: true, onToggle: noop, label: name, body: <DeviceWays state={state} actions={NO_ACTIONS} /> }}
          label={
            <span className="flex min-w-0 flex-col">
              <span className="flex min-w-0 flex-wrap items-center gap-x-xs">
                <span className="break-words font-semibold">{name}</span>
                <WayBadge way={state.way} deviceId={state.deviceId} />
              </span>
              <span className="text-caption text-muted-foreground">{SYSTEM}</span>
            </span>
          }
        >
          <Status tone="live">{t("devices.line.ready")}</Status>
        </Row>
      </div>
      <ScenePointer left={button.left} top={button.top} shown={at >= POINT && at < PRESS + 300} pressed={at >= PRESS} />
    </div>
  );
}
