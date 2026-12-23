import { useState, type ReactNode } from "react";
import type { Actions } from "../../actions";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { answerView, reasonKey, useMissionAnswer, type AnswerView } from "../../missionAnswer";
import { awaitsOperator, missionNumber, missionPullCard, missionPulls, nodeRepo, pullKey, turnItems, type TurnItem } from "../../missions";
import { repoName } from "../../missionRepos";
import { useWorkerEscalation } from "../../missionWorkers";
import { MissionTurnItem } from "../../MissionTurn";
import { PR_LOOK } from "../../prMark";
import { machineName } from "../../screenMachine";
import type { DeskItem, LinkedView, Mission, MissionNode, MissionNodePr } from "../../snapshot";
import { useShellStore } from "../../store";
import { answerLineSent, pendingAnswer, threadMissions, threadMissionView, type ThreadMissionView } from "../../threadMission";
import { useUiStore } from "../../ui";
import { MissionMergeCard } from "../conversation/mission-merge-card";
import { MissionAnswerLine, type MissionAnswerLook } from "../conversation/mission-answer-line";
import { MissionTakeOver } from "../../MissionTakeOver";
import { DecisionViews } from "../../MissionDecision";
import { Elapsed } from "../elapsed";
import { KindIcon } from "../kind-mark";
import { MissionPrMark } from "../mission-pr";
import { MissionPutAway } from "../mission-put-away";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "../ui/dropdown-menu";
import { MissionAnswerInput } from "../mission-answer-input";
import { RowButton } from "../ui/row-button";

// A Hide Bot thread's mission, in the thread (with-hide/hide issue 3802, the
// approved drawing ① ②): what the mission asks, over the thread's box, its
// decision's choices as rows with the recommended one marked, a press the
// operator's own answer to the mission, a field to answer it
// in words (the box's words always go to the bot, operator 2026-12-09), and
// every other thing it asks as the map's 내 차례 row; the answer, a line of the
// conversation the core writes where it was given (mission-149), whose state
// and presses this reads; and the mission's end, a card with its count, what it
// left waiting and the way to its report and pull requests.

/**
 * What the thread draws of its missions, from its row (`asking_missions`, the core's one choice of what asks, and
 * `missions`, every one its line records), the window's mission records and the conversation it holds (`items`):
 * `ask`, the card over its box for the mission in its slot; `foot`, each finished mission's completion card, oldest
 * first, then an answer to the slot's mission that the conversation does not hold yet (a press, shown as sending at
 * once until the core's item for it comes, `pendingAnswer`); and `missionAnswer`, where each answer line of the
 * conversation stands and where its press goes. A press shows as sent until the core's own answer stands for it
 * (`usePressedAnswer`), as the mission's banner does, and only on the mission it was made on.
 */
export function useThreadMission(thread: number, asking: readonly string[], recorded: readonly string[], items: readonly DeskItem[], actions: Actions): { ask: ReactNode; foot: ReactNode; missionAnswer: (item: MissionAnswerItem) => MissionAnswerLook | null } {
  const { t } = useInterfaceTranslation();
  const kept = useShellStore((s) => (s.rest?.missions?.failed ? null : s.rest?.missions?.items));
  const { slot: mission, ended } = threadMissions(thread, asking, recorded, kept);
  const device = useShellStore((s) => (mission?.stale ? machineName(s.rest?.navigator?.devices, mission.device_id, t) : null));
  const escalationOf = useWorkerEscalation();
  const { view, send } = useMissionAnswer(mission, device, actions);
  // Old pane answers can still be resent from history without giving that pane the thread's question card.
  const [retryId, setRetryId] = useState<string | null>(null);
  const retry = kept?.find((one) => one.id === retryId) ?? null;
  const retryAnswer = useMissionAnswer(retry, null, actions);
  // A press on an answer's line opens the mission's map at the question's node, the history of what it asked and
  // what the operator answered, or the map itself for a question about no node.
  const openAt = (id: string, node: string | null) => {
    useUiStore.getState().setMissionPick(node === null ? null : { mission: id, node });
    actions.openMission(id);
  };
  const lookOf = (one: Mission, key: number, node: string | null): MissionAnswerLook => {
    const shown = one === mission ? view : one === retry ? retryAnswer.view : answerView(one, null, null);
    const sent = answerLineSent(key, shown);
    const retryWith = (action: { resend: true } | { now: true }) => {
      if (!sent) return;
      setRetryId(one.id);
      retryAnswer.send(action, sent.text, one);
    };
    return {
      sent,
      failure: sent?.line && shown.refused && shown.reason ? t(reasonKey(shown.reason)) : null,
      unreachable: shown.unreachable,
      onOpen: () => openAt(one.id, node),
      onResend: () => retryWith({ resend: true }),
      onNow: () => retryWith({ now: true }),
    };
  };
  const missionAnswer = (item: MissionAnswerItem): MissionAnswerLook | null => {
    const one = kept?.find((candidate) => candidate.id === item.mission);
    return one ? lookOf(one, item.key, item.node ?? null) : null;
  };
  if (!mission && ended.length === 0) return { ask: null, foot: null, missionAnswer };
  const shown = mission ? threadMissionView(mission, view, turnItems(mission, escalationOf)) : null;
  const open = (id: string) => actions.openMission(id);
  // A mission the operator put away asks nothing here until something newer does: the core leaves it out of `asking`, and its map keeps the ask to answer.
  const ask = mission && shown && asking.includes(mission.id) && (shown.decision || shown.others.length > 0) ? (
    // A new question is a new card: nothing written for the one before carries over to it (B26).
    <ThreadMissionAsk
      key={`${mission.id}:${view.key}`}
      mission={mission}
      thread={thread}
      decision={shown.decision}
      others={shown.others}
      device={device}
      actions={actions}
      onSend={send}
      onOpen={() => open(mission.id)}
    />
  ) : null;
  // A pull request opens in its own repository's project, by the address the core carries for it: two repositories' #12 are two cards (PRD mission-multi-repo D-18, review S2).
  const openPull = (one: Mission, node: MissionNode, pr: MissionNodePr) => {
    const card = missionPullCard(one, node, pr);
    if (card && "url" in card) actions.openSessionPullRequest(card.url, "here");
    else if (card) actions.openPrCard(card.number.workspace_id, card.number.number);
  };
  const pending = mission ? pendingAnswer(view, items, mission.id) : null;
  const foot = ended.length > 0 || pending ? (
    <div className="mx-auto flex w-full max-w-(--size-editor-measure) min-w-0 flex-col gap-sm pb-sm" data-thread-mission-foot={ended.map((one) => one.id).join(" ")}>
      {ended.map((one) => {
        const over = (one === mission && shown ? shown : threadMissionView(one, answerView(one, null, null), [])).ended;
        return over ? <div key={one.id} className="px-lg"><ThreadMissionEnd mission={one} ended={over} onReport={() => actions.openMission(one.id)} onPull={(node, pr) => openPull(one, node, pr)} /></div> : null;
      })}
      {pending && mission ? (
        <div className="px-lg py-xs" data-thread-mission-pending={mission.id}>
          <MissionAnswerLine answer={{ mission: mission.id, question: mission.decision ?? "", answer: pending.text, key: view.key }} look={{ ...lookOf(mission, view.key, mission.question?.node ?? null), sent: pending }} />
        </div>
      ) : null}
    </div>
  ) : null;
  return { ask, foot, missionAnswer };
}

/**
 * Mission `id` of thread `thread` as `확인할 것` over a bot's main box holds it: the thread's own card, answered here as
 * there. `line`, the check's plain line with its press, stands instead while this window holds no record of the mission
 * or nothing to answer in it.
 */
export function MissionCheckCard({ id, thread, actions, line }: { id: string; thread: number; actions: Actions; line: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const mission = useShellStore((s) => (s.rest?.missions?.failed ? null : (s.rest?.missions?.items.find((one) => one.id === id) ?? null)));
  const device = useShellStore((s) => (mission?.stale ? machineName(s.rest?.navigator?.devices, mission.device_id, t) : null));
  const escalationOf = useWorkerEscalation();
  const { view, send } = useMissionAnswer(mission, device, actions);
  if (!mission) return line;
  const shown = threadMissionView(mission, view, turnItems(mission, escalationOf));
  if (!shown.decision && shown.others.length === 0) return line;
  return (
    <div className="px-md py-sm" data-desk-check-card={id}>
      <ThreadMissionAsk key={`${id}:${view.key}`} mission={mission} thread={thread} decision={shown.decision} others={shown.others} device={device} actions={actions} onSend={send} onOpen={() => actions.openMission(id)} />
    </div>
  );
}

/** An answer line of the thread's conversation (`DeskItem` `mission_answer`). */
type MissionAnswerItem = Extract<DeskItem, { kind: "mission_answer" }>;

/** The mission's name in the thread: `M140`, or its title for a mission with no number. */
function missionName(mission: Mission): string {
  return missionNumber(mission.id) ?? mission.title;
}

/**
 * ① The card over the thread's box: `미션이 묻는 것 · M140 · 방금`, the decision with the files and pages it shows
 * (opened beside the thread, operator decision 2026-12-09), its choices (a press sends one) and the written answer field, then
 * each other thing the mission asks as the map draws it. 치우기 stands at its head, as on the map.
 */
export function ThreadMissionAsk({ mission, thread, decision, others, device, actions, onSend, onOpen }: {
  mission: Mission;
  thread: number;
  decision: AnswerView | null;
  others: readonly TurnItem[];
  device: string | null;
  actions: Actions;
  onSend: (answer: { option: number } | { text: string }, text: string) => void;
  onOpen: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const since = mission.asks?.[0]?.since_unix_ms ?? null;
  const owed = (decision ? 1 : 0) + others.filter(awaitsOperator).length;
  const putAway = <MissionPutAway mission={mission} actions={actions} label={t(owed > 1 ? "mission.putAllAway" : "taskLens.menu.putAway")} />;
  return (
    <div role="group" aria-label={mission.decision ?? t("desk.thread.mission.asks")} className="tone-hold mb-xs flex min-w-0 flex-col gap-sm rounded-lg border border-mission-hold/30 bg-mission-hold/8 px-md py-sm" data-thread-mission-ask={mission.id}>
      {decision ? (
        <div className="flex min-w-0 items-start gap-sm">
          <Button variant="text-link" size="inline" className="min-w-0 shrink whitespace-normal text-left text-body font-semibold text-foreground" title={mission.title} onClick={onOpen} data-thread-mission-open="true">
            <span className="min-w-0 break-keep">{missionName(mission)} · <span data-thread-mission-question="true">{mission.decision}</span></span>
          </Button>
          {putAway}
        </div>
      ) : (
        <div className="flex min-w-0 items-center gap-xs text-caption">
          <StatusMark mark="turn" />
          <span className="shrink-0 font-semibold text-mission-hold">{t("desk.thread.mission.asks")}</span>
          <Button variant="text" size="inline" className="min-w-0 truncate text-muted-foreground" title={mission.title} onClick={onOpen} data-thread-mission-open="true">{missionName(mission)}</Button>
          {/* While the mission's device does not answer, the wait is not counted on (B35). */}
          {since !== null && !mission.stale ? <><span aria-hidden="true" className="text-muted-foreground">·</span><Elapsed since={since} className="shrink-0 text-muted-foreground tabular-nums" /></> : null}
          {putAway}
        </div>
      )}
      {decision ? <DecisionPart mission={mission} view={decision} device={device} onSend={onSend} onView={(linked) => actions.openLinkedView(mission.id, { key: decision.key }, linked, thread)} /> : null}
      {others.length > 0 ? (
        <div className="flex min-w-0 flex-col gap-xs" data-thread-mission-others={others.map((item) => item.kind).join(" ")}>
          {others.map((item, index) => item.kind === "takeover" && !item.net ? (
            // No Conductor holds it and no raise is held: the map's Conductor row says so, which the thread has not.
            <div key={`${item.kind}-${index}`} className="flex min-w-0 flex-wrap items-center gap-sm" data-thread-mission-takeover="true">
              <StatusMark mark="turn" />
              <span className="min-w-0 flex-1 break-keep text-body">{t("mission.noConductor")}</span>
              <MissionTakeOver mission={mission} actions={actions} disabled={mission.stale} />
            </div>
          ) : <MissionTurnItem key={`${item.kind}-${index}`} item={item} mission={mission} device={device} actions={actions} onSelect={onOpen} />)}
        </div>
      ) : null}
    </div>
  );
}

/** The decision: its question, why, what it shows to look at, the choices as rows (the recommended one marked `추천`), and the written answer field. */
function DecisionPart({ mission, view, device, onSend, onView }: { mission: Mission; view: AnswerView; device: string | null; onSend: (answer: { option: number } | { text: string }, text: string) => void; onView: (linked: LinkedView) => void }) {
  const { t } = useInterfaceTranslation();
  const reason = view.reason ? t(reasonKey(view.reason), { device }) : null;
  return (
    <>
      {mission.question?.why ? <p className="min-w-0 break-keep text-caption text-muted-foreground">{mission.question.why}</p> : null}
      {mission.decision_views?.length ? <DecisionViews views={mission.decision_views} onOpen={onView} /> : null}
      {view.options.length > 0 ? (
        <ul className="flex min-w-0 flex-wrap gap-xs" aria-label={mission.decision ?? undefined}>
          {view.options.map((option, index) => {
            const recommended = view.recommend === index + 1;
            return (
              <li key={index} className="min-w-0">
                <RowButton
                  disabled={view.closed}
                  onClick={() => onSend({ option: index + 1 }, option)}
                  className={cn("items-start gap-sm rounded-md border bg-card px-sm py-xs text-body", recommended ? "border-primary" : "border-border")}
                  data-thread-mission-option={index + 1}
                  data-thread-mission-recommended={recommended || undefined}
                >
                  <span className="min-w-0 flex-1 break-keep">{option}</span>
                  {recommended ? <span className="shrink-0 text-caption font-semibold text-primary">{t("mission.banner.recommended")}</span> : null}
                </RowButton>
              </li>
            );
          })}
        </ul>
      ) : null}
      <MissionAnswerInput disabled={view.closed} alternative={view.options.length > 0} onSend={(text) => onSend({ text }, text)} />
      {reason ? <p role="alert" className={cn("min-w-0 break-keep text-caption", view.refused ? "text-mission-failed" : "text-muted-foreground")} data-thread-mission-reason={view.reason?.kind}>{reason}</p> : null}
    </>
  );
}

/** ② The mission's end: its mark, `미션 완료 · 13/13`, what it left waiting, and its report and pull requests. */
export function ThreadMissionEnd({ mission, ended, onReport, onPull }: { mission: Mission; ended: NonNullable<ThreadMissionView["ended"]>; onReport: () => void; onPull: (node: MissionNode, pr: MissionNodePr) => void }) {
  const { t } = useInterfaceTranslation();
  if (ended.status === "merge_wait") return <MissionMergeCard mission={mission} onOpen={onReport} onPull={onPull} />;
  const pulls = missionPulls(mission);
  return (
    <div className="flex min-w-0 flex-col gap-xs rounded-lg border border-border px-md py-sm" data-thread-mission-end={ended.status} data-thread-mission-id={mission.id}>
      <p className="flex min-w-0 items-center gap-xs text-body font-semibold text-foreground">
        <KindIcon kind="mission" className="size-(--size-icon-sm)" />
        <span className="min-w-0 break-keep">{t(ended.status === "done" ? "desk.thread.mission.done" : "desk.thread.mission.cancelled", { done: ended.done, total: ended.total })}</span>
      </p>
      <p className="min-w-0 break-keep text-caption text-muted-foreground" data-thread-mission-left={ended.waiting}>
        {ended.waiting > 0 ? t("desk.thread.mission.waiting", { count: ended.waiting }) : mission.title}
      </p>
      <div className="flex min-w-0 flex-wrap items-center gap-xs">
        <Button variant="secondary" size="sm" onClick={onReport} data-thread-mission-report="true">{t("desk.thread.mission.report")}</Button>
        {pulls.length > 0 ? (
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button variant="secondary" size="sm" data-thread-mission-pulls={pulls.length}>{t("desk.thread.mission.pulls")}</Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="start" className="w-(--size-pr-popover)" aria-label={t("mission.prs")}>
              {pulls.map(({ node, pr }) => (
                <DropdownMenuItem key={pullKey(pr.repo ?? nodeRepo(node), pr.number)} onSelect={() => onPull(node, pr)} title={node.title} data-thread-mission-pull={pr.number}>
                  <MissionPrMark number={pr.number} reference={pr.reference} state={pr.state} repo={repoName(mission, pr.repo ?? nodeRepo(node))} stale={mission.github_stale} />
                  <span className="min-w-0 flex-1 truncate">{node.title}</span>
                  {pr.state ? <span className={cn("shrink-0 text-caption", PR_LOOK[pr.state].tone)}>{t(PR_LOOK[pr.state].word)}</span> : null}
                </DropdownMenuItem>
              ))}
            </DropdownMenuContent>
          </DropdownMenu>
        ) : null}
      </div>
    </div>
  );
}
