// What's new scene for bots calling bots (1.5.2), in the room of Hide with 투자
// and 마케팅 beside it in the sidebar's bot tiles. The operator types `@` in the
// box, its menu lists the other bots, 빌드 of the Mac mini among them, and the
// pointer picks 마케팅: the box holds `@마케팅`, then 출시 글 써 줘, and sends it.
// 마케팅's thread stands under the message with its face; the pointer opens it
// at the right. There 마케팅 calls 빌드 by itself, 빌드 joins from its own
// computer and answers, and 마케팅 concludes; the thread's line in the room says
// how the two went back and forth. Nobody carried a word between two rooms.
// Drawn from the room's own parts and words (`SidebarBots`, `DeskChatHead`,
// `SceneTalk`, `DeskComposer`, `DeskMentionMenu`, `ThreadHead`, `TalkBar`); the
// menu is drawn in the picture, since the real one opens in a layer outside it.
// The bots, messages and work are examples, never the operator's.

import { useMemo, useRef } from "react";
import type { DeskItem } from "../../desk";
import type { DeskDraft } from "../../deskBoxes";
import type { MentionTree } from "../../deskComposer";
import { nowParts } from "../../deskNow";
import { boxWords, type MentionBot } from "../../botTalk";
import { withDeviceBots } from "../../deviceBots";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import type { DeskBot, DeskDeviceBot, DeskThreadRow } from "../../snapshot";
import { chatTalkOf, TalkBar, TalkBots } from "../desk/bot-talk";
import { DeskComposer } from "../desk/desk-composer";
import { DeskMentionMenu } from "../desk/desk-mention-menu";
import { DeskChatHead } from "../desk/desk-room";
import { ThreadHead } from "../desk/desk-thread-panel";
import { SidebarBots } from "../sidebar-bots";
import { sceneAnswer, SceneTalk, sceneThread, sceneSaid } from "./bot-talk";
import { ScenePointer, usePointerAt } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const BOT_CALL_LOOP_MS = 14_000;
/** `@` comes into the box and its menu opens; the pointer goes to 마케팅 and picks it. */
const AT = 500;
const MENU = 700;
const POINT = 1_100;
const PRESS = 1_900;
const PICKED = 2_100;
/** The rest of the words come in a letter at a time, then are sent. */
const TYPE = 2_300;
const TYPED = 3_100;
const SENT = 3_400;
/** 마케팅's thread stands under the message; the pointer opens it. */
const OPENED = 4_000;
const POINT_LINE = 4_500;
const PRESS_LINE = 5_200;
const SHOWN = 5_400;
/** 마케팅 calls 빌드, which joins and answers. */
const CALLED = 6_400;
const ANSWERED = 8_400;
/** 마케팅 concludes. */
const CONCLUDED = 10_200;
/** The moment a still picture shows: the whole talk beside the room. */
export const BOT_CALL_STILL_MS = 12_000;

const MINUTE = 60_000;
const HIDE = "hide";
const MARKETING = "marketing";
const MINI = "mini";
const BUILD = `core:${MINI}:bot:build`;
const THREAD = 144;
/** The conclusion's item, which ends the talk. */
const CONCLUSION = 6;
const SELECTION = { agent: "claude" as const, model: "opus", effort: "high" };
/** A message coming in, and a thread's line under it, rise in at the bottom. */
const ROOM_CSS = `[data-whats-new-scene="bot-call"] [data-scroll-anchor], [data-whats-new-scene="bot-call"] [data-desk-line] { animation: wns-rise 0.4s cubic-bezier(0.2, 1, 0.3, 1) both; }`;

const noop = () => undefined;
const NO_WORDS: DeskDraft = { text: "", mentions: [] };
const NO_ROWS: MentionTree = { rows: [], found: [], threads: [], projects: [] };

function bot(id: string, name: string, part: Partial<DeskBot> = {}): DeskBot {
  return { id, name, default: false, look: null, look_picked: false, photo: null, agent: "claude", model: "opus", effort: "high", selection: SELECTION, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0, profile: null, role: null, answer_style: "", talk_limit: 6, ...part };
}

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];

/** The scene's bots, messages and work, in the reader's language: examples, never the operator's. */
function story(t: Translate, now: number) {
  const marketing = bot(MARKETING, t("whatsNewScene.hideBots.marketing"), { look: { animal: "otter", color: "coral" }, look_picked: true, role: t("whatsNewScene.botCall.marketingRole") });
  const build: DeskDeviceBot = { id: BUILD, device_id: MINI, device: t("whatsNewScene.botCall.mini"), name: t("whatsNewScene.botCall.build"), look: { animal: "penguin", color: "teal" }, role: t("whatsNewScene.botCall.buildRole") };
  const hide = bot(HIDE, "Hide", { default: true });
  const invest = bot("invest", t("whatsNewScene.hideBots.invest"), { look: { animal: "fox", color: "mustard" }, look_picked: true, role: t("whatsNewScene.botCall.investRole") });
  const faces = withDeviceBots([hide, invest, marketing], [build]);
  return {
    now, hide, invest, marketing, build, faces,
    menu: [MARKETING, BUILD, "invest"].map((id): MentionBot => ({ bot: faces.find((one) => one.id === id)!, dimmed: null })),
    oldPost: t("whatsNewScene.botCall.oldPost"), oldReply: t("whatsNewScene.botCall.oldReply"),
    call: `@${marketing.name}`, ask: t("whatsNewScene.botCall.ask"), title: t("whatsNewScene.botCall.title"), reading: t("whatsNewScene.botCall.reading"),
    expect: t("whatsNewScene.botCall.expect"), toBuild: `@${build.name} ${t("whatsNewScene.botCall.toBuild")}`, fromBuild: t("whatsNewScene.botCall.fromBuild"), conclusion: t("whatsNewScene.botCall.conclusion"),
  };
}
type Story = ReturnType<typeof story>;

/** Which beat `at` falls in, as the test and the gallery read it. */
function beatOf(at: number): string {
  if (at >= CONCLUDED) return "concluded";
  if (at >= ANSWERED) return "answered";
  if (at >= CALLED) return "called";
  if (at >= SHOWN) return "shown";
  if (at >= OPENED) return "opened";
  if (at >= SENT) return "sent";
  if (at >= PICKED) return "typing";
  if (at >= MENU) return "menu";
  return "room";
}

/** The box's words at `at`: `@`, then the picked bot's chip and the rest a whole letter at a time; empty once sent. */
function draftAt(at: number, told: Story): DeskDraft {
  if (at < AT || at >= SENT) return NO_WORDS;
  if (at < PICKED) return { text: "@", mentions: [] };
  const letters = Array.from(told.ask);
  const words = letters.slice(0, Math.round(letters.length * Math.min(1, Math.max(0, at - TYPE) / (TYPED - TYPE)))).join("");
  return { text: `${told.call} ${words}`, mentions: [{ kind: "bot", id: MARKETING, name: told.marketing.name }] };
}

/** 마케팅's thread as the core says it at `at`: led by 마케팅 in Hide's room, 빌드 its guest once called, the talk ended by the conclusion. */
function threadAt(at: number, told: Story): DeskThreadRow {
  const done = at >= CONCLUDED;
  const called = at >= CALLED;
  const asked = called && at < ANSWERED;
  return sceneThread(THREAD, HIDE, told.title, told.now, 3, {
    opener: { kind: "operator" }, origin: { conversation: 0, item: 3, opened_by: "operator", asked_in: "conversation" }, lead: MARKETING,
    participants: [{ bot: MARKETING, role: "lead", state: done || asked ? "done" : "thinking" }, ...(called ? [{ bot: BUILD, role: "guest" as const, state: asked ? "thinking" as const : "done" as const }] : [])],
    ...(called ? { device_bots: [told.build], talk: { used: 1, total: 6, expect: told.expect, starter: MARKETING, ...(done ? { ended: CONCLUSION } : {}) } } : {}),
    replies: [CALLED, ANSWERED, CONCLUDED].filter((beat) => at >= beat).length, last_reply_at_unix_ms: told.now,
    // While 빌드 has the turn, the line says it is in the thread; 마케팅's own step stands otherwise.
    ...(done ? { state: "done", mark: "done", unread: true, preview: { kind: "text", text: told.conclusion } } : asked ? { state: "working", mark: "going" } : { state: "thinking", mark: "going", working_line: told.reading }),
  });
}

/** What the thread holds at `at` after the message that opened it: 마케팅's call, 빌드 coming in and answering, the conclusion. */
function talkAt(at: number, told: Story): DeskItem[] {
  const items: DeskItem[] = [];
  if (at >= CALLED) {
    items.push({ ...sceneSaid(3, told.toBuild, told.now), author: { kind: "bot", id: MARKETING, name: told.marketing.name }, call: { to: BUILD, n: 1 } } as DeskItem);
    items.push({ kind: "notice", id: 4, notice: "guest_joined", agent: null, detail: BUILD });
  }
  if (at >= ANSWERED) items.push(sceneAnswer(5, "claude", told.fromBuild, told.now, { bot: BUILD }));
  if (at >= CONCLUDED) items.push(sceneAnswer(CONCLUSION, "claude", told.conclusion, told.now));
  return items;
}

/** Where the pointer is, by the part's mark: 마케팅's row in the menu, then its thread's line in the room. */
function pointerTarget(at: number): string | null {
  if (at < POINT) return null;
  if (at < PICKED) return `[data-desk-mention-bot="${MARKETING}"]`;
  return at >= POINT_LINE && at < SHOWN ? `[data-desk-line="${THREAD}"]` : null;
}

const pointed = (at: number) => (at >= POINT && at < PICKED) || (at >= POINT_LINE && at < SHOWN);
const pressedAt = (at: number) => [PRESS, PRESS_LINE].some((press) => at >= press && at < press + 250);

export function BotCallScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const told = useMemo(() => story(t, Date.now()), [t]);
  const scene = useRef<HTMLDivElement>(null);
  const point = usePointerAt(scene, pointerTarget(at), { left: 45, top: 70 }, at);
  const bots = useMemo(() => ({ useBots: () => told.faces }), [told]);
  const beat = beatOf(at);
  const row = useMemo(() => threadAt(at, told), [beat, told]);
  const threads = useMemo(() => (at >= OPENED ? [row] : []), [at >= OPENED, row]);
  const room = useMemo<DeskItem[]>(() => [
    sceneSaid(1, told.oldPost, told.now - 3 * MINUTE), sceneAnswer(2, "claude", told.oldReply, told.now - 2 * MINUTE),
    ...(at >= SENT ? [sceneSaid(3, `${told.call} ${told.ask}`, told.now)] : []),
  ], [at >= SENT, told]);
  const talk = useMemo(() => talkAt(at, told), [beat, told]);
  const names = useMemo(() => told.faces.map((one) => one.name), [told]);
  const draft = draftAt(at, told);
  const going = at >= SENT && at < CONCLUDED;
  const tiles = [told.hide, told.invest, told.marketing].map((one) => ({ bot: one, unread: one.id === HIDE && at >= CONCLUDED, turn: false, working: going && one.id === HIDE }));
  /** 마케팅 has the turn: until it calls 빌드, and again once 빌드 answered. */
  const answering = (at >= SHOWN && at < CALLED) || (at >= ANSWERED && at < CONCLUDED);
  return (
    <TalkBots.Provider value={bots}>
      <div ref={scene} className={cn("relative flex overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="bot-call" data-scene-beat={beat} aria-hidden inert>
        <style>{SCENE_CSS}{ROOM_CSS}</style>
        <div className="flex w-[calc(var(--size-bot-tile-min)+2*var(--spacing-sm))] shrink-0 flex-col overflow-hidden border-r border-border bg-sidebar pt-sm">
          <SidebarBots tiles={tiles} selected={HIDE} folded={false} onOpen={noop} onFold={noop} onAdd={noop} onAction={noop} />
        </div>
        <div className="flex min-w-0 flex-1 flex-col" data-scene-room={HIDE}>
          <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md">
            <DeskChatHead bot={told.hide} now={nowParts({ asking: 0, reads: at >= CONCLUDED ? 1 : 0, active: going ? 1 : 0 })} />
          </div>
          <div className="flex min-h-0 flex-1 flex-col justify-end overflow-hidden">
            <SceneTalk bot={told.hide} items={room} threads={threads} botWords={names} />
          </div>
          <div className="relative shrink-0 px-md pb-md" data-scene-box={draft.text}>
            {at >= MENU && at < PICKED ? (
              <div className="wns-fade absolute inset-x-md bottom-full mb-sm overflow-hidden rounded-xl bg-popover text-body text-popover-foreground shadow-overlay" data-scene-menu="">
                <DeskMentionMenu tree={NO_ROWS} bots={told.menu} active={`bot:${MARKETING}`} onActive={noop} onSession={noop} onProject={noop} onFold={noop} onBack={noop} />
              </div>
            ) : null}
            <DeskComposer value={draft.text} draft={draft} label={t("desk.composer.labelOf", { name: told.hide.name })} placeholder={t("desk.talk.to", { name: told.hide.name })} onChange={noop} onSend={noop} />
          </div>
        </div>
        {at >= SHOWN ? (
          <div className="wns-fade flex w-[52%] shrink-0 flex-col border-l border-border bg-background" data-scene-thread={THREAD}>
            <ThreadHead thread={THREAD} title={told.title} row={row} workspace={null} onBack={noop} panel={null} chips={null} more={null} />
            {row.talk ? <TalkBar talk={row.talk} /> : null}
            <div className="flex min-h-0 flex-1 flex-col justify-end overflow-hidden">
              <SceneTalk
                bot={told.marketing} items={talk} threads={[]} botWords={names} row={row} talk={chatTalkOf(row, talk, told.faces, told.hide.name, null)}
                first={{ item: 1, text: `${told.call} ${told.ask}`, mentions: [], attachments: [], at_ms: told.now, replies: row.replies }}
                working={answering ? { phase: "thinking", since: null } : null}
              />
            </div>
            <div className="shrink-0 px-md pb-md">
              <DeskComposer value="" draft={NO_WORDS} label={t("desk.panel.reply")} placeholder={boxWords(row, (id) => told.faces.find((one) => one.id === id)?.name ?? "", t) ?? t("desk.panel.reply")} onChange={noop} onSend={noop} />
            </div>
          </div>
        ) : null}
        <ScenePointer {...point} shown={pointed(at)} pressed={pressedAt(at)} />
      </div>
    </TalkBots.Provider>
  );
}
