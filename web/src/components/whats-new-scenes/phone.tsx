// What's new scene for the new phone app: a phone on the picture's ground,
// drawn from the phone's own parts (`web/src/mobile/`). It opens on 알림 for
// every computer, `모든 기기 · 2`, with 내 차례 and 읽을 것 in the desktop's
// row part, each row's computer letters before its project; the bottom bar
// holds 알림, 에이전트, 미션 and PR. The pointer presses 에이전트, whose list
// leads with the bots and then the agents at work, and presses one: its
// conversation opens under the page head, the operator's ask, then the
// agent's thought and its calls on the thin activity rail, one at a time, and
// its answer. The bots and the work are the same story as the Hide Bot card,
// bigger jobs that are not code: 투자 and 마케팅, a launch post, a customer
// survey, a newsletter, and the investing bot's watchlist news. Nothing is a
// screenshot, and the work is an example, never the operator's.

import { PlusIcon } from "lucide-react";
import { useMemo, useRef } from "react";
import type { AcpSessionUpdate } from "../../desk";
import { useInterfaceTranslation } from "../../i18n/translator";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { cn } from "../../lib/utils";
import { BotSection, botTileItems } from "../../mobile/BotsScreen";
import { DeviceFold } from "../../mobile/Gathered";
import { GatheredAgentFace } from "../../mobile/ListRows";
import { Composer, PageHead, ScreenHead, SectionHead } from "../../mobile/layout";
import { PhoneMessages } from "../../mobile/messages";
import { AgentLead, PlaceParts } from "../../mobile/parts";
import { GROUP_TITLE, type GroupId, type PhoneAgent, type PhoneBot, type PhoneThreadUpdate } from "../../mobile/protocol";
import type { PhoneTab } from "../../mobile/store";
import { SettingsButton, TabBarView } from "../../mobile/TabBar";
import { formatElapsed } from "../elapsed";
import { Button } from "../ui/button";
import { RowButton } from "../ui/row-button";
import { ScenePointer, usePointerAt } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const PHONE_LOOP_MS = 12_000;
/** The pointer goes to 에이전트 on the bottom bar and presses it; the tab's list comes. */
const TAB_POINT = 2_000;
const TAB = 2_700;
/** It goes to the agent at work and presses it; its conversation opens. */
const OPEN_POINT = 4_400;
const OPEN = 5_100;
/** The agent's steps join the rail one at a time, then its answer. */
const STEPS = [5_700, 6_300, 6_800, 7_300, 7_800] as const;
const ANSWERED = 8_500;
/** The moment a still picture shows: the conversation with its steps on the rail and the answer. */
export const PHONE_STILL_MS = 9_500;

const MINUTE = 60_000;
/** The scene's clock, so a still picture says the same times. */
const NOW = Date.UTC(2026, 11, 6, 6, 10);
const MACBOOK = { room: "macbook", name: "MacBook Pro" };
const MINI = { room: "mini", name: "Mac mini" };
const HOSTS = [MACBOOK, MINI];

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];

function agent(pane: string, title: string, ago: number, part: Partial<PhoneAgent>): PhoneAgent {
  return {
    device_id: "local", pane_id: pane, root_pane_id: pane, group: "working", mark: "going", wait: null, descendants_working: 0,
    agent_kind: "claude", title, place: null, project: "marketing", device_label: null, changed_at_unix_ms: NOW - ago * MINUTE,
    line: null, status_code: "working", demand: "none", emphasized: false, holds_notification: false, ...part,
  };
}

type Row = { agent: PhoneAgent; host: typeof MACBOOK; ago: number };

/** The rows each list shows, in the reader's language: examples, never the operator's. */
function story(t: Translate) {
  const asking = agent("p1", t("whatsNewScene.phone.launch"), 2, { group: "needs_you", mark: "turn", status_code: "idle", demand: "question", emphasized: true, project: "marketing", line: { text: t("whatsNewScene.phone.launchAsk"), mode: "request", tone: "warning" } });
  const survey = agent("p2", t("whatsNewScene.phone.survey"), 6, { group: "done", mark: "done", status_code: "idle", emphasized: true, project: "research", line: { text: t("whatsNewScene.phone.surveyDone"), mode: "news", tone: "news" } });
  const newsletter = agent("p3", t("whatsNewScene.phone.newsletter"), 14, { group: "done", mark: "done", status_code: "idle", emphasized: true, project: "marketing", line: { text: t("whatsNewScene.phone.newsletterDone"), mode: "news", tone: "news" } });
  const news = agent("p4", t("whatsNewScene.hideBots.session"), 1, { emphasized: true, project: "invest-notes" });
  const ads = agent("p5", t("whatsNewScene.phone.ads"), 4, { project: "marketing" });
  const bots: PhoneBot[] = [
    { id: "hide", name: "Hide", default: true, look: null, agent: "claude", model: null, effort: null, unread: false, turn: false, counts: { asking: 0, active: 0 }, more: false },
    { id: "invest", name: t("whatsNewScene.hideBots.invest"), default: false, look: { animal: "fox", color: "mustard" }, agent: "claude", model: null, effort: null, unread: true, turn: false, counts: { asking: 0, active: 1 }, more: false },
    { id: "marketing", name: t("whatsNewScene.hideBots.marketing"), default: false, look: { animal: "otter", color: "coral" }, agent: "claude", model: null, effort: null, unread: false, turn: false, counts: { asking: 0, active: 1 }, more: false },
  ];
  const attention: [GroupId, Row[]][] = [["needs_you", [{ agent: asking, host: MACBOOK, ago: 2 }]], ["done", [{ agent: survey, host: MINI, ago: 6 }, { agent: newsletter, host: MACBOOK, ago: 14 }]]];
  const agents: [GroupId, Row[]][] = [["working", [{ agent: news, host: MINI, ago: 1 }, { agent: ads, host: MACBOOK, ago: 4 }]]];
  return { news, bots, attention, agents };
}

/** The opened conversation as a computer sends it: the operator's ask, the agent's thought, its calls and its answer, each with when it joins the rail. */
function conversation(t: Translate): { update: PhoneThreadUpdate; from: number }[] {
  let id = 0;
  const at = (seconds: number) => ({ hide: { at_ms: NOW - 2 * MINUTE + seconds * 1000 } });
  const one = (update: object, from: number) => ({ update: { id: (id += 1), update: update as AcpSessionUpdate }, from });
  const call = (toolCallId: string, kind: "read" | "edit" | "execute" | "search", title: string, seconds: number, from: number) => one({ sessionUpdate: "tool_call", toolCallId, kind, title, status: "completed", _meta: at(seconds) }, from);
  return [
    one({ sessionUpdate: "user_message_chunk", content: { type: "text", text: t("whatsNewScene.hideBots.post") }, messageId: "m1", _meta: at(0) }, 0),
    one({ sessionUpdate: "agent_thought_chunk", content: { type: "text", text: t("whatsNewScene.phone.thought") }, _meta: at(2) }, STEPS[0]),
    call("c1", "search", "Search watchlist news", 6, STEPS[1]),
    call("c2", "read", "Read watchlist.md", 9, STEPS[2]),
    call("c3", "search", "Search sector trends", 30, STEPS[3]),
    call("c4", "edit", "Write watchlist-notes.md", 41, STEPS[4]),
    one({ sessionUpdate: "agent_message_chunk", content: { type: "text", text: t("whatsNewScene.phone.answer") }, messageId: "m2", _meta: at(60) }, ANSWERED),
  ];
}

/** Which screen `at` shows. */
function screenOf(at: number): "attention" | "agents" | "conversation" {
  return at >= OPEN ? "conversation" : at >= TAB ? "agents" : "attention";
}

/** Where the pointer goes before each press, a part of the phone named by its mark; none once the conversation is open. */
function pointerTarget(at: number): string | null {
  if (at < OPEN_POINT) return '[data-phone-tab="agents"]';
  if (at < OPEN) return '[data-scene-row="p4"]';
  return null;
}

export function PhoneScene({ at }: SceneProps) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const told = useMemo(() => story(t), [t]);
  const said = useMemo(() => conversation(t), [t]);
  const scene = useRef<HTMLDivElement>(null);
  const screen = screenOf(at);
  const point = usePointerAt(scene, pointerTarget(at), { left: 58, top: 92 }, at);
  const pointer = { ...point, shown: (at >= TAB_POINT && at < TAB + 400) || (at >= OPEN_POINT && at < OPEN + 400), pressed: (at >= TAB && at < OPEN_POINT) || at >= OPEN };
  const rows = (groups: [GroupId, Row[]][]) => groups.map(([group, list]) => (
    <section key={group} className="px-xl pt-lg" data-phone-group={group}>
      <SectionHead title={t(GROUP_TITLE[group])} count={list.length} warning={group === "needs_you"} />
      <ul className="divide-y divide-border border-b border-border">
        {list.map(({ agent: one, host, ago }) => (
          <li key={one.pane_id} data-scene-row={one.pane_id}>
            <RowButton className="rounded-none px-none py-none hover:bg-transparent" onClick={noop}>
              <GatheredAgentFace agent={one} elapsed={formatElapsed(language, ago * MINUTE)} turn={null} computer={host.name} />
            </RowButton>
          </li>
        ))}
      </ul>
    </section>
  ));
  const list = (tab: PhoneTab, title: string, body: React.ReactNode) => (
    <div className="wns-fade flex min-h-0 flex-1 flex-col" data-scene-screen={tab}>
      <div className="min-h-0 flex-1 overflow-hidden">
        <ScreenHead
          title={title}
          line={<DeviceFold hosts={HOSTS} activeRoom={MACBOOK.room} needs={{}} />}
          action={<><Button variant="ghost" size="icon" aria-label={t("mobile.start.title")} className="size-(--size-touch-target) text-foreground"><PlusIcon aria-hidden="true" className="size-(--size-icon-lg)" /></Button><SettingsButton /></>}
        />
        {body}
      </div>
      <TabBarView active={tab} attention={1} onTab={noop} />
    </div>
  );
  return (
    <div ref={scene} className={cn("relative flex items-center justify-center overflow-hidden bg-muted py-md text-foreground", STAGE_SHAPE)} data-whats-new-scene="phone" data-scene-beat={screen} aria-hidden inert>
      <style>{SCENE_CSS}</style>
      <div className="flex h-full aspect-[9/17] flex-col overflow-hidden rounded-xl border-4 border-subtle-foreground bg-background" data-scene-phone="">
        {screen === "attention" ? list("attention", t("mobile.tab.attention"), rows(told.attention)) : null}
        {screen === "agents" ? list("agents", t("mobile.tab.agents"), <><BotSection tiles={botTileItems(told.bots)} dim={false} />{rows(told.agents)}</>) : null}
        {screen === "conversation" ? (
          <div className="wns-fade flex min-h-0 flex-1 flex-col" data-scene-screen="conversation">
            <PageHead back={{ label: t("mobile.list"), onClick: noop, tag: "true" }} lead={<AgentLead agent={told.news} />} title={told.news.title} line={<PlaceParts agent={told.news} alone />} />
            <div className="flex min-h-0 flex-1 flex-col justify-end overflow-hidden pb-md">
              <PhoneMessages messages={NO_MESSAGES} updates={said.filter((one) => at >= one.from).map((one) => one.update)} agent="claude" className="gap-md px-lg" />
            </div>
            <div className="px-lg pb-md">
              <Composer value="" onChange={noop} onSubmit={noop} placeholder={t("mobile.replyPlaceholder")} disabled={false} sendDisabled input={{ "aria-label": t("mobile.reply") }} />
            </div>
          </div>
        ) : null}
      </div>
      <ScenePointer {...pointer} />
    </div>
  );
}

const noop = () => undefined;
const NO_MESSAGES: never[] = [];
