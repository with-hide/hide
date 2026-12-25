import { ConnectionLine } from "./OfflineText";
// One agent's detail on the phone (PRD mobile-companion B24-B28, D-18): its
// head in two lines; the agent's conversation from its own transcript, the
// operator's messages as ❯ blocks and the agent's Markdown at full width, with
// older messages a pull to the top away; or the pane's recent rows read-only
// in the terminal's colours, wrapped at the phone's width because the pane is
// as wide as the desktop (a box-drawn rule is clipped to one line instead).
// The two small cells at the head's right switch between them while the pane has a conversation; a
// pane without one shows its terminal alone. The quick keys and one-line
// reply are on every detail, whatever its group.

import { agentAdapter } from "../agentAdapters";
import { pullLabel } from "../codeHost";
import { AnsiUp } from "ansi_up";
import { CircleAlertIcon, MessageSquareIcon, MoonIcon, TerminalIcon } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode, type UIEvent } from "react";
import { createPortal } from "react-dom";
import { Elapsed, useElapsed } from "../components/elapsed";
import { useInterfaceTranslation } from "../i18n/translator";
import { Button } from "../components/ui/button";
import { Tabs, TabsList, TabsTrigger } from "../components/ui/tabs";
import { wakeFailureReason, wakingLine } from "../sleep";
import type { DrawnSleep } from "../sleep";
import { AgentLead, copyOnPhone, PhoneChip, PhoneHumanTurn, PlaceParts } from "./parts";
import type { AskLine } from "../components/open-asks";
import { AnswerBand } from "../components/desk/post-menu";
import { sessionAnswer } from "../deskQuote";
import { DetailChildrenChip, PHONE_FACE } from "./ListRows";
import { Composer, PageHead } from "./layout";
import { lineParts } from "../agentRow";
import { statusText } from "../agentStatus";
import { closeDetail, endFind, findInConversation, foldSessionAsk, loadMore, loadOlder, openDetail, openPrPage, pressLook, readLatest, sendChoice, sendInterrupt, sendLeftover, sendKept, sendMessage, sendReply, setTab, takeKept, wakeAgent } from "./connection";
import { PhoneQueueGroup } from "./QueueGroup";
import { FindBar, FindButton, useFinding } from "./FindBar";
import { HeldKeyField } from "./HeldKeyField";
import { QuickKeys } from "./QuickKeys";
import { useTerminalKeys } from "./terminalKeys";
import { LeftoverStrip } from "../components/desk/leftover-strip";
import { LookCards, LookScreen, LooksChip, LooksList, lookOutputs } from "./Looks";
import { viewsInOrder } from "../components/conversation/rows";
import { ThreadView, type TurnViews } from "../components/desk/thread-view";
import { lineHolding, threadFindCount } from "../threadView";
import { outputTrayViews } from "../components/desk/output-shelf";
import type { RunningRow } from "../components/desk/running-work";
import type { DeskSessionRef, ThreadLine } from "../desk";
import { AskCardView } from "./AskCard";
import { BoxFoot, OverBox, TALK_SHARE } from "./TalkRoom";
import { phoneBots, phoneLines } from "./messages";
import { drawnTalk } from "./keptTalk";
import { firstNewLine } from "./newWords";
import { standsWithBox, takeOff } from "./giveBack";
import { agentPlace, drawnSent, isUnsure, sendingOf, sentFull, sentLine } from "./sentWords";
import { AttachButton, ComposerFiles, FileNoticeLine } from "./Attachments";
import { DictateButton, DictationBox, DictationLine, usePhoneDictation } from "./Dictation";
import { pickInto } from "./pickFiles";
import { REPLY_BAR, retryFile, useBoxFiles } from "./uploads";
import {
  agentWorking,
  askIdentity,
  keyTag,
  listedAgents,
  MAX_MESSAGES,
  messageCount,
  boxDrawingRow,
  inputFailure,
  noticeText,
  rowsProblem,
  AGENT_UNLISTED,
  type Conversation,
  type PhoneAsk,
  sleepTarget,
  replyAbout,
  replyProblem,
  type AgentKey,
  type DetailTab,
  type LookKind,
  type PhoneAgent,
  agentSince,
} from "./protocol";
import { agentOf, openMission, outOfReach, setReplyDraft, takesLines, usePhone } from "./store";
import { agentLinks, progress } from "./missionModel";
import { MissionChipFace, TONE_TEXT } from "../components/mission-tone";
import { chipWords, missionStalled, missionToneOf } from "../missions";
import { PR_LOOK } from "../prMark";
import { cn } from "../lib/utils";

const PULL_EDGE = 48;

type AnsiRow = { html: string; box: boolean };

/** One read's rows as HTML; a fresh converter, so no colour carries over from the last read. */
function ansiRows(text: string): AnsiRow[] {
  const ansi = new AnsiUp();
  ansi.use_classes = true;
  // Read-only rows: an OSC 8 link stays text, nothing on the page navigates away.
  ansi.url_allowlist = Object.create(null) as Record<string, number>;
  const rows = text.split("\n");
  if (rows.at(-1) === "") rows.pop();
  return rows.map((row) => {
    const html = ansi.ansi_to_html(row);
    return { html, box: boxDrawingRow(html.replace(/<[^>]*>/g, "")) };
  });
}

/** The tab on screen: 볼 것 only while the agent has Views (or hided has not listed them yet) or one is open; else the half hided reads. */
function shownTab(detail: NonNullable<ReturnType<typeof usePhone.getState>["detail"]>, hasConversation: boolean): DetailTab {
  const empty = detail.looks !== null && detail.looks.rows.length === 0 && !detail.look;
  const tab = detail.tab === "looks" && empty ? detail.view : detail.tab;
  return tab === "conversation" && !hasConversation ? "terminal" : tab;
}

/**
 * Whether the agent's detail opens on its conversation, as far as its row tells: one of the open computer's own whose session Hide reads,
 * which is every agent with an adapter; a connected device's has its terminal alone. The sample computer's agents are of no kind Hide has
 * an adapter for (`demoData.ts`) and each has a conversation. The computer's answer decides from then on.
 */
const opensOnConversation = (agent: Pick<PhoneAgent, "device_label" | "agent_kind">, demo: boolean): boolean => demo || (agent.device_label === null && agentAdapter(agent.agent_kind) !== undefined);

/** A cell of the head's switch: a touch target wide, drawn a control tall and pressed a touch target tall through the band its `after` adds above and below. */
const CELL = "relative h-(--size-control-lg) w-(--size-touch-target) rounded-sm px-none after:absolute after:inset-x-0 after:-inset-y-sm after:content-['']";

export function Detail({ onBack }: { onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  // The find bar over the conversation, on a computer that finds.
  const finds = usePhone((s) => s.finds);
  const [finding, setFinding] = useFinding();
  const detail = usePhone((s) => s.detail);
  const groups = usePhone((s) => s.groups);
  const folded = usePhone((s) => s.folded);
  const demo = usePhone((s) => s.demo);
  const agent = agentOf(groups, detail?.key ?? null, folded);
  const rows = detail?.rows ?? null;
  const conversation = detail?.conversation ?? null;
  // The shell under a sleeping agent is not who the operator was talking to: its state stands in the terminal's place, nothing can
  // be sent and its conversation is not offered; the Views it opened stay open on the computer, so 볼 것 still reads them.
  const sleep = agent?.sleep ?? null;
  // Until the computer answers, the row says which of the two the agent opens on, so a kept row pressed before it opens as it stays.
  const reading = conversation === null && (agent ? opensOnConversation(agent, demo) : detail?.offList !== undefined);
  const hasConversation = (reading || (conversation !== null && conversation !== "none")) && !sleep;
  const hasLooks = (detail?.looks?.rows.length ?? 0) > 0;
  const unseen = detail?.looks?.rows.filter((row) => row.unseen).length ?? 0;
  const tab = detail ? shownTab(detail, hasConversation) : "conversation";
  // A View stands over whichever tab it was pressed on, the conversation or 볼 것, and its back returns there.
  const viewing = detail?.look ?? null;
  const showsConversation = !viewing && tab === "conversation" && hasConversation;
  // A pane that left the list is gone for the reply bar too (B28); one opened by its address that no frame holds (a thread's
  // mission session, mission-147) is gone only when the computer says so.
  const gone = rows?.state === "gone" || (groups !== null && !agent && detail?.offList === undefined);
  // The terminal says what became of the terminal; over the conversation, 볼 것 and a View, a gone agent is one no longer in the
  // list, said quietly, since the Views it opened can still be read (B28).
  const onTerminal = !viewing && tab !== "looks" && !showsConversation;
  const rowsNote = onTerminal && rows ? rowsProblem(rows.state) : null;
  const unlisted = gone && !onTerminal;
  const note = rowsNote ?? (unlisted ? AGENT_UNLISTED : gone && !rows ? rowsProblem("gone") : null);
  const offline = usePhone(outOfReach);
  // The words being written to this agent and the question of its tray they answer (`답하기`), which the store keeps until they are taken.
  const key = detail?.key ?? null;
  const draft = usePhone((s) => (key ? s.replyDrafts[keyTag(key)] : undefined));
  const answers = showsConversation ? (draft?.question ?? null) : null;
  const answerQuestion = (ask: AskLine | null) => {
    if (key) setReplyDraft(key, { question: ask ? { id: ask.id, text: ask.text } : undefined });
    // Within the press: a phone's browser raises the keyboard for nothing later.
    document.querySelector<HTMLElement>("[data-phone-reply]")?.focus();
  };
  // The reply bar, every half's, in the one place: what the conversation stands over it goes into `tray`, a place before it, so the
  // bar is never drawn anew under a cursor when the conversation comes or gives way to the terminal.
  const [tray, setTray] = useState<HTMLElement | null>(null);
  const bar = (
    <ReplyBar
      text={draft?.text ?? ""}
      setText={(text) => { if (key) setReplyDraft(key, { text }); }}
      answers={answers}
      onAnswers={answerQuestion}
      ended={gone || sleep !== null}
      about={viewing ? { name: viewing.row.name, kind: viewing.row.kind } : null}
      offline={offline}
      keys={onTerminal}
      ask={showsConversation ? (detail?.ask ?? null) : null}
      working={agent ? agentWorking(agent) : false}
      onTerminal={() => setTab("terminal")}
    />
  );
  const noteLine = note ? (
    <p
      role="status"
      className={cn("shrink-0 px-lg py-sm text-subhead", unlisted ? "text-muted-foreground" : "text-warning")}
      data-phone-rows-state={rowsNote ? rows?.state : "gone"}
      data-phone-agent-unlisted={unlisted ? "true" : undefined}
    >
      {noticeText(t, note)}
    </p>
  ) : null;
  if (viewing) {
    const back = tab === "looks" ? { label: t("mobile.tab.looks"), tag: "looks" } : { label: t("mobile.tab.conversation"), tag: "conversation" };
    // A screen of its own (`key`): the conversation leaves whole, so the place it was read at is kept before its head is taken away.
    return (
      <main key="viewer" className="flex h-full flex-col" data-phone-detail={detail ? `${detail.key.device_id}|${detail.key.pane_id}` : ""}>
        <LookScreen look={viewing} rows={detail?.looks?.rows ?? []} back={back}>{noteLine}</LookScreen>
        {bar}
      </main>
    );
  }
  return (
    <main key="detail" className="flex h-full flex-col" data-phone-detail={detail ? `${detail.key.device_id}|${detail.key.pane_id}` : ""}>
      <PageHead
        back={{ label: t("mobile.list"), onClick: onBack, tag: "true" }}
        lead={agent ? <AgentLead agent={agent} /> : null}
        title={agent?.title ?? detail?.offList ?? ""}
        action={(
          // Over the line under it, so a press at the cells' lower edge is theirs.
          <span className="relative flex items-center gap-xs">
            {finds && showsConversation ? <FindButton last={false} open={finding} onPress={() => setFinding(!finding)} /> : null}
            {hasConversation || hasLooks ? <ViewSwitch tab={tab} conversation={hasConversation} /> : null}
          </span>
        )}
      >
        {detail ? (
          <AgentLine agent={agent ?? null} state={!sleep}>
            {agent && !sleep ? <DetailChildrenChip key={`${agent.device_id}|${agent.pane_id}`} agent={agent} /> : null}
            {hasLooks ? <LooksChip unseen={unseen} on={tab === "looks"} onPress={() => setTab("looks")} data-phone-view="looks" data-state={tab === "looks" ? "active" : "inactive"} /> : null}
            <DetailLinks agentKey={detail.key} />
          </AgentLine>
        ) : null}
        {/* As far under the chips as a finger that presses one, or the copy beside the place, reaches past its own line. */}
        {agent ? <PhoneHumanTurn agent={agent} inset="mt-xl" /> : null}
      </PageHead>
      <ConnectionLine className="px-lg" />
      {noteLine}
      {finding && showsConversation ? <SessionFindBar onClose={() => setFinding(false)} /> : null}
      {sleep && detail && tab !== "looks" ? (
        <SleepState sleep={sleep} agentKey={detail.key} />
      ) : tab === "looks" && detail ? (
        // The last list stays under the unreachable line, dimmed (B45); its rows still open the copies this phone kept.
        <div className={`flex min-h-0 flex-1 flex-col ${offline ? "opacity-(--opacity-dimmed)" : ""}`} aria-busy={offline}>
          <LooksList looks={detail.looks} scrollKey={`${detail.key.device_id}|${detail.key.pane_id}`} />
        </div>
      ) : !showsConversation ? (
        <Scrollback text={rows?.text ?? ""} more={rows?.more ?? false} lines={rows?.lines ?? 0} loading={!rows} alternateScreen={rows?.alternateScreen ?? false} conversation={hasConversation} />
      ) : (
        <SessionConversation conversation={conversation} agent={agent ?? null} answering={answers?.id ?? null} onAnswer={answerQuestion} ask={detail?.ask ?? null} disabled={gone || offline || sleep !== null} tray={tray} />
      )}
      <OverBox place={setTray} />
      {bar}
    </main>
  );
}

/**
 * The missions and pull requests this agent belongs to, one chip each on the head's second line, in the desktop pane header's
 * order (mission-131): the desktop's mission face (its mark, `!` for the operator's turn, `k/n`) and a pull request's state mark and
 * `#number`; the chip's name says the mission's title and a worker's step. A chip opens that page on its tab and closes the detail,
 * and the page's back opens this detail again (`goBack`). Nothing at all, not even its room, when the agent belongs to nothing.
 */
function DetailLinks({ agentKey }: { agentKey: AgentKey }) {
  const { t } = useInterfaceTranslation();
  const missions = usePhone((s) => s.missions);
  const prs = usePhone((s) => s.prs?.items ?? null);
  const notices = usePhone((s) => s.notices);
  const links = useMemo(() => agentLinks(agentKey, missions, prs, notices), [agentKey, missions, prs, notices]);
  if (links.missions.length === 0 && links.prs.length === 0) return null;
  // Each chip sits inside a press area of a touch target's height, so a row of them stays light.
  const chip = "-my-sm h-auto min-h-(--size-touch-target) max-w-full px-none py-none font-normal hover:bg-transparent";
  return (
    <div className="flex max-w-full min-w-0 shrink-0 flex-wrap gap-x-sm gap-y-xl" data-phone-detail-links="true">
      {links.missions.map(({ mission, node, turn }) => {
        const { done, total } = progress(mission);
        return (
          <Button key={mission.id} variant="ghost" className={chip} data-phone-detail-mission={mission.id}
            aria-label={[t("mobile.tab.missions"), mission.title, node?.title, `${done}/${total}`].filter(Boolean).join(" · ")} onClick={() => { openMission(mission.id); closeDetail(); }}>
            <PhoneChip className={cn("font-mono", TONE_TEXT[missionToneOf(mission.status, turn, missionStalled(mission))])} data-phone-detail-mission-progress={`${done}/${total}`}>
              <MissionChipFace turn={turn} delay={false} status={mission.status} counts={chipWords(mission).counts} icon="size-(--size-icon)" />
            </PhoneChip>
          </Button>
        );
      })}
      {links.prs.map((pr) => {
        const { icon: Icon, tone } = PR_LOOK[pr.state];
        return (
          <Button key={pr.key} variant="ghost" className={chip} data-phone-detail-pr={pr.key}
            aria-label={`${pullLabel(pr)} ${pr.title}`} onClick={() => { openPrPage(pr.key); closeDetail(); }}>
            <PhoneChip className="font-mono text-subtle-foreground">
              <Icon aria-hidden="true" className={cn("size-(--size-pr-icon) shrink-0", tone)} />
              {pullLabel(pr)}
            </PhoneChip>
          </Button>
        );
      })}
    </div>
  );
}

/** The find bar over the session's conversation, which ends its find as it goes: closed, or the terminal shown. */
function SessionFindBar({ onClose }: { onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const find = usePhone((s) => s.detail?.find?.section ?? null);
  useEffect(() => endFind, []);
  return <FindBar count={(term) => threadFindCount(find, () => true, term, t)} onStep={findInConversation} onClose={onClose} />;
}

/** The head's switch between the agent's conversation and its terminal, two small cells; neither is lit while 볼 것 stands. */
function ViewSwitch({ tab, conversation }: { tab: DetailTab; conversation: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <Tabs value={tab} onValueChange={(value) => setTab(value as DetailTab)}>
      <TabsList className="gap-none rounded-md" data-phone-views="">
        {conversation ? <TabsTrigger value="conversation" className={CELL} aria-label={t("mobile.tab.conversation")} data-phone-view="conversation"><MessageSquareIcon aria-hidden="true" className="size-(--size-icon-lg)" /></TabsTrigger> : null}
        <TabsTrigger value="terminal" className={CELL} aria-label={t("mobile.tab.terminal")} data-phone-view="terminal"><TerminalIcon aria-hidden="true" className="size-(--size-icon-lg)" /></TabsTrigger>
      </TabsList>
    </Tabs>
  );
}

/** The column the head's second line starts in: under the title, after the back button. */
const HEAD_INSET = "ml-[calc(var(--size-touch-target)-var(--spacing-md)+var(--spacing-xs))]";

/**
 * The head's second line, the head's width: where the agent stands, the state's word in its mark's colour and how long ago it
 * changed (`state`, not while it sleeps, which the page says), its chips (`children`), then its project · branch, which gives way
 * first and is cut with `…`. A chip takes no more height than the words, its press reaching past the line, so one that comes or goes
 * moves nothing under the head; those the line cannot hold go on under it, as far apart as two presses are tall.
 */
function AgentLine({ agent, state, children }: { agent: PhoneAgent | null; state: boolean; children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const waiting = agent?.line ? lineParts(t, agent.wait === "children" && agent.wait_count === undefined ? { ...agent, wait_count: agent.descendants_working } : agent, agent.line).lead : null;
  // An agent asking the operator reads as their turn, not as the core's idle; one that waits for its children or for replies says so.
  const word = agent && state ? (waiting ?? (agent.mark === "turn" ? t("agents.mark.turn") : statusText(t, agent.status_code))) : null;
  return (
    <div className={cn("-mt-xs flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xl text-body text-muted-foreground [&_button]:-my-md", HEAD_INSET)} data-phone-head-line="" data-phone-status={word ?? undefined}>
      {agent && word ? <span className={cn("shrink-0", STATE_TONE[agent.mark])}>{word}</span> : null}
      {agent && word ? <Elapsed since={agentSince(agent)} className="shrink-0 font-mono" /> : null}
      {children}
      {/* Where a few letters of it have no room it goes whole: they wrap under the empty first piece, out of the one line that shows. */}
      {agent ? (
        <span className="-my-xs flex h-(--size-control-sm) min-w-0 flex-1 basis-0 flex-wrap content-start overflow-hidden">
          <span className="h-full w-0" />
          <span className="flex h-full min-w-(--size-touch-target) flex-1 basis-0 items-center gap-xs">{word ? <span aria-hidden="true">·</span> : null}<PlaceParts agent={agent} alone /></span>
        </span>
      ) : null}
    </div>
  );
}

/** The state's word takes the colour of the row's mark; a resting agent's is as quiet as its place. */
const STATE_TONE: Partial<Record<PhoneAgent["mark"], string>> = {
  going: "text-status-working",
  waiting: "text-status-working",
  turn: "text-warning",
  look: "text-warning",
  done: "text-success",
};

/**
 * What the detail shows in place of the terminal while the agent sleeps, in the
 * desktop's words (`SleepCard`): Sleeping with Wake agent, Waking…, or the
 * resume failure with its reason, Retry and Start new session.
 */
function SleepState({ sleep, agentKey }: { sleep: DrawnSleep; agentKey: AgentKey }) {
  const { t } = useInterfaceTranslation();
  const away = usePhone(outOfReach);
  const action = usePhone((s) => s.sleepAction);
  const mine = action?.sleepId === sleepTarget(agentKey) ? action : null;
  const blocked = away || !!mine?.requestId;
  return (
    <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-sm bg-background px-lg text-center" data-phone-sleep={sleep.state}>
      {sleep.state === "failed" ? (
        <>
          <CircleAlertIcon aria-hidden="true" className="size-(--size-icon-lg) text-destructive" />
          <p className="text-title text-foreground">{t("panes.sleep.resumeFailed")}</p>
          {sleep.reason ? (
            <p className="max-w-full text-body text-muted-foreground" role="alert">
              {wakeFailureReason(sleep, t)}
            </p>
          ) : null}
        </>
      ) : (
        <>
          <MoonIcon aria-hidden="true" className="size-(--size-icon-lg) text-muted-foreground" />
          <p className="text-title text-foreground" role={sleep.state === "waking" ? "status" : undefined}>
            {sleep.state === "waking" ? t("panes.sleep.waking") : t("panes.sleep.sleeping")}
          </p>
          {sleep.state === "waking" ? (
            <p className="text-body text-muted-foreground">{wakingLine(sleep, Date.now(), t)}</p>
          ) : sleep.progress ? (
            <p className="max-w-full truncate text-body text-muted-foreground">{sleep.progress}</p>
          ) : null}
        </>
      )}
      {sleep.state === "sleeping" ? (
        <Button variant="secondary" className="mt-xs h-(--size-touch-target) px-lg text-title" disabled={blocked} data-phone-wake="wake" onClick={() => wakeAgent(agentKey)}>
          {t("panes.sleep.wake")}
        </Button>
      ) : null}
      {sleep.state === "failed" ? (
        <div className="mt-xs flex items-center gap-sm">
          <Button variant="secondary" className="h-(--size-touch-target) px-lg text-title" disabled={blocked} data-phone-wake="retry" onClick={() => wakeAgent(agentKey)}>
            {t("common.retry")}
          </Button>
          <Button variant="outline" className="h-(--size-touch-target) px-lg text-title" disabled={blocked} data-phone-wake="fresh" onClick={() => wakeAgent(agentKey, true)}>
            {t("panes.sleep.newSession")}
          </Button>
        </div>
      ) : null}
      {mine?.error ? (
        <p role="alert" className="text-body text-destructive" data-phone-wake-error="true">
          {t("panes.sleep.requestFailed")}
        </p>
      ) : null}
    </div>
  );
}

/**
 * Keeps the newest line in view while the reader is at the bottom, when lines
 * arrive and when the view itself grows or shrinks (the keyboard coming up
 * over the reply bar, the arrow keys unfolding); a reader scrolled up stays
 * where they were. When older lines arrive on top (`top` changes), keeps the
 * line they were on where it was (B24, B25). A scroll near the top calls
 * `onTop`.
 */
function usePinnedScroll(content: unknown, top: number, onTop: () => void) {
  const scroller = useRef<HTMLDivElement>(null);
  const pinned = useRef(true);
  const heightBefore = useRef(0);
  const viewBefore = useRef(0);
  const topBefore = useRef(top);
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element) return;
    if (pinned.current) element.scrollTop = element.scrollHeight;
    else if (top !== topBefore.current) element.scrollTop += element.scrollHeight - heightBefore.current;
    heightBefore.current = element.scrollHeight;
    viewBefore.current = element.clientHeight;
    topBefore.current = top;
  }, [content, top]);
  useEffect(() => {
    const element = scroller.current;
    if (!element || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => {
      if (pinned.current) element.scrollTop = element.scrollHeight;
      heightBefore.current = element.scrollHeight;
      viewBefore.current = element.clientHeight;
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  const onScroll = (event: UIEvent<HTMLDivElement>) => {
    const element = event.currentTarget;
    // A view that changed its own height since it was last kept in place is not a reader leaving the bottom: the observer above,
    // which runs after this event in the same frame, puts it back first.
    if (element.clientHeight === viewBefore.current) pinned.current = element.scrollHeight - element.scrollTop - element.clientHeight < PULL_EDGE;
    heightBefore.current = element.scrollHeight;
    if (element.scrollTop < PULL_EDGE) onTop();
  };
  return { scroller, onScroll };
}

function Scrollback({ text, more, lines, loading, alternateScreen, conversation }: { text: string; more: boolean; lines: number; loading: boolean; alternateScreen: boolean; conversation: boolean }) {
  const { t } = useInterfaceTranslation();
  const rows = useMemo(() => ansiRows(text), [text]);
  const { scroller, onScroll } = usePinnedScroll(rows, lines, () => {
    if (more) loadMore();
  });
  return (
    <div ref={scroller} className="min-h-0 flex-1 overflow-auto overscroll-contain bg-background px-lg py-md" data-phone-scrollback={lines} onScroll={onScroll}>
      {more ? <p className="pb-sm text-center text-body text-muted-foreground">{t("mobile.pullOlder")}</p> : null}
      {alternateScreen && !more ? (
        conversation ? (
          <Button variant="text" size="inline" className="mb-sm min-h-(--size-touch-target) w-full whitespace-normal break-keep text-left text-body text-muted-foreground" data-phone-screen-history onClick={() => setTab("conversation")}>
            {t("mobile.screenHistory")}
          </Button>
        ) : <p className="pb-sm break-keep text-body text-muted-foreground" data-phone-screen-history>{t("mobile.screenHistory")}</p>
      ) : null}
      {loading ? <p className="text-body text-muted-foreground">{t("mobile.loading")}</p> : null}
      <pre aria-label={t("mobile.recentOutput")} className="phone-ansi m-none font-mono text-caption leading-normal text-foreground">
        {rows.map((row, index) => (
          <span
            key={index}
            className={`block overflow-hidden ${row.box ? "whitespace-pre" : "whitespace-pre-wrap wrap-anywhere"}`}
            // ansi_up escapes the text; it adds only its own colour spans. A blank row keeps its line,
            // and a row's trailing padding in a background colour stops at the page's margin.
            dangerouslySetInnerHTML={{ __html: row.html || " " }}
          />
        ))}
      </pre>
    </div>
  );
}

const NOTHING_SAID: ThreadLine[] = [];
const NOT_READ: Conversation = { messages: [], updates: [], parts: {}, sessions: {}, before: null };

/**
 * The agent's conversation (mission-135 tray-phone): the desktop's own (`ThreadView`) at the phone's size, from the lines the
 * desktop's reader makes of what the computer sent (`phoneLines`), the owl's line while the agent works, its own question card at
 * the end, and over the reply bar the tray the desktop draws over its box: the questions its session put to the operator
 * (`open_asks`), the Views not looked at yet (볼 것's list, opening on 볼 것) and what it still runs, a running child opening its
 * detail. A pull to the top reads the page before.
 */
function SessionConversation({ conversation: read, agent, answering, onAnswer, ask, disabled, tray }: { /** Null while it is being read. */ conversation: Conversation | null; agent: PhoneAgent | null; answering: string | null; onAnswer: (ask: AskLine | null) => void; ask: PhoneAsk | null; disabled: boolean; /** The place over the reply bar where its tray stands (`OverBox`). */ tray: HTMLElement | null }) {
  const { t } = useInterfaceTranslation();
  // Under a copy this phone kept, nothing runs or waits that the computer has not said.
  const copy = usePhone((s) => s.detail?.awaits === "copy");
  const unfinished = usePhone((s) => s.detail?.unfinished === true);
  const conversation = useMemo(() => (!read ? NOT_READ : copy ? drawnTalk(read) : read), [read, copy]);
  const { before } = conversation;
  // The phone holds at most `MAX_MESSAGES` messages and reads no page past them: the conversation then has nothing more to
  // read before them, so a question or running work asked further up reads as not in it, and the line says the cap.
  const count = messageCount(conversation);
  const capped = before !== null && count >= MAX_MESSAGES;
  const older = before !== null && !capped;
  const groups = usePhone((s) => s.groups);
  const agents = useMemo(() => (groups ? listedAgents(groups) : []), [groups]);
  const { lines: recorded, keys } = useMemo(() => phoneLines(conversation, agents), [conversation, agents]);
  const running = usePhone((s) => s.detail?.running ?? null);
  const key = usePhone((s) => s.detail?.key ?? null);
  // What was said here stands at the end until the record shows it; the page around a find's hit is not the end.
  const place = key ? agentPlace(key) : null;
  const sent = usePhone((s) => s.sent);
  const connected = usePhone((s) => s.connected);
  const said = useMemo(() => (conversation.apart ? NOTHING_SAID : drawnSent(sent, place, false).map((one) => sentLine(one, sendingOf(one, ({ id }) => ({ onSend: connected ? () => sendKept(id) : null, onBack: () => takeKept(id), unsure: isUnsure(one) }))))), [conversation.apart, sent, place, connected]);
  const lines = useMemo(() => (said.length > 0 ? [...recorded, ...said] : recorded), [recorded, said]);
  const looks = usePhone((s) => s.detail?.looks?.rows ?? null);
  // A computer that puts no session's question away from the phone shows no `×`.
  const folds = usePhone((s) => s.sessionAskFolds);
  const answersLines = usePhone(takesLines);
  // The one working decision the desktop reads too: the row's own, from a computer that sends it.
  const apart = conversation.apart === true;
  // Around a message a find brought nothing runs: what the agent does now stands at the session's end.
  const working = agent && !apart && !copy ? agentWorking(agent) : false;
  const commandSince = working && running?.kind === "command" ? running.since_ms : null;
  // While it works, the owl's line is timed as the desktop's is: from the turn's one start. A Mac that predates the turn times
  // it as it did, from its command's start or the last word or change. An unknown running line draws no owl, since a command
  // may run among the calls the computer did not keep.
  const footed = working && running?.kind !== "unknown";
  const lastAt = lines.findLast((line) => line.kind === "agent")?.atMs ?? 0;
  const since = !footed ? null : agent?.turn ? (agent.turn.started_at_unix_ms ?? null) : (commandSince ?? (Math.max(lastAt, agent?.changed_at_unix_ms ?? 0) || null));
  // A letter from a bot's thread the phone lists is that bot's message, as on the desktop (`phoneBots`).
  const held = usePhone((s) => s.bots);
  const bots = useMemo(() => phoneBots(held), [held]);
  // What the tray reads, from the agent's own row: its counts, and its children named by their rows.
  const row = useMemo<RunningRow | null>(() => (agent && !copy ? phoneRunningRow(agent) : null), [agent, copy]);
  const fresh = usePhone((s) => s.detail?.fresh);
  const newWords = useMemo(() => firstNewLine(lines, conversation.updates, fresh), [lines, conversation, fresh]);
  const childRows = useMemo(() => new Map([...(agent?.children ?? []), ...(agent?.more_children ?? [])].map((child) => [child.pane_id, child])), [agent]);
  const views = useMemo(() => (looks ? outputTrayViews(lookOutputs(looks), (output) => {
    const look = looks.find((one) => one.id === output.id);
    if (!look) throw new Error(`View ${output.id} is not one the detail lists`);
    pressLook(look);
  }) : null), [looks]);
  // A turn's Views under its words, from the same list 볼 것 draws, so a press on either opens the one viewer and a closed one leaves both.
  const turnViews = useMemo<TurnViews>(() => {
    const byId = new Map((looks ?? []).map((look) => [look.id, look]));
    return {
      listed: (id) => byId.has(id),
      draw: (ids) => <LookCards rows={ids.flatMap((id) => byId.get(id) ?? [])} onPress={(look) => pressLook(look, viewsInOrder(lines))} />,
    };
  }, [looks, lines]);
  const find = usePhone((s) => s.detail?.find ?? null);
  const found = useMemo(() => {
    if (!find || find.at === null) return null;
    const id = lineHolding(conversation.updates.map((one) => String(one.id)), lines, String(find.at));
    return id === null ? null : { id, term: find.section.term, at: `${find.at}:${find.press}` };
  }, [find, conversation, lines]);
  // A name the conversation presses opens that agent's detail: one of this phone's rows by its pane, else by the name it is known by here.
  const onSession = useCallback((session: DeskSessionRef) => {
    const listed = session.pane_id && key ? agents.find((one) => one.pane_id === session.pane_id && one.device_id === key.device_id) : undefined;
    const target = listed ? { device_id: listed.device_id, pane_id: listed.pane_id } : keys.get(session.name);
    if (target) openDetail(target);
  }, [agents, key, keys]);
  return (
    <div className={cn(TALK_SHARE, "flex flex-col bg-background")} data-phone-conversation={count} data-phone-older={capped ? "capped" : older ? "more" : undefined}>
      {capped ? <p className="shrink-0 px-lg py-xs text-center text-body text-muted-foreground" data-phone-message-limit={MAX_MESSAGES}>{t("mobile.messageLimit", { limit: MAX_MESSAGES })}</p> : null}
      <ThreadView
        job={null}
        agent={agent?.agent_kind ?? null}
        running={footed}
        unfinished={unfinished}
        workingSince={since}
        workingPhase={commandSince !== null ? "other" : null}
        row={row}
        childRows={childRows}
        face={PHONE_FACE}
        lines={lines}
        reading={read === null}
        bots={bots}
        composer={null}
        inputBox={(over) => (tray ? createPortal(over, tray) : null)}
        ask={ask && !apart ? <AskCard ask={ask} disabled={disabled} /> : null}
        found={found}
        onLatest={apart ? readLatest : undefined}
        asks={agent?.open_asks}
        // The question goes on a line of its own before the words, which a computer of one-line replies refuses.
        onAnswer={answersLines ? onAnswer : undefined}
        answering={answering}
        onAsk={folds && key ? (id, status) => {
          if (status === "dismissed" && answering === id) onAnswer(null);
          foldSessionAsk(key, id, status);
        } : undefined}
        views={views}
        turnViews={turnViews}
        newWords={newWords}
        onReachTop={older ? loadOlder : undefined}
        olderLeft={older}
        scrollKey={key ? `phone:${key.device_id}|${key.pane_id}` : null}
        size="phone"
        onMission={(id) => { openMission(id); closeDetail(); }}
        outputOf={(output) => output}
        onOutput={noOutput}
        onSession={onSession}
        onCopy={copyOnPhone}
      />
    </div>
  );
}

/** What the tray reads of an agent's own row on the phone, in the shape it reads the desktop's (`RunningRow`). */
function phoneRunningRow(agent: PhoneAgent): RunningRow {
  return {
    subagents: agent.subagents,
    subagent_rows: agent.subagent_rows,
    turn: agent.turn,
    lineage_child_pane_ids: [...(agent.children ?? []), ...(agent.more_children ?? [])].map((child) => child.pane_id),
    direct_child_counts: agent.children_working === undefined ? undefined : { working: agent.children_working },
  };
}

/** The desktop's tiles of a turn's Views, which the phone draws as rows of its own (`turnViews`), so nothing opens one of them. */
const noOutput = () => undefined;

/** The card on the phone: the choice marked here is kept for its turn, and 답하기 sends it to the computer (`sendChoice`). */
export function AskCard({ ask, disabled }: { ask: PhoneAsk; disabled: boolean }) {
  const { t } = useInterfaceTranslation();
  const key = usePhone((s) => s.detail?.key ?? null);
  const identity = key ? askIdentity(key, ask) : null;
  const answered = usePhone((s) => (identity ? s.answers[identity] : undefined)) ?? null;
  const [marked, setMarked] = useState<{ identity: string; id: string } | null>(null);
  const waited = useElapsed(ask.since_ms);
  // Keys tapped over the terminal may still be on their way here.
  const held = usePhone((s) => s.pendingInput !== null);
  // The answer sent for this ask stands for the mark too, so a card drawn again (the strip unfolded, the detail opened again)
  // still shows what was sent.
  return (
    <AskCardView
      size="phone"
      ask={ask}
      disabled={disabled}
      held={held}
      waited={waited}
      picked={marked && marked.identity === identity ? marked.id : (answered?.choice ?? null)}
      answer={answered?.state ?? null}
      error={answered?.state === "failed" ? noticeText(t, answered.notice) : null}
      inTerminal={answered?.state === "failed" && answered.inTerminal}
      onPick={(id) => identity && setMarked({ identity, id })}
      onAnswer={sendChoice}
      onTerminal={() => setTab("terminal")}
    />
  );
}

/**
 * `about` is the View on screen: the reply leaves with its name in front, in brackets (B30), so the agent knows which one it is
 * about, while the field says only `이 페이지에 대해 답장` or `이 파일에 대해 답장` (Doop 11, 12), which no long name cuts, or that a
 * reply waits for the connection while a kept View is read `offline` (mission-177, frame ⑥). `keys` is
 * true on the terminal alone (Doop 05), where the operator sees what a key does; the conversation answers an ask with its card, and
 * 볼 것 with words. Files go up the same way from the conversation and from a View, on a computer that takes them.
 */
function ReplyBar({ text, setText, answers, onAnswers, ended, about, offline, keys, ask, working, onTerminal }: { text: string; setText: (text: string) => void; /** The question the reply answers (`답하기`), over the field. */ answers: { text: string } | null; onAnswers: (ask: null) => void; /** Nobody is there to reply to: the agent is gone or sleeps. */ ended: boolean; about: { name: string; kind: LookKind } | null; offline: boolean; keys: boolean; ask: PhoneAsk | null; working: boolean; onTerminal: () => void }) {
  const { t } = useInterfaceTranslation();
  const disabled = ended || offline;
  const pending = usePhone((s) => s.pendingInput);
  const stopWaits = usePhone((s) => s.stopWaits);
  const failed = usePhone((s) => s.inputError);
  // A computer that takes files offers the `+`; its files go up as soon as they are picked (Doop 08).
  const takesFiles = usePhone((s) => s.takesFiles);
  const { files, notice: fileNotice } = useBoxFiles(REPLY_BAR);
  const filesReady = files.every((file) => file.state === "ready");
  // A computer that answers from the phone takes a reply of several lines, as long as one phone message holds.
  const lines = usePhone(takesLines);
  const agentKey = usePhone((s) => s.detail?.key ?? null);
  // Replies sent while the agent works wait over the bar, and ■ stops its turn, on a computer that holds them (PRD desk-queue D-11).
  const queues = usePhone((s) => s.queues);
  const queue = usePhone((s) => s.detail?.queue ?? null);
  // Words left in the terminal's input: the strip over the reply, as over the desktop's box; `터미널에서 고치기` opens the terminal.
  const leftover = usePhone((s) => s.detail?.leftover ?? null);
  // The words go after what is written, unsent; a reply to the terminal is typed.
  const dictation = usePhoneDictation(keys || agentKey === null ? null : `phone:reply:${agentKey.device_id}|${agentKey.pane_id}`, () => (agentKey ? usePhone.getState().replyDrafts[keyTag(agentKey)]?.text ?? "" : ""), setText);
  const reply = about ? replyAbout(about.name, text) : answers ? sessionAnswer(answers.text, t("desk.asks.answered"), text) : text;
  const tooLong = useMemo(() => (agentKey ? replyProblem(reply, lines, agentKey, files.length) === "too_long" : false), [reply, lines, agentKey, files.length]);
  // Words for the conversation wait their turn there themselves (`sendMessage`); a reply typed over the terminal waits in the field.
  const sent = usePhone((s) => s.sent);
  const place = agentKey ? agentPlace(agentKey) : null;
  const waits = useMemo(() => drawnSent(sent, place, true), [sent, place]);
  // A pane with no conversation, such as a connected device's, has nowhere to stand them: a reply over its View is typed too.
  const typed = usePhone((s) => s.detail?.conversation === "none") || keys;
  const full = !typed && place !== null && sentFull(sent, place);
  // Words said in the conversation wait for the link on this phone (`later.ts`); files, and a reply about a View or to the terminal, do not.
  const keeps = !typed && !about;
  const blocked = ended || (offline && (!keeps || files.length > 0)) || (typed ? pending !== null : full);
  // Why words that were sent came back stands with them, whichever screen was open when they did.
  const unsent = usePhone((s) => (s.detail ? s.replyDrafts[keyTag(s.detail.key)]?.unsent : undefined));
  const shown = tooLong ? inputFailure("too_long", lines) : full && text.trim() ? inputFailure("kept_full") : (failed ?? (unsent && standsWithBox(unsent, text, files) ? inputFailure(unsent, lines) : null));
  // Ctrl, Alt or ⇧ held on the keys over the terminal: the next character goes with them, never into the words (`HeldKeyField`).
  const chords = usePhone((s) => s.terminalChords);
  const holding = useTerminalKeys((s) => s.held.length > 0);
  return (
    <BoxFoot className={keys ? "pt-xs" : undefined}>
      {keys ? <QuickKeys disabled={disabled} /> : null}
      <div className={cn("pb-md", keys && "mt-sm")}>
        <PhoneQueueGroup queue={queue} sent={waits} working={working} disabled={disabled} />
        {leftover ? (
          <div className="mb-xs">
            <LeftoverStrip leftover={leftover} touch disabled={disabled || pending !== null} onSend={() => sendLeftover(leftover.text)} onTerminal={keys ? undefined : onTerminal} />
          </div>
        ) : null}
        {answers ? <div className="pb-sm"><AnswerBand line={answers.text} size="phone" onRemove={() => onAnswers(null)} /></div> : null}
        {takesFiles ? (
          <>
            <ComposerFiles files={files} onRemove={takeOff} onRetry={retryFile} />
            <FileNoticeLine notice={fileNotice} />
          </>
        ) : null}
        <div className="relative min-w-0">
        {dictation?.session ? <DictationBox dictation={dictation} /> : <Composer
          value={text}
          onChange={(value) => {
            dictation?.typed();
            setText(value);
          }}
          onSubmit={() => (typed ? sendReply(reply) : sendMessage(reply))}
          lines={lines}
          placeholder={
            answers ? t("desk.asks.write") : about && offline ? t("mobile.look.replyOffline") : about ? t(about.kind === "page" || about.kind === "html" ? "mobile.look.replyAboutPage" : "mobile.look.replyAboutFile") : keys ? t("mobile.replyToTerminal") : ask?.kind === "question" ? t("mobile.ask.replyInstead") : t("mobile.replyPlaceholder")
          }
          disabled={ended}
          away={offline}
          keeps={keeps}
          over={keys && chords ? { shown: holding && !ended, field: (look) => <HeldKeyField className={look} off={ended} /> } : undefined}
          lead={takesFiles ? <AttachButton disabled={disabled} onPick={() => pickInto(REPLY_BAR)} /> : undefined}
          trail={dictation && !ended ? <DictateButton dictation={dictation} /> : undefined}
          sendDisabled={blocked || (text.trim().length === 0 && files.length === 0) || !filesReady || tooLong}
          input={{
            "aria-label": t("mobile.reply"),
            "aria-invalid": tooLong || undefined,
            "data-phone-reply": "true",
          }}
          send={{ "data-phone-send": "true" }}
          onStop={queues && working && !ask ? () => sendInterrupt() : undefined}
          stopping={stopWaits || pending?.kind === "interrupt"}
        />}
        </div>
      </div>
      {shown ? (
        <p role="alert" className="-mt-sm break-keep pb-md text-body text-destructive" data-phone-input-error="true">
          {noticeText(t, shown)}
        </p>
      ) : <DictationLine dictation={dictation} className="-mt-sm pb-md" />}
    </BoxFoot>
  );
}
