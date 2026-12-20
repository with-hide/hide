// What's new scene for voice (docs/ui-behavior/voice-input.md, Dictation): the operator speaks into a bot's box instead of
// typing. The room of 아침 정리 holds an earlier question; the pointer presses 🎤, the box listens (its dot, waveform and
// time), the words come in the box as they are spoken, grey first and in normal text once the engine confirms each
// phrase; the pointer presses the stop, the words stay in the box as text to read over, and the pointer presses send:
// the message goes and the bot answers. Talk mode is not shown while it is hidden (`TALK_OFFERED`, operator
// 2026-12-20). It is drawn from the room's own parts and words (`DeskChatHead`, `DeskChat` through `SceneTalk`,
// `VoiceWords`, `VoiceBar`, `Waveform`, `VoiceButton`), from plain values: it touches no dictation of the window's own.
// The bot and the words are examples, never the operator's.

import { ArrowUpIcon, PaperclipIcon } from "lucide-react";
import { useMemo, useRef } from "react";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import type { DeskBot } from "../../snapshot";
import { LEVELS, type VoiceSession } from "../../voice/dictation";
import { BOX_FRAME, TEXT_HEIGHT } from "../desk/desk-composer";
import { DeskChatHead } from "../desk/desk-room";
import { VoiceBar, VoiceButton, VoiceWords, Waveform } from "../desk/voice-parts";
import { Button } from "../ui/button";
import { sceneAnswer, sceneSaid, SceneTalk } from "./bot-talk";
import { ScenePointer, usePointerAt } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const VOICE_LOOP_MS = 9_000;
/** The pointer presses 🎤: the box listens. */
const PRESSED = 800;
/** The first phrase's words come as they are spoken, grey, and the engine confirms them. */
const FIRST_SPOKEN = 1_100;
const FIRST_CONFIRMED = 1_800;
/** The second phrase's words come as they are spoken. */
const SECOND_SPOKEN = 2_000;
/** The pointer presses the stop: the last words turn into text. */
const STOPPED = 3_100;
/** The words stand in the box as text, to read over before sending. */
const FILLED = 3_500;
/** The pointer presses send: the message goes, and the bot answers. */
const SENT = 4_500;
const ANSWERED = 5_600;
/** The moment a still picture shows: the message spoken into the box and sent, and the bot's answer under it. */
export const VOICE_STILL_MS = 7_200;

const MINUTE = 60_000;
const SAID = 3;
const ANSWER = 4;

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];

/** The scene's bot and words in the reader's language. */
function story(t: Translate) {
  const now = Date.now();
  const bot: DeskBot = {
    id: "morning", name: t("whatsNewScene.voice.bot"), default: false, look: { animal: "fox", color: "mustard" }, look_picked: true, photo: null, agent: "claude", model: "opus", effort: "high",
    selection: { agent: "claude", model: "opus", effort: "high" }, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0,
  };
  const first = t("whatsNewScene.voice.first");
  const second = t("whatsNewScene.voice.second");
  return {
    bot, now, first, second,
    earlier: [sceneSaid(1, t("whatsNewScene.voice.earlier"), now - 40 * MINUTE), sceneAnswer(2, "claude", t("whatsNewScene.voice.earlierReply"), now - 39 * MINUTE)],
    said: sceneSaid(SAID, `${first} ${second}`, now),
    answer: sceneAnswer(ANSWER, "claude", t("whatsNewScene.voice.reply"), now + MINUTE / 6),
  };
}
type Story = ReturnType<typeof story>;

/** What the box shows at `at`: at rest, listening, finishing the last words, or holding them as text. */
type BoxState = "rest" | "listening" | "finishing" | "filled";
function boxAt(at: number): BoxState {
  if (at < PRESSED || at >= SENT) return "rest";
  if (at < STOPPED) return "listening";
  if (at < FILLED) return "finishing";
  return "filled";
}

/** The beginning of `words` spoken by `share` of its length, cut after a whole word where the language spaces them. */
function spokenPart(words: string, share: number): string {
  const end = Math.ceil(words.length * Math.min(1, Math.max(0, share)));
  if (end >= words.length) return words;
  const space = words.lastIndexOf(" ", end);
  return words.includes(" ") ? words.slice(0, Math.max(0, space)) : words.slice(0, end);
}

/** The dictation at `at` while the box listens or finishes: the phrases the engine confirmed and the words heard before it does. */
function sessionAt(at: number, told: Story): VoiceSession | null {
  const box = boxAt(at);
  if (box !== "listening" && box !== "finishing") return null;
  const session = { id: "scene", box: "scene", mode: "dictate" as const, phase: box === "listening" ? "listening" as const : "finishing" as const, startedAt: told.now - (at - PRESSED) };
  if (at < FIRST_SPOKEN) return { ...session, phrases: [] };
  if (at < FIRST_CONFIRMED) return { ...session, phrases: [], live: spokenPart(told.first, (at - FIRST_SPOKEN) / (FIRST_CONFIRMED - FIRST_SPOKEN - 200)) };
  if (at < SECOND_SPOKEN) return { ...session, phrases: [told.first] };
  if (at < STOPPED) return { ...session, phrases: [told.first], live: spokenPart(told.second, (at - SECOND_SPOKEN) / (STOPPED - SECOND_SPOKEN - 200)) };
  return { ...session, phrases: [told.first, told.second] };
}

/** The microphone's loudness while someone speaks, moving with `at`; flat while it waits. */
function levelsAt(at: number): number[] {
  const step = Math.floor(at / 100);
  const speaking = at >= FIRST_SPOKEN && at < STOPPED;
  return Array.from({ length: LEVELS }, (_, index) => (speaking ? [0.02, 0.06, 0.12, 0.04, 0.09, 0.15, 0.03, 0.08][(index + step) % 8]! : 0));
}

/** Where the pointer goes at `at` and whether it presses: 🎤, then the stop, then send. */
function pointerAt(at: number): { target: string | null; shown: boolean; pressed: boolean } {
  if (at < 200) return { target: "[data-scene-said]", shown: true, pressed: false };
  if (at < PRESSED + 400) return { target: "[data-voice-button]", shown: true, pressed: at >= PRESSED };
  if (at >= STOPPED - 700 && at < STOPPED + 300) return { target: "[data-voice-stop]", shown: true, pressed: at >= STOPPED };
  if (at >= SENT - 800 && at < SENT + 300) return { target: "[data-scene-send]", shown: true, pressed: at >= SENT };
  return { target: null, shown: false, pressed: false };
}

const noop = () => undefined;

export function VoiceScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const scene = useRef<HTMLDivElement>(null);
  const box = boxAt(at);
  const session = sessionAt(at, told);
  const sent = at >= SENT;
  const answered = at >= ANSWERED;
  const items = useMemo(() => [...told.earlier, ...(sent ? [told.said] : []), ...(answered ? [told.answer] : [])], [told, sent, answered]);
  const press = pointerAt(at);
  const pointer = usePointerAt(scene, press.target, { left: 60, top: 50 }, at);
  const beat = answered ? "answered" : sent ? "sent" : box === "listening" && at < FIRST_SPOKEN ? "pressed" : box === "rest" ? "idle" : box;
  return (
    <div ref={scene} className={cn("relative flex flex-col overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="voice" data-scene-beat={beat} aria-hidden inert>
      <style>{SCENE_CSS}{ROOM_CSS}</style>
      <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md">
        <DeskChatHead bot={told.bot} talking={false} />
      </div>
      <div className="flex min-h-0 flex-1 flex-col justify-end overflow-hidden" data-scene-said={sent ? "true" : "false"}>
        <SceneTalk bot={told.bot} items={items} threads={[]} />
      </div>
      <div className="mx-auto w-full max-w-(--size-editor-measure) shrink-0 px-lg pb-md pt-xs">
        <div className={cn("relative flex min-w-0 flex-col bg-background", BOX_FRAME, box === "rest" ? "border-input" : "border-input-focus")} data-scene-box={box}>
          {session ? (
            <>
              <VoiceWords session={session} className={cn(TEXT_HEIGHT, "py-xxs text-body")} />
              <div className="flex min-h-(--size-control-sm) min-w-0 items-center gap-xs">
                <VoiceBar session={session} wave={<Waveform levels={levelsAt(at)} />} onStop={noop} />
              </div>
            </>
          ) : (
            <>
              <p className={cn(TEXT_HEIGHT, "py-xxs text-body", box === "filled" ? "text-foreground" : "text-muted-foreground")} data-scene-words={box === "filled" ? "filled" : "rest"}>
                {box === "filled" ? `${told.first} ${told.second}` : t("desk.talk.easy")}
              </p>
              <div className="flex min-w-0 items-center gap-xs">
                <Button variant="ghost" size="icon-sm" className="-ml-xs text-muted-foreground" aria-label={t("desk.composer.attach")}><PaperclipIcon /></Button>
                <VoiceButton chord={null} on={false} downloading={null} onPress={noop} />
                <span className="flex-auto" />
                <Button variant={box === "filled" ? "default" : "secondary"} size="icon-sm" className="rounded-full" aria-label={t("desk.composer.send")} disabled={box !== "filled"} data-scene-send="true"><ArrowUpIcon /></Button>
              </div>
            </>
          )}
        </div>
      </div>
      <ScenePointer left={pointer.left} top={pointer.top} shown={press.shown} pressed={press.pressed} />
    </div>
  );
}

/** The message rises in once it is sent, and the answer after it. */
const ROOM_CSS = `[data-whats-new-scene="voice"] :is([data-scroll-anchor="${SAID}"], [data-scroll-anchor="${ANSWER}"]) { animation: wns-rise 0.4s cubic-bezier(0.2, 1, 0.3, 1) both; }`;
