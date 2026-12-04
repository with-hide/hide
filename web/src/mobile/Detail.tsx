import { OfflineText } from "./OfflineText";
// One agent's detail on the phone (PRD mobile-companion B24-B28, D-18): the
// row's head; the agent's conversation from its own transcript, the
// operator's messages as ❯ blocks and the agent's Markdown at full width, with
// older messages a pull to the top away; or the pane's recent rows read-only
// in the terminal's colours, wrapped at the phone's width because the pane is
// as wide as the desktop (a box-drawn rule is clipped to one line instead).
// Conversation | Terminal switches between them while the pane has a conversation; a
// pane without one shows its terminal alone. The quick keys and one-line
// reply are on every detail, whatever its group.

import { pullLabel } from "../codeHost";
import { AnsiUp } from "ansi_up";
import { CircleAlertIcon, ImageIcon, MoonIcon, PinIcon, PinOffIcon } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type UIEvent } from "react";
import { Elapsed, useElapsed } from "../components/elapsed";
import { useInterfaceTranslation } from "../i18n/translator";
import { Button } from "../components/ui/button";
import { Tabs, TabsList, TabsTrigger } from "../components/ui/tabs";
import { wakeFailureReason, wakingLine } from "../sleep";
import type { AgentSleep } from "../snapshot";
import { AgentLead, PhoneChip, PhoneHumanTurn, PlaceParts } from "./parts";
import { DetailChildrenChip } from "./ListRows";
import { Composer, PageHead, StatusStrip } from "./layout";
import { lineParts } from "../agentRow";
import { statusText } from "../agentStatus";
import { closeDetail, closeLook, loadMore, loadOlder, onReplyResult, openDetail, openPrPage, sendChoice, sendInterrupt, sendKey, sendLeftover, sendReply, setSessionPinned, setTab, wakeAgent } from "./connection";
import { PhoneQueueGroup } from "./QueueGroup";
import { LeftoverStrip } from "../components/desk/leftover-strip";
import { LookViewer, LooksList, useKindWord } from "./Looks";
import { AskCardView, AskStrip } from "./AskCard";
import { PhoneConversationRow, phoneLines } from "./messages";
import { carryKeys, conversationPhase, conversationRows, conversationTurns } from "../components/conversation/rows";
import { WorkingLine } from "../components/desk/working-line";
import { AttachButton, ComposerFiles, FileNoticeLine } from "./Attachments";
import { attachPicked, pickFiles } from "./pickFiles";
import { shownFiles } from "./sentReplies";
import { removeFile, retryFile } from "./uploads";
import {
  MAX_MESSAGES,
  agentWorking,
  askIdentity,
  listedAgents,
  messageCount,
  QUICK_KEYS,
  boxDrawingRow,
  inputFailure,
  noticeText,
  rowsProblem,
  AGENT_UNLISTED,
  type Conversation,
  type ConversationMessage,
  type PhoneAsk,
  type Running,
  sleepTarget,
  replyAbout,
  replyProblem,
  type AgentKey,
  type DetailTab,
  type LookKind,
  type PhoneAgent,
  agentSince,
} from "./protocol";
import { agentOf, openMission, usePhone } from "./store";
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

/** A detail tab: drawn a control tall, pressed a touch target tall through the band its `after` adds above and below. */
const TAB = "relative h-(--size-control) px-sm text-body after:absolute after:inset-x-0 after:-inset-y-sm after:content-['']";

export function Detail({ onBack }: { onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  // Whether a reply is being written: the ask folds to one line above it then (Doop 06).
  const [composing, setComposing] = useState(false);
  const detail = usePhone((s) => s.detail);
  const groups = usePhone((s) => s.groups);
  const connected = usePhone((s) => s.connected);
  const unreachable = usePhone((s) => s.unreachable);
  const agent = agentOf(groups, detail?.key ?? null);
  const rows = detail?.rows ?? null;
  const conversation = detail?.conversation ?? null;
  // The shell under a sleeping agent is not who the operator was talking to: its state stands in the terminal's place, nothing can
  // be sent and its conversation is not offered; the Views it opened stay open on the computer, so 볼 것 still reads them.
  const sleep = agent?.sleep ?? null;
  const hasConversation = conversation !== null && conversation !== "none" && !sleep;
  const hasLooks = (detail?.looks?.rows.length ?? 0) > 0;
  const unseen = detail?.looks?.rows.filter((row) => row.unseen).length ?? 0;
  const tab = detail ? shownTab(detail, hasConversation) : "conversation";
  const viewing = tab === "looks" ? (detail?.look ?? null) : null;
  const showsConversation = tab === "conversation" && conversation !== "none";
  // A pane that left the list is gone for the reply bar too (B28).
  const gone = rows?.state === "gone" || (groups !== null && !agent);
  // The terminal says what became of the terminal; over the conversation, 볼 것 and a View, a gone agent is one no longer in the
  // list, said quietly, since the Views it opened can still be read (B28).
  const onTerminal = tab !== "looks" && !showsConversation;
  const rowsNote = onTerminal && rows ? rowsProblem(rows.state) : null;
  const unlisted = gone && !onTerminal;
  const note = rowsNote ?? (unlisted ? AGENT_UNLISTED : gone && !rows ? rowsProblem("gone") : null);
  const offline = unreachable && !connected;
  return (
    <main className="flex h-full flex-col" data-phone-detail={detail ? `${detail.key.device_id}|${detail.key.pane_id}` : ""}>
      {viewing ? (
        <ViewingHead row={viewing.row} opener={agent?.title ?? ""} />
      ) : (
        <PageHead
          back={{ label: t("mobile.list"), onClick: onBack, tag: "true" }}
          lead={agent ? <AgentLead agent={agent} /> : null}
          title={agent?.title ?? ""}
          line={agent ? <PlaceParts agent={agent} alone /> : null}
          titleEnd={detail ? <>{agent ? <PinToggle agent={agent} /> : null}<DetailLinks agentKey={detail.key} /></> : null}
          lineEnd={(hasConversation || hasLooks) && detail ? (
            // Compact segments on the place's line, each pressable a touch target tall past its drawn edge, so the head keeps two lines.
            <Tabs value={tab} onValueChange={(value) => setTab(value as DetailTab)} className="shrink-0">
              <TabsList>
                {hasConversation ? (
                  <TabsTrigger value="conversation" className={TAB} data-phone-view="conversation">
                    {t("mobile.tab.conversation")}
                  </TabsTrigger>
                ) : null}
                <TabsTrigger value="terminal" className={TAB} data-phone-view="terminal">
                  {t("mobile.tab.terminal")}
                </TabsTrigger>
                {hasLooks ? (
                  <TabsTrigger value="looks" className={cn(TAB, "gap-xs")} data-phone-view="looks">
                    {t("mobile.tab.looks")}
                    {unseen > 0 ? (
                      <span className="inline-flex h-(--size-badge-height) min-w-(--size-badge-height) items-center justify-center rounded-full bg-warning px-xs font-mono text-micro text-status-foreground" data-phone-looks-unseen={unseen}>
                        {unseen}
                      </span>
                    ) : null}
                  </TabsTrigger>
                ) : null}
              </TabsList>
            </Tabs>
          ) : null}
        >
          {agent ? <PhoneHumanTurn agent={agent} inset="mt-sm" /> : null}
        </PageHead>
      )}
      {agent && !viewing && !sleep ? <AgentStrip key={`${agent.device_id}|${agent.pane_id}`} agent={agent} /> : null}
      {offline ? (
        <div role="status" className="shrink-0 bg-secondary px-lg py-sm text-subhead text-subtle-foreground" data-phone-unreachable="true">
          <OfflineText />
        </div>
      ) : null}
      {note ? (
        <p
          role="status"
          className={cn("shrink-0 px-lg py-sm text-subhead", unlisted ? "text-muted-foreground" : "text-warning")}
          data-phone-rows-state={rowsNote ? rows?.state : "gone"}
          data-phone-agent-unlisted={unlisted ? "true" : undefined}
        >
          {noticeText(t, note)}
        </p>
      ) : null}
      {sleep && detail && tab !== "looks" ? (
        <SleepState sleep={sleep} agentKey={detail.key} />
      ) : tab === "looks" && detail ? (
        // The last list and the last content stay under the unreachable line, dimmed (B45).
        <div className={`flex min-h-0 flex-1 flex-col ${offline ? "opacity-(--opacity-dimmed)" : ""}`} aria-busy={offline}>
          {viewing ? <LookViewer row={viewing.row} content={viewing.content} refreshing={viewing.refreshing} /> : <LooksList looks={detail.looks} />}
        </div>
      ) : !showsConversation ? (
        <Scrollback text={rows?.text ?? ""} more={rows?.more ?? false} lines={rows?.lines ?? 0} loading={!rows} alternateScreen={rows?.alternateScreen ?? false} conversation={hasConversation} />
      ) : conversation ? (
        <ConversationLog conversation={conversation} agent={agent ?? null} ask={composing ? null : (detail?.ask ?? null)} running={detail?.running ?? null} disabled={gone || !connected || sleep !== null} />
      ) : (
        <div className="min-h-0 flex-1 bg-background px-lg py-md">
          <p className="text-body text-muted-foreground">{t("mobile.loading")}</p>
        </div>
      )}
      <ReplyBar
        disabled={gone || !connected || sleep !== null}
        about={viewing ? { name: viewing.row.name, kind: viewing.row.kind } : null}
        keys={!showsConversation && tab !== "looks"}
        ask={showsConversation ? (detail?.ask ?? null) : null}
        working={agent ? agentWorking(agent) : false}
        onComposing={setComposing}
        onTerminal={() => setTab("terminal")}
      />
    </main>
  );
}

/**
 * The missions and pull requests this agent belongs to, one chip each at the right of its title, where the desktop pane header
 * draws them after the title: the desktop's mission face (its mark, `!` for the operator's turn, `k/n`) and a pull request's state
 * mark and `#number`; the chip's name says the mission's title and a worker's step. A chip closes the detail and opens that page
 * on its tab, whose back goes to that tab's list. Nothing at all, not even its room, when the agent belongs to nothing.
 */
/**
 * 고정 or 고정 해제 on a root session (with-hide/hide#3587), only for a
 * computer that takes it: a pinned session stands first in the list, in pin
 * order, as it does under its project on the desktop.
 */
function PinToggle({ agent }: { agent: PhoneAgent }) {
  const { t } = useInterfaceTranslation();
  const pins = usePhone((s) => s.pins);
  if (!pins || agent.root_pane_id !== agent.pane_id) return null;
  const pinned = agent.pinned_at_unix_ms != null;
  const Icon = pinned ? PinOffIcon : PinIcon;
  return (
    <Button
      variant="ghost"
      size="icon"
      className="-my-sm shrink-0"
      aria-label={t(pinned ? "workspace.menu.unpin" : "workspace.menu.pin")}
      aria-pressed={pinned}
      data-phone-pin={pinned ? "pinned" : "unpinned"}
      onClick={() => setSessionPinned(agent, !pinned)}
    >
      <Icon aria-hidden="true" className="size-(--size-icon-sm)" />
    </Button>
  );
}

function DetailLinks({ agentKey }: { agentKey: AgentKey }) {
  const { t } = useInterfaceTranslation();
  const missions = usePhone((s) => s.missions);
  const prs = usePhone((s) => s.prs?.items ?? null);
  const links = useMemo(() => agentLinks(agentKey, missions, prs), [agentKey, missions, prs]);
  if (links.missions.length === 0 && links.prs.length === 0) return null;
  // Each chip sits inside a press area of a touch target's height, so a row of them stays light.
  const chip = "-my-sm h-auto min-h-(--size-touch-target) max-w-full px-none py-none font-normal hover:bg-transparent";
  return (
    <div className="flex min-w-0 flex-wrap justify-end gap-x-sm" data-phone-detail-links="true">
      {links.missions.map(({ mission, node, turn }) => {
        const { done, total } = progress(mission);
        return (
          <Button key={mission.id} variant="ghost" className={chip} data-phone-detail-mission={mission.id}
            aria-label={[t("mobile.tab.missions"), mission.title, node?.title, `${done}/${total}`].filter(Boolean).join(" · ")} onClick={() => { closeDetail(); openMission(mission.id); }}>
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
            aria-label={`${pullLabel(pr)} ${pr.title}`} onClick={() => { closeDetail(); openPrPage(pr.key); }}>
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

/** The head of a View on screen (Doop 11): back to 볼 것, its name, then its kind, the agent that opened it and how long ago (B13). */
function ViewingHead({ row, opener }: { row: { name: string; kind: LookKind; at: number }; opener: string }) {
  const { t } = useInterfaceTranslation();
  const word = useKindWord()(row.kind);
  return (
    <PageHead
      back={{ label: t("mobile.tab.looks"), onClick: closeLook, tag: "looks" }}
      title={<span className="break-all">{row.name}</span>}
      line={
        <>
          {row.kind === "image" ? <ImageIcon aria-hidden="true" className="size-(--size-icon) shrink-0" /> : null}
          <span>{word}</span>
          {opener ? (
            <>
              <span aria-hidden="true">·</span>
              <span className="sr-only">{t("mobile.look.openedBy", { name: opener })}</span>
              <span aria-hidden="true" className="min-w-0 break-keep wrap-anywhere" data-phone-viewing-opener="true">{opener}</span>
            </>
          ) : null}
          <span aria-hidden="true">·</span>
          <Elapsed since={row.at} className="font-mono" />
        </>
      }
      data-phone-viewing={row.name}
    />
  );
}

/** Where the agent stands, under the head (Doop 02, 09, 10): the state's word in its mark's colour, the row's line and how long ago it changed. */
function AgentStrip({ agent }: { agent: PhoneAgent }) {
  const { t } = useInterfaceTranslation();
  // The word that leads the row's line (`작업 중`, `자식 2개 기다림`) is the strip's word, so it is said once.
  const parts = agent.line ? lineParts(t, agent.wait === "children" && agent.wait_count === undefined ? { ...agent, wait_count: agent.descendants_working } : agent, agent.line) : null;
  const line = parts ? [parts.text, parts.tail].filter(Boolean).join(" · ") || null : null;
  // An agent asking the operator reads as their turn, not as the core's idle.
  const word = parts?.lead ?? (agent.mark === "turn" ? t("agents.mark.turn") : statusText(t, agent.status_code));
  // The children chip leads the strip, as it leads the desktop pane header's turn row.
  return <StatusStrip lead={<DetailChildrenChip agent={agent} />} word={word} tone={STRIP_TONE[agent.mark] ?? "text-muted-foreground"} line={line} since={agentSince(agent)} />;
}

/** The strip's word takes the colour of the row's mark. */
const STRIP_TONE: Partial<Record<PhoneAgent["mark"], string>> = {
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
function SleepState({ sleep, agentKey }: { sleep: AgentSleep; agentKey: AgentKey }) {
  const { t } = useInterfaceTranslation();
  const connected = usePhone((s) => s.connected);
  const action = usePhone((s) => s.sleepAction);
  const mine = action?.sleepId === sleepTarget(agentKey) ? action : null;
  const blocked = !connected || !!mine?.requestId;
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
 * over the reply bar); a reader scrolled up stays where they were. When older
 * lines arrive on top (`top` changes), keeps the line they were on where it
 * was (B24, B25). A scroll near the top calls `onTop`.
 */
function usePinnedScroll(content: unknown, top: number, onTop: () => void) {
  const scroller = useRef<HTMLDivElement>(null);
  const pinned = useRef(true);
  const heightBefore = useRef(0);
  const topBefore = useRef(top);
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element) return;
    if (pinned.current) element.scrollTop = element.scrollHeight;
    else if (top !== topBefore.current) element.scrollTop += element.scrollHeight - heightBefore.current;
    heightBefore.current = element.scrollHeight;
    topBefore.current = top;
  }, [content, top]);
  useEffect(() => {
    const element = scroller.current;
    if (!element || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => {
      if (pinned.current) element.scrollTop = element.scrollHeight;
      heightBefore.current = element.scrollHeight;
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  const onScroll = (event: UIEvent<HTMLDivElement>) => {
    const element = event.currentTarget;
    pinned.current = element.scrollHeight - element.scrollTop - element.clientHeight < PULL_EDGE;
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
          <Button variant="text" size="inline" className="mb-sm min-h-(--size-touch-target) w-full whitespace-normal break-keep wrap-anywhere text-left text-body text-muted-foreground" data-phone-screen-history onClick={() => setTab("conversation")}>
            {t("mobile.screenHistory")}
          </Button>
        ) : <p className="pb-sm break-keep wrap-anywhere text-body text-muted-foreground" data-phone-screen-history>{t("mobile.screenHistory")}</p>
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

function ConversationLog({ conversation, agent, ask, running, disabled }: { conversation: Conversation; agent: PhoneAgent | null; ask: PhoneAsk | null; running: Running | null; disabled: boolean }) {
  const { t } = useInterfaceTranslation();
  const { before } = conversation;
  const groups = usePhone((s) => s.groups);
  const agents = useMemo(() => (groups ? listedAgents(groups) : []), [groups]);
  const { lines, at, keys } = useMemo(() => phoneLines(conversation, agents), [conversation, agents]);
  const turns = useMemo(() => conversationTurns(lines), [lines]);
  // The one working decision the desktop reads too: the row's own, from a computer that sends it.
  const working = agent ? agentWorking(agent) : false;
  const commandSince = working && running?.kind === "command" ? running.since_ms : null;
  // While it works, the owl says what the turn does now (Doop 02, 09), timed as the desktop's line is: from the turn's one
  // start. A Mac that predates the turn times it as it did, from its command's start or the last word or change. An
  // unknown running line draws no owl, since a command may run among the calls the computer did not keep.
  const footed = working && running?.kind !== "unknown";
  const lastAt = lines.findLast((line) => line.kind === "agent")?.atMs ?? 0;
  const since = !footed ? null : agent?.turn ? (agent.turn.started_at_unix_ms ?? null) : (commandSince ?? (Math.max(lastAt, agent?.changed_at_unix_ms ?? 0) || null));
  const phase = commandSince !== null ? "other" : conversationPhase(turns.at(-1));
  const [open, setOpen] = useState<ReadonlySet<string>>(() => new Set());
  // A row keeps the key it was drawn with while one of its keys still names it (`carryKeys`), as the desktop's thread keeps
  // it, so an older page that extends a run at its start does not draw that run anew; only the last drawing's keys are kept.
  const drawnKeys = useRef<ReadonlySet<string>>(new Set());
  const rows = useMemo(() => carryKeys(conversationRows(turns, { working, open, handed: false, foot: footed || ask !== null }), drawnKeys.current), [turns, working, open, footed, ask]);
  useLayoutEffect(() => {
    drawnKeys.current = new Set(rows.map((row) => row.key));
  }, [rows]);
  const key = usePhone((s) => s.detail?.key ?? null);
  const answered = usePhone((s) => (key && ask ? s.answers[askIdentity(key, ask)] : undefined)) ?? null;
  // The working line, the ask and its answer are content too: one that appears or grows with no new word, such as a refusal
  // under the card, still pulls a reader at the bottom down to it.
  const content = useMemo(() => ({ rows, ask, answered }), [rows, ask, answered]);
  const first = conversation.updates[0]?.id ?? conversation.messages[0]?.id ?? 0;
  const { scroller, onScroll } = usePinnedScroll(content, first, loadOlder);
  const sent = usePhone((s) => s.sent);
  // The operator's messages that attached files: the files over the bubble, with this phone's thumbnails where it sent them (Doop 09).
  // A message of images alone that this phone did not send, or whose photos it no longer holds, draws nothing.
  const files = (message: ConversationMessage) => {
    const attached = key && message.who === "you" ? shownFiles(sent, key, message) : null;
    if (attached && attached.files.length > 0) return { message: { ...message, text: attached.words }, files: attached.files };
    return message.who === "you" && message.text.trim().length === 0 ? null : { message };
  };
  const onSession = (name: string) => {
    const target = keys.get(name);
    return target ? () => openDetail(target) : null;
  };
  const toggle = (id: string) => setOpen((now) => {
    const next = new Set(now);
    if (!next.delete(id)) next.add(id);
    return next;
  });
  const count = messageCount(conversation);
  const capped = before !== null && count >= MAX_MESSAGES;
  const foot = (
    <>
      {footed ? <WorkingLine phase={phase} since={since} /> : null}
      {ask ? <AskCard ask={ask} disabled={disabled} /> : null}
    </>
  );
  return (
    <div ref={scroller} className="min-h-0 flex-1 overflow-auto overscroll-contain bg-background px-lg py-md" data-phone-conversation={count} onScroll={onScroll}>
      {before !== null ? (
        <p className="pb-md text-center text-body text-muted-foreground" data-phone-older={capped ? "capped" : "more"}>
          {capped ? t("mobile.messageLimit", { limit: MAX_MESSAGES }) : t("mobile.pullOlder")}
        </p>
      ) : null}
      {lines.length === 0 ? <p className="text-body text-muted-foreground">{t("mobile.noConversation")}</p> : null}
      <ol aria-label={t("mobile.tab.conversation")} className="flex flex-col">
        {rows.map((row, index) => (
          <PhoneConversationRow key={row.key} row={row} timed={row.kind === "text" && rows[index + 1]?.turn !== row.turn} at={at} open={open} onToggle={toggle} onSession={onSession} files={files} foot={foot} />
        ))}
      </ol>
    </div>
  );
}

/** The card on the phone: the choice marked here is kept for its turn, and 답하기 sends it to the computer (`sendChoice`). */
export function AskCard({ ask, disabled }: { ask: PhoneAsk; disabled: boolean }) {
  const { t } = useInterfaceTranslation();
  const key = usePhone((s) => s.detail?.key ?? null);
  const identity = key ? askIdentity(key, ask) : null;
  const answered = usePhone((s) => (identity ? s.answers[identity] : undefined)) ?? null;
  const [marked, setMarked] = useState<{ identity: string; id: string } | null>(null);
  const waited = useElapsed(ask.since_ms);
  // The answer sent for this ask stands for the mark too, so a card drawn again (the strip unfolded, the detail opened again)
  // still shows what was sent.
  return (
    <AskCardView
      ask={ask}
      disabled={disabled}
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
 * about, while the field says only `이 페이지에 대해 답장` or `이 파일에 대해 답장` (Doop 11, 12), which no long name cuts. `keys` is
 * true on the terminal alone (Doop 05), where the operator sees what a key does; the conversation answers an ask with its card, and
 * 볼 것 with words. Files go up the same way from the conversation and from a View, on a computer that takes them.
 */
function ReplyBar({ disabled, about, keys, ask, working, onComposing, onTerminal }: { disabled: boolean; about: { name: string; kind: LookKind } | null; keys: boolean; ask: PhoneAsk | null; working: boolean; onComposing: (composing: boolean) => void; onTerminal: () => void }) {
  const { t } = useInterfaceTranslation();
  const [text, setText] = useState("");
  const [composing, setComposingHere] = useState(false);
  const setComposing = (next: boolean) => {
    setComposingHere(next);
    onComposing(next);
  };
  const pending = usePhone((s) => s.pendingInput);
  const error = usePhone((s) => s.inputError);
  // A computer that takes files offers the `+`; its files go up as soon as they are picked (Doop 08).
  const takesFiles = usePhone((s) => s.takesFiles);
  const files = usePhone((s) => s.files);
  const fileNotice = usePhone((s) => s.fileNotice);
  const filesReady = files.every((file) => file.state === "ready");
  // A computer that answers from the phone takes a reply of several lines, as long as one phone message holds.
  const lines = usePhone((s) => s.answer);
  const agentKey = usePhone((s) => s.detail?.key ?? null);
  // Replies sent while the agent works wait over the bar, and ■ stops its turn, on a computer that holds them (PRD desk-queue D-11).
  const queues = usePhone((s) => s.queues);
  const queue = usePhone((s) => s.detail?.queue ?? null);
  // Words left in the terminal's input: the strip over the reply, as over the desktop's box; `터미널에서 고치기` opens the terminal.
  const leftover = usePhone((s) => s.detail?.leftover ?? null);
  useEffect(
    () =>
      onReplyResult((ok) => {
        if (ok) setText("");
      }),
    [],
  );
  const reply = about ? replyAbout(about.name, text) : text;
  const tooLong = useMemo(() => (agentKey ? replyProblem(reply, lines, agentKey, files.length) === "too_long" : false), [reply, lines, agentKey, files.length]);
  const blocked = disabled || pending !== null;
  const shown = tooLong ? inputFailure("too_long", lines) : error;
  return (
    <footer className="phone-safe-bottom shrink-0 border-t border-border bg-background px-lg pt-xs">
      {ask && composing ? <div className="-mx-lg -mt-xs mb-xs"><AskStrip ask={ask} /></div> : null}
      {keys ? (
      <div className="grid grid-cols-5 gap-sm" role="group" aria-label={t("mobile.quickKeys")}>
        {QUICK_KEYS.map((quick) => (
          <Button
            key={quick.key}
            variant="secondary"
            aria-label={t(quick.name)}
            disabled={blocked}
            data-phone-key={quick.key}
            className="h-(--size-touch-target) min-w-0 rounded-md px-xs font-mono text-body"
            onClick={() => sendKey(quick.key)}
          >
            {quick.label}
          </Button>
        ))}
      </div>
      ) : null}
      <div className={`${keys ? "mt-sm" : "mt-xs"} pb-md`}>
        {queue ? <PhoneQueueGroup queue={queue} working={working} disabled={disabled} /> : null}
        {leftover ? (
          <div className="mb-xs">
            <LeftoverStrip leftover={leftover} touch disabled={blocked} onSend={() => sendLeftover(leftover.text)} onTerminal={keys ? undefined : onTerminal} />
          </div>
        ) : null}
        {takesFiles ? (
          <>
            <ComposerFiles files={files} onRemove={removeFile} onRetry={retryFile} />
            <FileNoticeLine notice={fileNotice} />
          </>
        ) : null}
        <Composer
          value={text}
          onChange={setText}
          onSubmit={() => sendReply(reply)}
          lines={lines}
          placeholder={
            about ? t(about.kind === "page" || about.kind === "html" ? "mobile.look.replyAboutPage" : "mobile.look.replyAboutFile") : keys ? t("mobile.replyToTerminal") : ask?.kind === "question" ? t("mobile.ask.replyInstead") : t("mobile.replyPlaceholder")
          }
          disabled={disabled}
          lead={takesFiles ? <AttachButton disabled={disabled} onPick={() => void pickFiles().then(attachPicked)} /> : undefined}
          sendDisabled={blocked || (text.trim().length === 0 && files.length === 0) || !filesReady || tooLong}
          input={{
            "aria-label": t("mobile.reply"),
            "aria-invalid": tooLong || undefined,
            "data-phone-reply": "true",
            onFocus: () => setComposing(true),
            onBlur: () => setComposing(false),
          }}
          send={{ "data-phone-send": "true" }}
          onStop={queues && working && !ask ? () => sendInterrupt() : undefined}
        />
      </div>
      {shown ? (
        <p role="alert" className="-mt-sm pb-md text-body text-destructive" data-phone-input-error="true">
          {noticeText(t, shown)}
        </p>
      ) : null}
    </footer>
  );
}
