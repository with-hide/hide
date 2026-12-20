// What's new scene for voice (docs/ui-behavior/voice-input.md, Talk mode): the operator talks to a bot instead of typing.
// The room of 아침 정리 holds an earlier question; the pointer presses talk mode's waveform before send, the box turns
// into the talk bar (`듣는 중`) and the head says `· 대화 중`. The words heard come at the conversation's foot as the
// operator's dimmed bubble, each phrase in normal text once the engine confirms it and the words being spoken in grey
// before; at the pause it turns them into text (`글자로 바꾸는 중`), the message goes by itself with its `🎤 말로`, the bot
// answers (`답하는 중`), and its answer is read aloud with `🔊 읽는 중` under it. It is drawn from the room's own parts and
// words (`DeskChatHead`, `DeskChat` through `SceneTalk`, `SpeakingBubble`, `TalkBar`, `Waveform`, `VoiceButton`,
// `TalkButton`), from plain values: it touches no dictation or talk of the window's own. The bot and the words are
// examples, never the operator's.

import { ArrowUpIcon, PaperclipIcon } from "lucide-react";
import { useMemo, useRef } from "react";
import type { DeskItem } from "../../desk";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import type { DeskBot } from "../../snapshot";
import { LEVELS, type VoiceSession } from "../../voice/dictation";
import type { TalkPhase } from "../../voice/talk";
import { SpeakingBubble } from "../desk/desk-chat";
import { BOX_FRAME, TEXT_HEIGHT } from "../desk/desk-composer";
import { DeskChatHead } from "../desk/desk-room";
import { TalkBar, TalkButton, VoiceButton, Waveform } from "../desk/voice-parts";
import { Button } from "../ui/button";
import { sceneAnswer, sceneSaid, SceneTalk } from "./bot-talk";
import { ScenePointer, usePointerAt } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const VOICE_LOOP_MS = 9_000;
/** The pointer presses talk mode's waveform: the box listens. */
const PRESSED = 800;
/** The first phrase's words come as they are spoken, grey, and the engine confirms them. */
const FIRST_SPOKEN = 1_100;
const FIRST_CONFIRMED = 1_800;
/** The second phrase's words come as they are spoken; then the operator pauses. */
const SECOND_SPOKEN = 2_000;
const PAUSED = 3_100;
/** The pause ended the turn: its last words turn into text. */
const SECOND_CONFIRMED = 3_500;
/** The turn goes by itself as a spoken message, and the bot answers. */
const SENT = 3_900;
/** The answer lands and is read aloud. */
const READ = 5_400;
/** The moment a still picture shows: the spoken message, the answer read aloud under it, the talk bar reading. */
export const VOICE_STILL_MS = 7_200;

const MINUTE = 60_000;
const SAID = 3;
const ANSWER = 4;

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];

/** The scene's bot and words in the reader's language. */
function story(t: Translate) {
  const now = Date.now();
  const bot: DeskBot = {
    id: "morning", name: t("whatsNewScene.botAutomation.bot"), default: false, look: { animal: "fox", color: "mustard" }, look_picked: true, photo: null, agent: "claude", model: "opus", effort: "high",
    selection: { agent: "claude", model: "opus", effort: "high" }, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0,
  };
  const first = t("whatsNewScene.voice.first");
  const second = t("whatsNewScene.voice.second");
  return {
    bot, now, first, second,
    earlier: [sceneSaid(1, t("whatsNewScene.voice.earlier"), now - 40 * MINUTE), sceneAnswer(2, "claude", t("whatsNewScene.voice.earlierReply"), now - 39 * MINUTE)],
    said: { ...sceneSaid(SAID, `${first} ${second}`, now), spoken: true } as DeskItem,
    answer: sceneAnswer(ANSWER, "claude", t("whatsNewScene.voice.reply"), now + MINUTE / 6),
  };
}
type Story = ReturnType<typeof story>;

/** Talk mode's state at `at`, null before the press. */
function phaseAt(at: number): TalkPhase | null {
  if (at < PRESSED) return null;
  if (at < PAUSED) return "listening";
  if (at < SENT) return "converting";
  if (at < READ) return "answering";
  return "reading";
}

/** The beginning of `words` spoken by `share` of its length, cut after a whole word where the language spaces them. */
function spokenPart(words: string, share: number): string {
  const end = Math.ceil(words.length * Math.min(1, Math.max(0, share)));
  if (end >= words.length) return words;
  const space = words.lastIndexOf(" ", end);
  return words.includes(" ") ? words.slice(0, Math.max(0, space)) : words.slice(0, end);
}

/** The turn being spoken at `at`: the phrases the engine confirmed and the words heard before it does; null when none are heard. */
function turnAt(at: number, told: Story): VoiceSession | null {
  if (at < FIRST_SPOKEN || at >= SENT) return null;
  const session = { id: "scene", box: "scene", mode: "talk" as const, phase: at < PAUSED ? "listening" as const : "finishing" as const, startedAt: told.now - (at - PRESSED) };
  if (at < FIRST_CONFIRMED) return { ...session, phrases: [], live: spokenPart(told.first, (at - FIRST_SPOKEN) / (FIRST_CONFIRMED - FIRST_SPOKEN - 200)) };
  if (at < SECOND_SPOKEN) return { ...session, phrases: [told.first] };
  if (at < SECOND_CONFIRMED) return { ...session, phrases: [told.first], live: spokenPart(told.second, (at - SECOND_SPOKEN) / (PAUSED - SECOND_SPOKEN - 200)) };
  return { ...session, phrases: [told.first, told.second] };
}

/** The microphone's loudness while someone speaks or the answer is read, moving with `at`; flat while it waits. */
function levelsAt(at: number, phase: TalkPhase | null): number[] {
  const step = Math.floor(at / 100);
  const speaking = phase === "reading" || (phase === "listening" && at >= FIRST_SPOKEN);
  return Array.from({ length: LEVELS }, (_, index) => (speaking ? [0.02, 0.06, 0.12, 0.04, 0.09, 0.15, 0.03, 0.08][(index + step) % 8]! : 0));
}

const noop = () => undefined;

export function VoiceScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t), [t]);
  const scene = useRef<HTMLDivElement>(null);
  const phase = phaseAt(at);
  const turn = turnAt(at, told);
  const sent = at >= SENT;
  const read = at >= READ;
  const items = useMemo(() => [...told.earlier, ...(sent ? [told.said] : []), ...(read ? [told.answer] : [])], [told, sent, read]);
  // The pointer comes from the conversation down to talk mode's waveform, and goes once it pressed it.
  const pointer = usePointerAt(scene, at < 200 ? "[data-scene-said]" : at < PRESSED + 400 ? "[data-talk-button]" : null, { left: 60, top: 50 }, at);
  const beat = phase === null ? "idle" : phase === "listening" && turn === null ? "pressed" : phase;
  return (
    <div ref={scene} className={cn("relative flex flex-col overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="voice" data-scene-beat={beat} aria-hidden inert>
      <style>{SCENE_CSS}{ROOM_CSS}</style>
      <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md">
        <DeskChatHead bot={told.bot} talking={phase !== null} />
      </div>
      <div className="flex min-h-0 flex-1 flex-col justify-end overflow-hidden" data-scene-said={sent ? "true" : "false"}>
        <SceneTalk bot={told.bot} items={items} threads={[]} reading={phase === "reading" ? ANSWER : null} />
        {turn ? <SpeakingBubble session={turn} /> : null}
      </div>
      <div className="mx-auto w-full max-w-(--size-editor-measure) shrink-0 px-lg pb-md pt-xs">
        <div className={cn("relative flex min-w-0 flex-col bg-background", BOX_FRAME, phase ? "border-input-focus" : "border-input")} data-scene-box={phase ?? "rest"}>
          {phase ? (
            <div className="flex min-h-(--size-control-sm) min-w-0 items-center">
              <TalkBar phase={phase} wave={<Waveform levels={levelsAt(at, phase)} tall />} onEnd={noop} />
            </div>
          ) : (
            <>
              <p className={cn(TEXT_HEIGHT, "py-xxs text-body text-muted-foreground")}>{t("desk.talk.easy")}</p>
              <div className="flex min-w-0 items-center gap-xs">
                <Button variant="ghost" size="icon-sm" className="-ml-xs text-muted-foreground" aria-label={t("desk.composer.attach")}><PaperclipIcon /></Button>
                <VoiceButton chord={null} on={false} downloading={null} twice onPress={noop} />
                <span className="flex-auto" />
                <TalkButton chord={null} onPress={noop} />
                <Button variant="secondary" size="icon-sm" className="rounded-full" aria-label={t("desk.composer.send")} disabled><ArrowUpIcon /></Button>
              </div>
            </>
          )}
        </div>
      </div>
      <ScenePointer left={pointer.left} top={pointer.top} shown={at < PRESSED + 400} pressed={at >= PRESSED && at < PRESSED + 400} />
    </div>
  );
}

/** The spoken message rises in where the bubble stood, and the answer after it. */
const ROOM_CSS = `[data-whats-new-scene="voice"] :is([data-scroll-anchor="${SAID}"], [data-scroll-anchor="${ANSWER}"]) { animation: wns-rise 0.4s cubic-bezier(0.2, 1, 0.3, 1) both; }`;
