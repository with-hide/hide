// What's new scene for voice (docs/ui-behavior/voice-input.md, Listening and Ending): the operator gives Hide an order by
// voice. Hide's room holds an earlier question; the pointer presses 🎤 after 📎, and the message box itself listens: the
// words heard come in the box as they are spoken, each phrase in normal text once the engine confirms it and the words
// being spoken in grey before, over the listening bar (its dot, waveform, time, `취소 esc` and `다 말했어요 ↵`). The
// pointer presses `다 말했어요`, the last words turn into text (`마지막 말 글자로 바꾸는 중`), and they stand in the box,
// lit once, for the operator to send; the pointer presses send, the message goes into the conversation, the box shows ■
// while Hide answers, and the answer lands. Nothing stands in the conversation before it is sent. It is drawn from the
// room's own parts and words (`DeskChatHead`, `DeskChat` through `SceneTalk`, `VoiceWords`, `VoiceBar`, `Waveform`,
// `VoiceButton`), from plain values: it touches no dictation of the window's own. The words are examples, never the
// operator's.

import { ArrowUpIcon, PaperclipIcon, SquareIcon } from "lucide-react";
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
export const VOICE_LOOP_MS = 10_000;
/** The pointer presses 🎤: the box listens. */
const PRESSED = 800;
/** The first phrase's words come in the box as they are spoken, grey, and the engine confirms them. */
const FIRST_SPOKEN = 1_100;
const FIRST_CONFIRMED = 2_300;
/** The second phrase's words come as they are spoken. */
const SECOND_SPOKEN = 2_500;
const SECOND_HEARD = 3_700;
/** The pointer presses `다 말했어요`: the last words turn into text. */
const STOPPED = 4_300;
/** The words stand in the box, lit once, for the operator to send. */
const FILLED = 4_900;
/** The pointer presses send: the message goes into the conversation and Hide answers. */
const SENT = 6_100;
/** Hide's answer lands. */
const ANSWERED = 7_500;
/** The moment a still picture shows: the box listening, its first phrase confirmed and the second being spoken in grey. */
export const VOICE_STILL_MS = 3_300;

const MINUTE = 60_000;
/** How long the pointer's press rings before it moves on. */
const RING = 400;
const SAID = 3;
const ANSWER = 4;

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];

/** Hide's own room and the scene's words in the reader's language: examples, never the operator's. */
function story(t: Translate) {
  const now = Date.now();
  const bot: DeskBot = {
    id: "hide", name: "Hide", default: true, look: null, look_picked: false, photo: null, agent: "claude", model: "opus", effort: "high",
    selection: { agent: "claude", model: "opus", effort: "high" }, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0, profile: null, role: null, answer_style: "", talk_limit: 6,
  };
  const first = t("whatsNewScene.voice.first");
  const second = t("whatsNewScene.voice.second");
  return {
    bot, first, second, words: `${first} ${second}`,
    earlier: [sceneSaid(1, t("whatsNewScene.voice.earlier"), now - 40 * MINUTE), sceneAnswer(2, "claude", t("whatsNewScene.voice.earlierReply"), now - 39 * MINUTE)],
    said: sceneSaid(SAID, `${first} ${second}`, now),
    answer: sceneAnswer(ANSWER, "claude", t("whatsNewScene.voice.reply"), now + MINUTE / 6),
  };
}
type Story = ReturnType<typeof story>;

type Beat = "idle" | "listening" | "finishing" | "filled" | "answering" | "answered";

function beatAt(at: number): Beat {
  if (at < PRESSED) return "idle";
  if (at < STOPPED) return "listening";
  if (at < FILLED) return "finishing";
  if (at < SENT) return "filled";
  if (at < ANSWERED) return "answering";
  return "answered";
}

/** The beginning of `words` spoken by `share` of its length, cut after a whole word where the language spaces them. */
function spokenPart(words: string, share: number): string {
  const end = Math.ceil(words.length * Math.min(1, Math.max(0, share)));
  if (end >= words.length) return words;
  const space = words.lastIndexOf(" ", end);
  return words.includes(" ") ? words.slice(0, Math.max(0, space)) : words.slice(0, end);
}

/** The dictation in the box at `at`: the phrases the engine confirmed and the words heard before it does. */
function sessionAt(at: number, told: Story): VoiceSession {
  const session = { id: "scene", box: "scene", mode: "dictate" as const, phase: at < STOPPED ? "listening" as const : "finishing" as const, startedAt: Date.now() - (at - PRESSED) };
  if (at < FIRST_SPOKEN) return { ...session, phrases: [] };
  if (at < FIRST_CONFIRMED) return { ...session, phrases: [], live: spokenPart(told.first, (at - FIRST_SPOKEN) / (FIRST_CONFIRMED - FIRST_SPOKEN - 200)) };
  if (at < SECOND_SPOKEN) return { ...session, phrases: [told.first] };
  return { ...session, phrases: [told.first], live: spokenPart(told.second, (at - SECOND_SPOKEN) / (SECOND_HEARD - SECOND_SPOKEN)) };
}

/** The microphone's loudness while the operator speaks, moving with `at`; flat between phrases and after them. */
function levelsAt(at: number): number[] {
  const step = Math.floor(at / 100);
  const speaking = (at >= FIRST_SPOKEN && at < FIRST_CONFIRMED - 200) || (at >= SECOND_SPOKEN && at < SECOND_HEARD);
  return Array.from({ length: LEVELS }, (_, index) => (speaking ? [0.02, 0.06, 0.12, 0.04, 0.09, 0.15, 0.03, 0.08][(index + step) % 8]! : 0));
}

/** What the pointer goes to at `at` and whether it presses it: 🎤, `다 말했어요`, then send; it goes once send is pressed. */
function pointerAt(at: number): { target: string | null; pressed: boolean; shown: boolean } {
  if (at < PRESSED + RING) return { target: "[data-voice-button]", pressed: at >= PRESSED, shown: true };
  // Away while the words come, so the still shows them whole; back to `다 말했어요` as the last words are said.
  if (at < SECOND_HEARD - 300) return { target: null, pressed: false, shown: false };
  if (at < STOPPED + RING) return { target: "[data-voice-stop]", pressed: at >= STOPPED, shown: true };
  if (at < FILLED) return { target: null, pressed: false, shown: false };
  if (at < SENT + RING) return { target: "[data-desk-composer-send]", pressed: at >= SENT, shown: true };
  return { target: null, pressed: false, shown: false };
}

const noop = () => undefined;

export function VoiceScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const scene = useRef<HTMLDivElement>(null);
  const beat = beatAt(at);
  const sent = at >= SENT;
  const answered = at >= ANSWERED;
  const items = useMemo(() => [...told.earlier, ...(sent ? [told.said] : []), ...(answered ? [told.answer] : [])], [told, sent, answered]);
  const press = pointerAt(at);
  const pointer = usePointerAt(scene, press.target, { left: 20, top: 90 }, at);
  const dictating = beat === "listening" || beat === "finishing" ? sessionAt(at, told) : null;
  const resting = beat === "idle" || beat === "answered";
  return (
    <div ref={scene} className={cn("relative flex flex-col overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="voice" data-scene-beat={beat} aria-hidden inert>
      <style>{SCENE_CSS}{ROOM_CSS}</style>
      <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md">
        <DeskChatHead bot={told.bot} />
      </div>
      <div className="flex min-h-0 flex-1 flex-col justify-end overflow-hidden" data-scene-said={sent ? "true" : "false"}>
        <SceneTalk bot={told.bot} items={items} threads={[]} working={beat === "answering" ? { phase: "thinking", since: null } : null} />
      </div>
      <div className="mx-auto w-full max-w-(--size-editor-measure) shrink-0 px-lg pb-md pt-xs">
        <div className={cn("relative flex min-w-0 flex-col bg-background", BOX_FRAME, resting ? "border-input" : "border-input-focus")} data-scene-box={dictating ? "dictating" : beat === "filled" ? "filled" : "rest"}>
          {dictating ? (
            <>
              <VoiceWords session={dictating} className={cn(TEXT_HEIGHT, "py-xxs text-body")} />
              <div className="flex min-h-(--size-control-sm) min-w-0 items-center gap-xs">
                <VoiceBar session={dictating} wave={<Waveform levels={levelsAt(at)} />} onStop={noop} />
              </div>
            </>
          ) : (
            <>
              {beat === "filled" ? (
                <p className={cn(TEXT_HEIGHT, "break-keep py-xxs text-body text-foreground")} data-scene-filled="true">
                  <span className="animate-dictated rounded-xs box-decoration-clone">{told.words}</span>
                </p>
              ) : (
                <p className={cn(TEXT_HEIGHT, "py-xxs text-body text-muted-foreground")}>{t("desk.talk.easy")}</p>
              )}
              <div className="flex min-w-0 items-center gap-xs">
                <Button variant="ghost" size="icon-sm" className="-ml-xs text-muted-foreground" aria-label={t("desk.composer.attach")}><PaperclipIcon /></Button>
                <VoiceButton chord={null} on={false} downloading={null} onPress={noop} />
                <span className="flex-auto" />
                {beat === "answering" ? (
                  <Button variant="secondary" size="icon-sm" className="rounded-full" aria-label={t("desk.composer.stop")} data-desk-composer-stop="true"><SquareIcon className="fill-current" /></Button>
                ) : (
                  <Button variant="secondary" size="icon-sm" className="rounded-full" aria-label={t("desk.composer.send")} disabled={beat !== "filled"} data-desk-composer-send="true"><ArrowUpIcon /></Button>
                )}
              </div>
            </>
          )}
        </div>
      </div>
      <ScenePointer left={pointer.left} top={pointer.top} shown={press.shown} pressed={press.pressed} />
    </div>
  );
}

/** The sent message rises into the conversation, and the answer after it. */
const ROOM_CSS = `[data-whats-new-scene="voice"] :is([data-scroll-anchor="${SAID}"], [data-scroll-anchor="${ANSWER}"]) { animation: wns-rise 0.4s cubic-bezier(0.2, 1, 0.3, 1) both; }`;
