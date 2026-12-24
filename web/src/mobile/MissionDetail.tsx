// A mission's page on the phone: its head, then its map in small cards (`PhoneMissionMap`) or its list, where what it asks is answered.

import { CheckIcon, ChevronRightIcon, CircleAlertIcon, FilePlusIcon, ListIcon, NetworkIcon, ThumbsUpIcon } from "lucide-react";
import { useState } from "react";
import { useElapsed } from "../components/elapsed";
import { GatePlanList } from "../components/mission-gate";
import { MissionDestinationTag } from "../components/mission-options";
import { ProgressCells } from "../components/mission-tone";
import { HeldRowMenu, NetHandBack } from "../components/safety-net-choices";
import { StatusMark } from "../components/status-mark";
import { Button } from "../components/ui/button";
import { PRESS_FADE, PRESS_ROW } from "../components/ui/press";
import { RadioGroup, RadioGroupItem } from "../components/ui/radio-group";
import { RowButton } from "../components/ui/row-button";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { ANSWER_LIMIT, answerView, reasonKey, usePressedAnswer, writtenAnswer } from "../missionAnswer";
import { STATE_PILL } from "../missionList";
import { headDestinations } from "../missionRepos";
import { DECISION_VIEWS_SHOWN, decisionAnswered, gatesAhead, missionCells, missionOpen, heldReasonText, heldRowChoices, type HeldRowChoice, safetyNetKey, safetyNetLine, safetyNetUnsettledText, safetyNetWayOut, skipWords } from "../missions";
import { answerMission, askMissionMaterial, goBack, openDetail, reopenMissionView, settleMissionAnswer, settleMissionNet } from "./connection";
import { PhoneMissionMap } from "./PhoneMissionMap";
import { MissionSteps } from "./MissionSteps";
import { Composer, PageHead, SectionHead } from "./layout";
import { ConnectionLine } from "./OfflineText";
import { phoneSteps, progress } from "./missionModel";
import { useThreadBot } from "./parts";
import type { MissionHeldNode, MissionSafetyNet, MissionSkip } from "../snapshot";
import { noticeText, rowOpens, type PhoneDecisionView, type PhoneMission } from "./protocol";
import { agentOf, answerSentFor, closeMission, missionOf, openThread, outOfReach, setMissionDraft, setMissionFold, usePhone } from "./store";

export function MissionDetail() {
  const mission = usePhone((s) => missionOf(s.missions, s.missionOpen));
  const dim = usePhone(outOfReach);
  // A mission that left the record while its page was open is gone with it; the store closes the page on the next frame.
  if (!mission) return null;
  return <Page key={mission.id} mission={mission} dim={dim} />;
}

function Page({ mission, dim }: { mission: PhoneMission; dim: boolean }) {
  const { t } = useInterfaceTranslation();
  const open = missionOpen(mission);
  const { done, total } = progress(mission);
  const conductorRow = usePhone((s) => open && !mission.conductor.present ? null : agentOf(s.groups, mission.conductor.agent, s.folded));
  // As on the map, only a present thread Conductor opens. Older Macs put its address on the agent row.
  const thread = (mission.conductor.present ? mission.conductor.thread : null) ?? (conductorRow ? rowOpens(conductorRow) : null);
  const bot = useThreadBot(thread);
  const agent = conductorRow ? mission.conductor.agent : null;
  const onConductor = thread && bot ? () => openThread(bot.id, thread.thread) : agent ? () => openDetail(agent) : null;
  const asking = open && mission.decision !== null;
  const net = open ? (mission.safety_net ?? null) : null;
  // What the list has to answer, in one line: an answer on its way asks nothing more.
  const ask = asking && !decisionAnswered(mission) ? t("mobile.mission.decision") : net ? safetyNetLine(net, t) : null;
  // A finished mission whose steps stayed on the Mac has no progress to count, and no map.
  const stepsOmitted = (mission.nodes_omitted ?? 0) > 0;
  const mapped = mission.nodes.length > 0 && !stepsOmitted;
  // A mission that asks opens on the list, where the answer is; any other opens on its map. What comes later never turns the page by itself.
  const [wanted, setWanted] = useState<"map" | "list">(ask ? "list" : "map");
  const map = mapped && wanted === "map";
  // The count says `끝남` already, so a word leads it only where it says more: a cancelled mission, one with no count, or one nobody conducts.
  const stateWord = open ? (mission.conductor.present ? null : t("mission.noConductor")) : stepsOmitted || mission.status === "cancelled" ? t(STATE_PILL[mission.status]) : null;
  const destinations = headDestinations(mission);
  const named = destinations.some((to) => to.repo != null);
  return (
    <main className="flex h-full flex-col" data-phone-mission-page={mission.id}>
      <PageHead
        back={{ label: t("mobile.tab.missions"), onClick: () => goBack(closeMission), tag: "missions" }}
        title={<span data-phone-mission-title="true">{mission.title}</span>}
        line={
          // One line (Doop 14): the branch gives way first and is cut with `…`, then the Conductor's words; the count never shrinks.
          <span className="flex min-w-0 flex-1 items-center gap-x-xs overflow-hidden whitespace-nowrap">
            {stateWord ? <span className="min-w-0 shrink truncate" data-phone-mission-state={open ? "conductor" : mission.status}>{stateWord}</span> : null}
            {stepsOmitted ? null : <span className="shrink-0" data-phone-mission-progress="true">{stateWord ? "· " : null}{t("mobile.mission.progress", { done, total })}</span>}
            {/* Where the results go as the desktop's head names it, in the line's own text (Doop 14), only while a step lands there and the Mac sent the branch (PRD mission-destination D-18, D-38, B17); one repository's branch stays on this line. */}
            {named ? null : destinations.map((to) => <MissionDestinationTag key={to.key} branch={to.branch} touch className="shrink-[10] border-none px-none text-body" />)}
          </span>
        }
        action={
          <div className="flex items-center">
            {onConductor ? <ConductorButton name={thread && bot ? `${bot.name} #${thread.thread}` : t("mission.conductor")} onOpen={onConductor} /> : null}
            {mapped ? (
              <Button variant="ghost" size="icon" aria-pressed={map} aria-label={t(map ? "mobile.mission.showSteps" : "mobile.mission.showMap")} className="-mr-md size-(--size-touch-target)" data-phone-mission-map-toggle={map ? "map" : "steps"} onClick={() => setWanted(map ? "list" : "map")}>
                {map ? <ListIcon aria-hidden="true" className="size-(--size-icon-lg)" /> : <NetworkIcon aria-hidden="true" className="size-(--size-icon-lg)" />}
              </Button>
            ) : null}
          </div>
        }
      >
        {/* Several repositories' branches wrap on a row of their own under the line, each tag whole on a narrow phone, its name and branch cut with `…` only past their own widths (PRD mission-multi-repo D-18). */}
        {named ? (
          <div className="mt-xxs flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xxs text-body" data-phone-mission-destinations={destinations.length}>
            {destinations.map((to) => <MissionDestinationTag key={to.key} branch={to.branch} repo={to.repo} touch wide className="border-none px-none text-body" />)}
          </div>
        ) : null}
        {mission.nodes.length > 0 ? <div className="mt-sm"><ProgressCells tones={missionCells(mission)} size="head" /></div> : null}
      </PageHead>
      <ConnectionLine className="px-lg" />
      {map ? (
        <div className={cn("flex min-h-0 flex-1 flex-col", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim}>
          {ask ? (
            <RowButton className="min-h-(--size-touch-target) shrink-0 gap-sm rounded-none border-b border-border px-lg text-body font-semibold text-mission-hold" onClick={() => setWanted("list")} data-phone-mission-ask="true">
              <StatusMark mark="turn" />
              <span className="min-w-0 flex-1 truncate">{ask}</span>
              <ChevronRightIcon aria-hidden="true" className="size-(--size-icon) shrink-0" />
            </RowButton>
          ) : null}
          <PhoneMissionMap mission={mission} />
        </div>
      ) : (
        <div className={cn("min-h-0 flex-1 overflow-auto overscroll-contain px-lg pb-lg", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim}>
          {asking ? <DecisionCard mission={mission} reachable={!dim} /> : null}
          {net ? <SafetyNet key={safetyNetKey(net)} mission={mission} net={net} onConductor={onConductor} /> : null}
          <NetRefusal mission={mission} />
          {/* Where the operator will look, over a plan that waits for approval, as the desktop's map lists it (PRD mission-human-gate B1, B13). */}
          <GatePlanList nodes={mission.status === "planning" ? gatesAhead(mission) : []} className="pt-lg" />
          <MissionSteps mission={mission} />
          <Decided mission={mission} />
        </div>
      )}
      {asking && !map ? <WrittenAnswer mission={mission} reachable={!dim} /> : null}
    </main>
  );
}

/**
 * The way to whoever conducts the mission, `대화 ›` in the head beside the map's button (operator decision 2026-12-22, mission-184 M5), so
 * it is in reach however far the steps are scrolled. Its accessible name says whose conversation it is. The pill is lower than the press.
 */
function ConductorButton({ name, onOpen }: { name: string; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <Button variant="text" size="inline" className="min-h-(--size-touch-target)" aria-label={`${t("mobile.mission.chat")} · ${name}`} onClick={onOpen} data-phone-mission-chat="true">
      <span className="flex h-(--size-control) items-center gap-xxs rounded-full bg-secondary pr-xs pl-sm text-caption">
        {t("mobile.mission.chat")}
        <ChevronRightIcon aria-hidden="true" />
      </span>
    </Button>
  );
}

/**
 * The mission's one card for the raises its Conductor has not settled, as
 * the desktop's 내 차례 draws it (the principle of 2026-11-11, hide-private
 * docs/missions.md): how many stand and since when, or that no Conductor
 * holds the mission, a row per held step with its reason, age and `⋯` of
 * the choices the core lists for it, and the card's way out on its own line
 * under them, since the phone is narrow (mission-144 E4):
 * `Conductor에게 다시 맡기기`, or the Conductor's conversation from an older
 * core that lists no choice. A press sends one `settle_mission_net` and
 * leaves every choice off until the core's next card; hided's refusal is
 * told under the card. The phone starts no Conductor: 지휘 다시 열기 is the
 * Mac's.
 */
function SafetyNet({ mission, net, onConductor }: { mission: PhoneMission; net: MissionSafetyNet; onConductor: (() => void) | null }) {
  const { t } = useInterfaceTranslation();
  const age = useElapsed(mission.stale ? null : net.since_unix_ms);
  const error = usePhone((s) => (s.missionNetError?.mission === mission.id ? s.missionNetError.notice : null));
  const [sent, setSent] = useState(false);
  const count = net.nodes.length;
  const head = !net.conductor_present ? t("mission.net.noConductor", { count }) : age ? t("mission.net.title", { count, age }) : safetyNetLine(net, t);
  const way = safetyNetWayOut(net);
  // A press hided refused never reached the core, so the card's choices come back with its reason.
  const off = (sent && !error) || mission.stale === true;
  const settle = (action: "hand_back" | HeldRowChoice, since: number, node?: string) => setSent(settleMissionNet(mission, action, since, node));
  return (
    <section className="mt-lg flex min-w-0 flex-col gap-sm rounded-lg border border-mission-hold/40 bg-card px-md py-md" data-phone-safety-net={net.conductor_present ? "present" : "absent"}>
      <p className="flex min-w-0 items-center gap-sm text-body font-semibold text-mission-hold">
        <StatusMark mark="turn" />
        <span className="min-w-0 break-keep" data-phone-safety-net-head="true">{head}</span>
      </p>
      {net.conductor_present && age ? <p className={cn("break-keep text-body", net.parent_told && !net.notice_held ? "text-foreground" : "text-muted-foreground")} data-phone-safety-net-line="true" data-phone-safety-net-untold={net.notice_held ?? undefined}>{safetyNetUnsettledText(net, t)}</p> : null}
      <ul className="flex min-w-0 flex-col gap-xs">
        {net.nodes.map((held) => <HeldStep key={held.key} mission={mission} held={held} disabled={off} onChoose={(choice) => settle(choice, held.since_unix_ms, held.key)} />)}
      </ul>
      {way === "hand_back" ? (
        <NetHandBack size="phone" disabled={off} onPress={() => settle("hand_back", net.since_unix_ms)} className="self-start" />
      ) : way === "terminal" && onConductor ? (
        <Button variant="secondary" className="min-h-(--size-touch-target) self-start" data-phone-safety-net-chat="true" onClick={onConductor}>
          {t("mobile.mission.chat")}
        </Button>
      ) : null}
    </section>
  );
}

/**
 * Why the last choice on the mission's safety net card did not reach the core, where the card stands: it stays when the card
 * leaves (another press, on the Mac or another phone, settled the net first), until a new choice is sent or the page is left.
 */
function NetRefusal({ mission }: { mission: PhoneMission }) {
  const { t } = useInterfaceTranslation();
  const error = usePhone((s) => (s.missionNetError?.mission === mission.id ? s.missionNetError.notice : null));
  return error ? <p role="alert" className="mt-sm break-keep text-body text-destructive" data-phone-safety-net-error="true">{noticeText(t, error)}</p> : null;
}

function HeldStep({ mission, held, disabled, onChoose }: { mission: PhoneMission; held: MissionHeldNode; disabled: boolean; onChoose: (choice: HeldRowChoice) => void }) {
  const { t } = useInterfaceTranslation();
  const age = useElapsed(mission.stale ? null : held.since_unix_ms);
  return (
    <li className="flex min-w-0 items-center gap-sm" data-phone-held-step={held.key}>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="break-keep text-body text-foreground">{held.title}</span>
        <span className="break-keep text-caption text-muted-foreground">
          {heldReasonText(held, phoneSteps(mission), t)}
          {age ? ` · ${t("mission.net.age", { age })}` : null}
        </span>
      </span>
      <HeldRowMenu held={held} choices={heldRowChoices(held)} disabled={disabled} onChoose={onChoose} size="phone" />
    </li>
  );
}

/** `Conductor가 정한 것 N`, folded: the lines the Conductor skipped on its own, each the step, `<line> 넘김`, why, who and how long ago. */
function Decided({ mission }: { mission: PhoneMission }) {
  const { t } = useInterfaceTranslation();
  const key = `decided:${mission.id}`;
  const unfolded = usePhone((s) => s.missionFolds[key] === true);
  const skips = mission.skipped_alone ?? [];
  if (skips.length === 0) return null;
  return (
    <section className="pt-lg" data-phone-mission-decided={unfolded ? "open" : "folded"}>
      <SectionHead title={t("mission.decided", { count: skips.length })} count={null} fold={{ open: unfolded, onToggle: () => setMissionFold(key, !unfolded), tag: key }} />
      {unfolded ? (
        <ul className="divide-y divide-border border-b border-border">
          {skips.map((skip) => <SkipStep key={`${skip.node}:${skip.line}`} skip={skip} />)}
        </ul>
      ) : null}
    </section>
  );
}

function SkipStep({ skip }: { skip: MissionSkip }) {
  const { t } = useInterfaceTranslation();
  const ago = useElapsed(skip.at_unix_ms);
  return (
    <li className="flex min-w-0 flex-col gap-xxs py-sm" data-phone-skip={`${skip.node}:${skip.line}`}>
      <span className="break-keep text-body text-foreground">{skip.title}</span>
      <span className="break-keep text-caption text-muted-foreground">{skipWords(skip, t)} · {skip.reason}</span>
      <span className="text-caption text-subtle-foreground">{[skip.by, ago].filter(Boolean).join(" · ")}</span>
    </li>
  );
}

/**
 * The decision (B34, B35): the question, why it matters, the Conductor's
 * choices with its recommendation, and where the answer is once sent; a
 * refusal's reason in the desktop's words stands under it, and what was
 * typed stays. As on the desktop's card, a choice is a radio row a press
 * only marks, and `답하기` sends it (PRD mission-human-gate D-19, B19).
 */
function DecisionCard({ mission, reachable }: { mission: PhoneMission; reachable: boolean }) {
  const { t } = useInterfaceTranslation();
  const sent = usePhone((s) => answerSentFor(s.missionAnswer, mission.id));
  const error = usePhone((s) => (s.missionAnswerError?.mission === mission.id ? s.missionAnswerError.notice : null));
  const pressed = sent?.pressed ?? null;
  const view = answerView(mission, mission.device_label, pressed);
  const question = mission.question;
  const stopped = question?.node ? (mission.nodes.find((node) => node.key === question.node) ?? null) : null;
  // The choice marked on this question; a new question starts unmarked.
  const [picked, setPicked] = useState<{ key: number; index: number } | null>(null);
  const marked = picked?.key === view.key ? picked.index : null;
  // What was pressed shows until the core answers for it, refuses it, or asks something else (B26).
  usePressedAnswer(mission, pressed, view, settleMissionAnswer);
  const resend = () => {
    if (view.sent) answerMission(mission, { resend: true }, view.sent.text);
  };
  // Answered and on its way to the Conductor, the card is grey with a still dot, as the desktop's banner (B3); an unconfirmed or failed delivery brings the decision colour back.
  const answered = decisionAnswered(mission);
  return (
    <section
      aria-label={mission.decision ?? undefined}
      className={cn("mt-lg flex min-w-0 flex-col gap-sm rounded-lg border bg-card px-md py-md", answered ? "border-border" : "border-mission-hold/40")}
      data-phone-decision={view.sent?.state ?? (view.closed ? "closed" : "open")}
      data-phone-decision-tone={answered ? "sent" : "turn"}
    >
      <p className={cn("flex min-w-0 items-center gap-sm text-body font-semibold", answered ? "text-muted-foreground" : "text-mission-hold")}>
        <StatusMark mark={answered ? "waiting" : "turn"} />
        <span className="min-w-0 break-keep">{stopped ? t("mobile.mission.decisionAt", { node: stopped.title }) : t("mobile.mission.decision")}</span>
      </p>
      <p className="break-keep text-title leading-normal text-foreground" data-phone-question="true">{mission.decision}</p>
      {question?.why ? <p className="break-keep text-body text-muted-foreground">{question.why}</p> : null}
      {mission.decision_views?.length ? <DecisionViews mission={mission} views={mission.decision_views} reachable={reachable} /> : null}
      {view.sent?.line === "unconfirmed" ? (
        <div className="flex min-w-0 flex-col gap-xs" data-phone-answer-sent="unconfirmed">
          <p className="flex min-w-0 items-start gap-xs text-body">
            <CircleAlertIcon aria-hidden="true" className="mt-xxs size-(--size-icon) shrink-0 text-mission-hold" />
            <span className="min-w-0 break-keep font-semibold">{view.sent.text}</span>
          </p>
          <p className="text-body text-mission-hold">{t(view.sent.word)}</p>
          <Button variant="secondary" className="min-h-(--size-touch-target) self-start" disabled={view.unreachable || !reachable || sent !== null} data-phone-resend="true" onClick={resend}>
            {t("mission.banner.resend")}
          </Button>
        </div>
      ) : view.sent?.line === "unreadable" ? (
        // The answer waits on a Conductor session Hide cannot read: it is not delivered until a read lands.
        <p className="flex min-w-0 items-start gap-xs text-body" data-phone-answer-sent="waiting">
          <CircleAlertIcon aria-hidden="true" className="mt-xxs size-(--size-icon) shrink-0 text-mission-failed" />
          <span className="min-w-0 break-keep"><span className="font-semibold">{view.sent.text}</span> <span className="text-mission-failed">· {t(view.sent.word)}</span></span>
        </p>
      ) : view.sent ? (
        <p className="flex min-w-0 items-start gap-xs text-body" data-phone-answer-sent={view.sent.state ?? "answered"}>
          <CheckIcon aria-hidden="true" className="mt-xxs size-(--size-icon) shrink-0 text-mission-done" />
          <span className="min-w-0 break-keep"><span className="font-semibold text-mission-done">{view.sent.text}</span> {view.sent.word ? <span className="text-muted-foreground">· {t(view.sent.word)}</span> : null}</span>
        </p>
      ) : (
        <div className="flex min-w-0 flex-col gap-sm">
          {/* With nothing linked to look at, asking for material is a row of its own above the choices, as on the desktop's card; it never holds the answer back. */}
          {!mission.decision_views?.length && question ? (
            question.material_asked ? (
              <p className="flex min-w-0 items-center gap-xs text-body text-muted-foreground" data-phone-material="asked">
                <CheckIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-mission-done" />
                {t("mission.banner.asked")}
              </p>
            ) : (
              <div className="flex min-w-0 flex-col gap-xxs">
                <Button
                  variant="outline"
                  className="min-h-(--size-touch-target) self-start border-dashed text-body text-muted-foreground"
                  disabled={view.closed || view.unreachable || !reachable}
                  data-phone-material="ask"
                  onClick={() => askMissionMaterial(mission)}
                >
                  <FilePlusIcon aria-hidden="true" />
                  {t("mission.banner.ask")}
                </Button>
                {/* The phone has no hover, so why to ask is read out, not hinted. */}
                <span className="break-keep text-caption text-muted-foreground">{t("mission.banner.askHint")}</span>
              </div>
            )
          ) : null}
          <RadioGroup
            value={marked == null ? "" : String(marked)}
            onValueChange={(value) => setPicked({ key: view.key, index: Number(value) })}
            disabled={view.closed || !reachable}
            className="gap-xs"
            aria-label={mission.decision ?? undefined}
          >
            {view.options.map((option, index) => {
              const recommended = view.recommend === index + 1;
              return (
                <label
                  key={index}
                  className={cn(
                    "flex min-h-(--size-touch-target) min-w-0 cursor-pointer items-start gap-sm rounded-md border px-md py-sm text-body",
                    PRESS_FADE, PRESS_ROW,
                    marked === index ? "border-foreground/40 bg-accent" : recommended ? "border-mission-hold/50 bg-mission-hold/5" : "border-border",
                  )}
                >
                  <RadioGroupItem value={String(index)} className="mt-xxs shrink-0" data-phone-option={index + 1} data-phone-recommended={recommended || undefined} />
                  <span className={cn("min-w-0 flex-1 break-keep", recommended && "font-semibold")}>{option}</span>
                  {recommended ? (
                    <span className="flex shrink-0 items-center gap-xxs rounded-full bg-mission-hold/20 px-sm text-caption font-semibold text-mission-hold" data-phone-recommended-tag="true">
                      <ThumbsUpIcon aria-hidden="true" className="size-(--size-icon-sm)" />
                      {t("mission.banner.recommended")}
                    </span>
                  ) : null}
                </label>
              );
            })}
          </RadioGroup>
          {view.options.length ? (
            <div className="flex min-w-0 flex-wrap items-center justify-end gap-sm">
              {marked != null && !view.closed ? <span className="break-keep text-caption text-muted-foreground" data-phone-answer-hint="true">{t("mission.banner.marked")}</span> : null}
              <Button
                variant={marked != null && !view.closed ? "default" : "secondary"}
                className="min-h-(--size-touch-target)"
                disabled={view.closed || !reachable || marked == null}
                data-phone-choice-send="true"
                onClick={() => marked != null && answerMission(mission, { option: marked + 1 }, view.options[marked]!)}
              >
                {t("mission.banner.answer")}
              </Button>
            </div>
          ) : null}
        </div>
      )}
      {view.reason ? (
        <p
          className={cn("break-keep text-body", view.refused ? "text-mission-failed" : "text-muted-foreground")}
          data-phone-answer-reason={view.reason.kind === "failed" ? view.reason.failure : view.reason.kind}
        >
          {t(reasonKey(view.reason), { device: mission.device_label ?? "" })}
        </p>
      ) : null}
      {error ? <p role="alert" className="break-keep text-body text-destructive" data-phone-answer-error="true">{noticeText(t, error)}</p> : null}
    </section>
  );
}

/** The written answer (B34): one line at the foot of the page, kept when the answer is refused (B35); nothing is sent while the Mac is out of reach (B45). */
function WrittenAnswer({ mission, reachable }: { mission: PhoneMission; reachable: boolean }) {
  const { t } = useInterfaceTranslation();
  const draft = usePhone((s) => s.missionDrafts[mission.id] ?? "");
  const sent = usePhone((s) => answerSentFor(s.missionAnswer, mission.id));
  const pressed = sent?.pressed ?? null;
  const view = answerView(mission, mission.device_label, pressed);
  const blocked = view.closed || !reachable || sent !== null;
  const text = writtenAnswer(draft);
  const left = ANSWER_LIMIT - draft.length;
  return (
    <footer className="phone-safe-bottom shrink-0 border-t border-border bg-background px-lg pt-sm">
      <Composer
        value={draft}
        onChange={(value) => setMissionDraft(mission.id, value)}
        onSubmit={() => { if (text && !blocked) answerMission(mission, { text }, text); }}
        placeholder={t("mobile.mission.replyPlaceholder")}
        ring
        disabled={view.closed}
        away={!reachable}
        sendDisabled={blocked || text.length === 0}
        input={{ maxLength: ANSWER_LIMIT, "aria-label": t("mission.banner.input"), "data-phone-answer-input": "true" }}
        send={{ "data-phone-answer-send": "true" }}
      />
      {left <= 100 ? <p className="pt-xs text-body text-muted-foreground" data-phone-answer-left={left}>{t("mission.banner.left", { count: left })}</p> : null}
    </footer>
  );
}

/**
 * The Views linked to the decision, seen, unseen or closed (PRD
 * mission-human-gate B20): a row opens the 볼 것 of the agent that opened
 * it, where the View opens full screen; a closed one, marked `닫힘`, asks
 * the Mac to open it again first and then opens that 볼 것. One whose agent
 * is closed is listed without a press.
 */
function DecisionViews({ mission, views, reachable }: { mission: PhoneMission; views: PhoneDecisionView[]; reachable: boolean }) {
  const { t } = useInterfaceTranslation();
  const [all, setAll] = useState(false);
  const reopening = usePhone((s) => (s.missionReopen?.mission === mission.id ? s.missionReopen.view : null));
  const busy = usePhone((s) => s.missionReopen !== null);
  const shown = all ? views : views.slice(0, DECISION_VIEWS_SHOWN);
  const more = views.length - shown.length;
  return (
    <div className="flex min-w-0 flex-col" data-phone-decision-views={views.length}>
      <span className="text-body text-muted-foreground">{t("mission.banner.looks", { count: views.length })}</span>
      <ul className="flex min-w-0 flex-col divide-y divide-border">
        {shown.map((view) => {
          const pane = view.pane_id;
          const waiting = reopening === view.view;
          const words = (
            <>
              <span className="min-w-0 flex-1 break-keep text-body">{view.label}</span>
              {/* The phone has no hover, so the mark's words are read out, not hinted. */}
              {waiting ? (
                <span className="shrink-0 text-body text-muted-foreground" data-phone-decision-view-opening="true">{t("mobile.mission.reopen.opening")}</span>
              ) : view.closed ? (
                <span className="shrink-0 text-body text-muted-foreground">{t("mission.banner.closed")}</span>
              ) : view.unseen ? (
                <>
                  <StatusMark mark="look" />
                  <span className="sr-only">{t("agents.mark.look")}</span>
                </>
              ) : null}
              <span className="shrink-0 text-body text-muted-foreground">{t(`mission.banner.by.${view.by}`)}</span>
            </>
          );
          // A device on a build before the row's name (`view`) cannot be asked to open its closed row again.
          const press = !pane || (view.closed && !view.view)
            ? null
            : view.closed
              ? () => reopenMissionView(mission, view)
              : () => openDetail({ device_id: view.device_id, pane_id: pane }, "looks");
          return (
            <li key={view.view} className="min-w-0">
              {press ? (
                <RowButton
                  className="min-h-(--size-touch-target) gap-sm px-0"
                  data-phone-decision-view={view.display_id}
                  disabled={view.closed && (busy || !reachable)}
                  onClick={press}
                >
                  {words}
                </RowButton>
              ) : (
                <span className="flex min-h-(--size-touch-target) min-w-0 items-center gap-sm opacity-(--opacity-dimmed)" data-phone-decision-view={view.display_id}>{words}</span>
              )}
            </li>
          );
        })}
        {more > 0 ? (
          <li>
            <Button variant="text" size="inline" className="min-h-(--size-touch-target) text-body" data-phone-decision-views-more={more} onClick={() => setAll(true)}>
              {t("mission.banner.more", { count: more })}
            </Button>
          </li>
        ) : null}
      </ul>
    </div>
  );
}
