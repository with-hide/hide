import { CheckIcon, CircleAlertIcon, PencilIcon } from "lucide-react";
import { useEffect, useState, type KeyboardEvent, type ReactNode } from "react";
import type { Actions } from "../../actions";
import { useInterfaceTranslation } from "../../i18n/client";
import { composingKey } from "../../keys";
import { cn } from "../../lib/utils";
import { ANSWER_LIMIT, answerView, reasonKey, usePressedAnswer, writtenAnswer, type AnswerSource, type AnswerView, type PressedAnswer } from "../../missionAnswer";
import { missionNumber, missionPulls, turnItems, type TurnItem } from "../../missions";
import { useWorkerEscalation } from "../../missionWorkers";
import { MissionTurnItem } from "../../MissionTurn";
import { PR_LOOK } from "../../prMark";
import { machineName } from "../../screenMachine";
import type { DeskThreadRow, LinkedView, Mission } from "../../snapshot";
import { useShellStore } from "../../store";
import { threadMissions, threadMissionView, type ThreadMissionView } from "../../threadMission";
import { MissionTakeOver } from "../../MissionTakeOver";
import { DecisionViews } from "../../MissionDecision";
import { ThreadMessage } from "../conversation/thread-message";
import { Elapsed } from "../elapsed";
import { KindIcon } from "../kind-mark";
import { MissionPrMark } from "../mission-pr";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "../ui/dropdown-menu";
import { Input } from "../ui/input";
import { RowButton } from "../ui/row-button";
import { AuthorFace } from "./post-author";

// A Hide Bot thread's mission, in the thread (with-hide/hide issue 3802, the
// approved drawing ① ②): what the mission asks, over the thread's box, its
// decision's choices as rows with the recommended one marked, a press the
// operator's own answer to the mission, `직접 답하기` the one way to answer it
// in words (the box's words always go to the bot, operator 2026-12-09), and
// every other thing it asks as the map's 내 차례 row; the answer sent, as the
// operator's line at the conversation's foot; and the mission's end, a card
// with its count, what it left waiting and the way to its report and pull
// requests.

/**
 * What the thread draws of its missions, from its row (`asking_missions`, the core's one choice of what asks, and
 * `missions`, every one its line records) and the window's mission records: `ask`, the card over its box for the mission in its slot, and
 * `foot`, each finished mission's answer and completion card, oldest first, then the slot's answer sent. A press shows
 * as sent until the core's own answer stands for it (`usePressedAnswer`), as the mission's banner does, and only on the
 * mission it was made on.
 */
export function useThreadMission(thread: number, asking: readonly string[], recorded: readonly string[], answers: readonly ThreadAnswer[], actions: Actions): { ask: ReactNode; foot: ReactNode } {
  const { t } = useInterfaceTranslation();
  const kept = useShellStore((s) => (s.rest?.missions?.failed ? null : s.rest?.missions?.items));
  const { slot: mission, ended } = threadMissions(asking, recorded, kept);
  const device = useShellStore((s) => (mission?.stale ? machineName(s.rest?.navigator?.devices, mission.device_id, t) : null));
  const escalationOf = useWorkerEscalation();
  const [press, setPress] = useState<{ mission: string; press: PressedAnswer } | null>(null);
  // A press belongs to the mission it was made on: another mission taking the slot never shows it as its own answer.
  const pressed = press !== null && press.mission === mission?.id ? press.press : null;
  const slotId = mission?.id ?? null;
  useEffect(() => {
    if (press !== null && press.mission !== slotId) setPress(null);
  }, [press, slotId]);
  const view = answerView(mission ?? NO_SOURCE, device, pressed);
  // What was pressed shows until the core answers for it, refuses it, or asks something else (B26).
  usePressedAnswer(mission ?? NO_SOURCE, pressed, view, () => setPress(null));
  if (!mission && ended.length === 0) return { ask: null, foot: null };
  const answerOf = (id: string) => answers.find((one) => one.mission === id) ?? null;
  const shown = mission ? threadMissionView(mission, view, turnItems(mission, escalationOf), answerOf(mission.id)) : null;
  const open = (id: string) => actions.openMission(id);
  const ask = mission && shown && (shown.decision || shown.others.length > 0) ? (
    // A new question is a new card: nothing written for the one before carries over to it (B26).
    <ThreadMissionAsk
      key={`${mission.id}:${view.key}`}
      mission={mission}
      thread={thread}
      decision={shown.decision}
      others={shown.others}
      device={device}
      actions={actions}
      onSend={(answer, text) => {
        actions.answerMission(mission.id, view.key, answer);
        setPress({ mission: mission.id, press: { key: view.key, text, failed: mission.answer_failed, resend: false } });
      }}
      onOpen={() => open(mission.id)}
    />
  ) : null;
  const slotFoot = mission && shown && !ended.includes(mission) ? shown : null;
  const foot = ended.length > 0 || slotFoot?.answered ? (
    <div className="mx-auto flex w-full max-w-(--size-editor-measure) min-w-0 flex-col gap-sm pb-sm" data-thread-mission-foot={[...ended, ...(slotFoot ? [mission!] : [])].map((one) => one.id).join(" ")}>
      {ended.map((one) => {
        const drawn = one === mission && shown ? shown : threadMissionView(one, answerView(one, null, null), [], answerOf(one.id));
        return <MissionFoot key={one.id} mission={one} shown={drawn} unreachable={one === mission ? view.unreachable : true} actions={actions} />;
      })}
      {slotFoot && mission ? (
        <MissionFoot
          mission={mission}
          shown={slotFoot}
          unreachable={view.unreachable}
          actions={actions}
          onResend={() => {
            actions.answerMission(mission.id, view.key, { resend: true });
            setPress({ mission: mission.id, press: { key: view.key, text: slotFoot.answered!.text, failed: mission.answer_failed, resend: true } });
          }}
          onNow={() => actions.answerMission(mission.id, view.key, { now: true })}
        />
      ) : null}
    </div>
  ) : null;
  return { ask, foot };
}

/** One mission at the conversation's foot: the operator's answer to it, then its completion card once it ended. */
function MissionFoot({ mission, shown, unreachable, actions, onResend, onNow }: { mission: Mission; shown: ThreadMissionView; unreachable: boolean; actions: Actions; onResend?: () => void; onNow?: () => void }) {
  return (
    <>
      {shown.answered ? <ThreadMissionAnswered answered={shown.answered} unreachable={unreachable || !onResend} onResend={onResend ?? noop} onNow={onNow ?? noop} /> : null}
      {shown.ended ? <div className="px-lg"><ThreadMissionEnd mission={mission} ended={shown.ended} onReport={() => actions.openMission(mission.id)} onPull={(number) => actions.openPrCard(mission.workspace_id, number)} /></div> : null}
    </>
  );
}

const noop = () => undefined;

/** The operator's answer a thread keeps for one of its missions (`DeskThreadRow.mission_answers`). */
type ThreadAnswer = NonNullable<DeskThreadRow["mission_answers"]>[number];

/** What `usePressedAnswer` reads while the thread names no mission: nothing asked, nothing answered. */
const NO_SOURCE: AnswerSource = { decision: null, question: null, answer: null, answer_failed: null, stale: false, conductor: { present: false, takes_answers: false } };

/** The mission's name in the thread: `M140`, or its title for a mission with no number. */
function missionName(mission: Mission): string {
  return missionNumber(mission.id) ?? mission.title;
}

/**
 * ① The card over the thread's box: `미션이 묻는 것 · M140 · 방금`, the decision with the files and pages it shows
 * (opened beside the thread, operator decision 2026-12-09), its choices (a press sends one) and `직접 답하기`, then
 * each other thing the mission asks as the map draws it.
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
  const since = decision ? (mission.question?.asked_at_unix_ms ?? null) : (mission.asks?.[0]?.since_unix_ms ?? null);
  return (
    <div role="group" aria-label={mission.decision ?? t("desk.thread.mission.asks")} className="mb-xs flex min-w-0 flex-col gap-xs rounded-lg border border-border bg-card px-md py-sm" data-thread-mission-ask={mission.id}>
      <div className="flex min-w-0 items-center gap-xs text-caption">
        <StatusMark mark="turn" />
        <span className="shrink-0 font-semibold text-mission-hold">{t("desk.thread.mission.asks")}</span>
        <Button variant="text" size="inline" className="min-w-0 truncate text-muted-foreground" title={mission.title} onClick={onOpen} data-thread-mission-open="true">{missionName(mission)}</Button>
        {/* While the mission's device does not answer, the wait is not counted on (B35). */}
        {since !== null && !mission.stale ? <><span aria-hidden="true" className="text-muted-foreground">·</span><Elapsed since={since} className="shrink-0 text-muted-foreground tabular-nums" /></> : null}
      </div>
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

/** The decision: its question, why, what it shows to look at, the choices as rows (the recommended one marked `추천`), and `직접 답하기`. */
function DecisionPart({ mission, view, device, onSend, onView }: { mission: Mission; view: AnswerView; device: string | null; onSend: (answer: { option: number } | { text: string }, text: string) => void; onView: (linked: LinkedView) => void }) {
  const { t } = useInterfaceTranslation();
  const [writing, setWriting] = useState(false);
  const [draft, setDraft] = useState("");
  const reason = view.reason ? t(reasonKey(view.reason), { device }) : null;
  const onKey = (event: KeyboardEvent<HTMLInputElement>) => {
    if (composingKey(event)) return;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      setWriting(false);
    } else if (event.key === "Enter") {
      event.preventDefault();
      const text = writtenAnswer(draft);
      if (!text) return;
      onSend({ text }, text);
      setDraft("");
      setWriting(false);
    }
  };
  return (
    <>
      <p className="min-w-0 break-keep text-body text-foreground" data-thread-mission-question="true">{mission.decision}</p>
      {mission.question?.why ? <p className="min-w-0 break-keep text-caption text-muted-foreground">{mission.question.why}</p> : null}
      {mission.decision_views?.length ? <DecisionViews views={mission.decision_views} onOpen={onView} /> : null}
      {view.options.length > 0 ? (
        <ul className="flex min-w-0 flex-col gap-xs" aria-label={mission.decision ?? undefined}>
          {view.options.map((option, index) => {
            const recommended = view.recommend === index + 1;
            return (
              <li key={index} className="min-w-0">
                <RowButton
                  disabled={view.closed}
                  onClick={() => onSend({ option: index + 1 }, option)}
                  className={cn("items-start gap-sm rounded-md border px-md py-sm text-body", recommended ? "border-primary" : "border-border")}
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
      {writing ? (
        <span className="flex min-w-0 items-center gap-xs">
          <Input
            autoFocus
            aria-label={t("mission.banner.input")}
            maxLength={ANSWER_LIMIT}
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={onKey}
            className="h-(--size-control-sm)"
            data-thread-mission-input="true"
          />
          <span className="shrink-0 text-caption text-muted-foreground tabular-nums">{t("mission.banner.left", { count: ANSWER_LIMIT - draft.length })}</span>
        </span>
      ) : (
        <Button variant="text" size="inline" className="self-start text-caption text-muted-foreground" disabled={view.closed} onClick={() => setWriting(true)} data-thread-mission-write="true">
          <PencilIcon aria-hidden="true" />
          {t("desk.thread.mission.write")}
        </Button>
      )}
      {reason ? <p className={cn("min-w-0 break-keep text-caption", view.refused ? "text-mission-failed" : "text-muted-foreground")} data-thread-mission-reason={view.reason?.kind}>{reason}</p> : null}
    </>
  );
}

/** ② The operator's answer, as their line at the conversation's foot, with where it stands while its question is asked. */
export function ThreadMissionAnswered({ answered, unreachable, onResend, onNow }: { answered: NonNullable<ThreadMissionView["answered"]>; unreachable: boolean; onResend: () => void; onNow: () => void }) {
  const { t } = useInterfaceTranslation();
  const sent = answered.sent;
  return (
    <ThreadMessage
      face={<AuthorFace author={null} />}
      name={<>{t("desk.list.me")} <span className="font-normal text-caption text-muted-foreground">{t("desk.thread.mission.answered")}</span></>}
      at={null}
      grouped={false}
      ends
      data-thread-mission-answered={sent?.state ?? "settled"}
    >
      <p className="min-w-0 break-keep text-body text-foreground">{answered.text}</p>
      {sent ? (
        <p className="flex min-w-0 flex-wrap items-center gap-xs text-caption text-muted-foreground">
          {sent.line === "delivered" ? <CheckIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-mission-done" /> : <CircleAlertIcon aria-hidden="true" className={cn("size-(--size-icon-sm) shrink-0", sent.line === "unreadable" ? "text-mission-failed" : "text-mission-hold")} />}
          <span className="min-w-0 break-keep">{t(sent.word)}</span>
          {sent.line === "unconfirmed" ? <Button variant="text-link" size="inline" disabled={unreachable} onClick={onResend} data-thread-mission-resend="true">{t("mission.banner.resend")}</Button> : null}
          {sent.canNow ? <Button variant="text-link" size="inline" onClick={onNow} data-thread-mission-now="true">{t("mission.banner.now")}</Button> : null}
        </p>
      ) : null}
    </ThreadMessage>
  );
}

/** ② The mission's end: its mark, `미션 완료 · 13/13`, what it left waiting, and its report and pull requests. */
export function ThreadMissionEnd({ mission, ended, onReport, onPull }: { mission: Mission; ended: NonNullable<ThreadMissionView["ended"]>; onReport: () => void; onPull: (number: number) => void }) {
  const { t } = useInterfaceTranslation();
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
                <DropdownMenuItem key={pr.number} onSelect={() => onPull(pr.number)} title={node.title} data-thread-mission-pull={pr.number}>
                  <MissionPrMark number={pr.number} reference={pr.reference} state={pr.state} stale={mission.github_stale} />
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
