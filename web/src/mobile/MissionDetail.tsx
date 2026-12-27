// A mission's page on the phone, one scroller from its head to its foot (mission-184 F1-F8): its title and progress, what it asks,
// and its steps as one flow (`MissionSteps`).

import { CheckIcon, CircleAlertIcon, MessageSquareIcon } from "lucide-react";
import { Fragment, useEffect, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { flushSync } from "react-dom";
import { formatElapsed, useAgo, useElapsed } from "../components/elapsed";
import { GatePlanList } from "../components/mission-gate";
import { MissionDestinationTag } from "../components/mission-options";
import { ProgressCells } from "../components/mission-tone";
import { HeldRowMenu, NetHandBack } from "../components/safety-net-choices";
import { StatusMark } from "../components/status-mark";
import { Button } from "../components/ui/button";
import { RowButton } from "../components/ui/row-button";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { ANSWER_LIMIT, answerView, reasonKey, usePressedAnswer, writtenAnswer, type AnswerView } from "../missionAnswer";
import { STATE_PILL } from "../missionList";
import { headDestinations } from "../missionRepos";
import { DECISION_VIEWS_SHOWN, decisionAnswered, gatesAhead, missionOpen, heldReasonText, heldRowChoices, type HeldRowChoice, safetyNetKey, safetyNetLine, safetyNetUnsettledText, safetyNetWayOut, skipWords } from "../missions";
import { AskChoices } from "./AskChoices";
import { answerMission, askMissionMaterial, goBack, openDetail, reopenMissionView, settleMissionAnswer, settleMissionNet } from "./connection";
import { scrollerOf } from "./keptTop";
import { MissionSteps } from "./MissionSteps";
import { Unfold } from "../components/ui/unfold";
import { Composer, PageHead, SectionHead } from "./layout";
import { ConnectionLine } from "./OfflineText";
import { phoneCells, phoneSteps, progress } from "./missionModel";
import { holdField } from "./viewport";
import { useThreadBot } from "./parts";
import type { MissionHeldNode, MissionSafetyNet, MissionSkip } from "../snapshot";
import { noticeText, rowOpens, type PhoneDecisionView, type PhoneMission } from "./protocol";
import { agentOf, answerSentFor, missionOf, openThread, outOfReach, setMissionDraft, setMissionFold, usePhone } from "./store";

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
  const conductorRow = usePhone((s) => open && !mission.conductor.present ? null : agentOf(s.groups, mission.conductor.agent, s.folded));
  // Only a present thread Conductor opens, as on the desktop's map. Older Macs put its address on the agent row.
  const thread = (mission.conductor.present ? mission.conductor.thread : null) ?? (conductorRow ? rowOpens(conductorRow) : null);
  const bot = useThreadBot(thread);
  const agent = conductorRow ? mission.conductor.agent : null;
  const onConductor = thread && bot ? () => openThread(bot.id, thread.thread) : agent ? () => openDetail(agent) : null;
  const asking = open && mission.decision !== null;
  const net = open ? (mission.safety_net ?? null) : null;
  // What the page asks, for the bar over the steps: an answer on its way asks nothing more.
  const asks = asking && !decisionAnswered(mission) ? t("mobile.mission.decision") : net ? safetyNetLine(net, t) : null;
  const cells = phoneCells(mission, t);
  const cards = useRef<HTMLDivElement>(null);
  useStillUnder(cards);
  return (
    // The page keeps what is read in place itself (`useStillUnder`), which a WebKit does not.
    <main className="flex min-h-full flex-col [overflow-anchor:none]" data-phone-mission-page={mission.id}>
      <PageHead
        large
        back={{ label: t("mobile.tab.missions"), onClick: goBack, tag: "missions" }}
        title={<span data-phone-mission-title="true">{mission.title}</span>}
        asks={asks}
        under={<ConnectionLine className="px-lg" />}
        line={<HeadLine mission={mission} />}
        action={onConductor ? (
          <Button variant="ghost" size="icon" className="size-(--size-touch-target)" aria-label={`${t("mobile.mission.chat")} · ${thread && bot ? `${bot.name} #${thread.thread}` : t("mission.conductor")}`} onClick={onConductor} data-phone-mission-chat="true">
            <MessageSquareIcon aria-hidden="true" className="size-(--size-icon-lg)" />
          </Button>
        ) : null}
      >
        {cells.length > 0 ? <div className="flex pt-md"><ProgressCells tones={cells} size="head" className="h-(--size-mission-step-h) gap-xs" /></div> : null}
      </PageHead>
      <div className={cn("flex min-w-0 flex-1 flex-col", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim}>
        <div ref={cards} className="flex min-w-0 flex-col" data-phone-mission-cards="true">
          {asking ? <DecisionCard mission={mission} reachable={!dim} /> : null}
          {net ? <SafetyNet key={safetyNetKey(net)} mission={mission} net={net} onConductor={onConductor} /> : null}
          <NetRefusal mission={mission} />
          {/* Where the operator will look, over a plan that waits for approval, as the desktop's map lists it (PRD mission-human-gate B1, B13). */}
          <GatePlanList nodes={mission.status === "planning" ? gatesAhead(mission) : []} className="px-xl pb-lg" />
        </div>
        <MissionSteps mission={mission} />
        <Decided mission={mission} />
        <div className="phone-safe-bottom shrink-0" />
      </div>
    </main>
  );
}

/**
 * The line under the title: how many steps of how many are done, then where the results go while a step lands there, as the desktop's
 * head names it (PRD mission-destination D-18, D-38, B17), and for a closed mission when it closed and how long it took. A word leads it
 * only where the count does not say it: a cancelled mission, one whose steps stayed on the Mac, or one nobody conducts. Several
 * repositories' branches stand on rows of their own (PRD mission-multi-repo D-18).
 */
function HeadLine({ mission }: { mission: PhoneMission }) {
  const { t } = useInterfaceTranslation();
  const { done, total } = progress(mission);
  const open = missionOpen(mission);
  const omitted = (mission.nodes_omitted ?? 0) > 0;
  const word = open ? (mission.conductor.present ? null : t("mission.noConductor")) : omitted || mission.status === "cancelled" ? t(STATE_PILL[mission.status]) : null;
  const destinations = headDestinations(mission);
  const named = destinations.some((to) => to.repo != null);
  const parts: { key: string; part: ReactNode }[] = [
    ...(word ? [{ key: "word", part: <span data-phone-mission-state={open ? "conductor" : mission.status}>{word}</span> }] : []),
    ...(omitted || total === 0 ? [] : [{ key: "count", part: <span data-phone-mission-progress={`${done}/${total}`}>{done === total ? t("mobile.mission.allDone", { count: total }) : t("mobile.mission.progress", { done, count: total })}</span> }]),
    ...(named ? [] : destinations.map((to) => ({ key: to.key, part: <span data-mission-destination={to.branch}>{t("mobile.mission.goesTo", { branch: to.branch })}</span> }))),
    ...(open || mission.closed_at_unix_ms == null ? [] : [{ key: "closed", part: <Closed mission={mission} at={mission.closed_at_unix_ms} /> }]),
  ];
  return (
    <>
      <p className="break-keep">{parts.map(({ key, part }, index) => <Fragment key={key}>{index > 0 ? " · " : null}{part}</Fragment>)}</p>
      {named ? (
        <div className="flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xxs pt-xxs" data-phone-mission-destinations={destinations.length}>
          {destinations.map((to) => <MissionDestinationTag key={to.key} branch={to.branch} repo={to.repo} touch wide className="border-none px-none text-caption" />)}
        </div>
      ) : null}
    </>
  );
}

/** When a mission closed and how long it took from its start: `어제 · 12시간 걸림`. */
function Closed({ mission, at }: { mission: PhoneMission; at: number }) {
  const { t, i18n } = useInterfaceTranslation();
  const ago = useAgo(at);
  const took = mission.started_at_unix_ms == null ? null : t("mission.elapsed.total", { elapsed: formatElapsed(requireInterfaceLanguage(i18n.language), at - mission.started_at_unix_ms) });
  return <span data-phone-mission-closed="true">{[ago, took].filter(Boolean).join(" · ")}</span>;
}

/**
 * Keeps what is read under `box` where it is when the box, out of sight above, grows or shrinks: a question that comes while a person
 * reads the steps is told by the page's bar and moves no step. Out of sight is under that bar, the page's header. A box still in sight
 * moves what is under it, as anything opening does.
 */
function useStillUnder(box: RefObject<HTMLElement | null>) {
  /** The box as it last stood: its height, where on the screen it ended, and how far the page was scrolled then. */
  const last = useRef<{ height: number; foot: number; top: number } | null>(null);
  useLayoutEffect(() => {
    const element = box.current;
    const scroller = element && scrollerOf(element);
    const bar = element?.closest("main")?.querySelector("header");
    if (!element || !scroller || !bar) return;
    const settle = () => {
      const before = last.current;
      if (before && before.height !== element.offsetHeight && before.foot <= bar.getBoundingClientRect().bottom) {
        // From where it ends now, not by what it grew: a page grown shorter may have been scrolled back to its new end already. A whole
        // pixel, which a WebKit would cut it down to.
        scroller.scrollTop = Math.round(scroller.scrollTop + element.getBoundingClientRect().bottom - before.foot);
      }
      last.current = { height: element.offsetHeight, foot: element.getBoundingClientRect().bottom, top: scroller.scrollTop };
    };
    const scrolled = () => {
      const before = last.current;
      const top = scroller.scrollTop;
      // A scroll is told of a frame later, when the box may have changed since: it ended as much higher as the page went, before that.
      // A page the box left too short is put back to its new end by the browser, which is no scroll of the person's.
      const cut = before && element.offsetHeight < before.height && top < before.top && top >= scroller.scrollHeight - scroller.clientHeight - 1;
      if (before && !cut) last.current = { ...before, foot: before.foot - (top - before.top), top };
      settle();
    };
    settle();
    window.addEventListener("scroll", scrolled, { capture: true, passive: true });
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(settle);
    observer?.observe(element);
    return () => {
      window.removeEventListener("scroll", scrolled, { capture: true });
      observer?.disconnect();
    };
  }, [box]);
}

/** The card the page asks in: a fill of its own over the steps, with no line around it. */
const CARD = "mx-lg mb-lg flex min-w-0 flex-col gap-sm rounded-xl bg-card p-lg";
/** The card's first line, what it is about after the operator's turn mark. */
const CARD_HEAD = "flex min-w-0 items-center gap-sm text-micro font-semibold text-mission-hold";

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
    <section className={CARD} data-phone-safety-net={net.conductor_present ? "present" : "absent"}>
      <p className={CARD_HEAD}>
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
  return error ? <p role="alert" className="break-keep px-xl pb-lg text-body text-destructive" data-phone-safety-net-error="true">{noticeText(t, error)}</p> : null;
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
    <section className="px-xl pt-lg" data-phone-mission-decided={unfolded ? "open" : "folded"}>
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
 * The decision (B34, B35): the step it stopped, the question, why it matters, what there is to look at, and the Conductor's choices, the
 * recommended one saying so and none marked. As on the desktop's card a press only marks a choice, and `답하기` sends it (PRD
 * mission-human-gate D-19, B19). Under them, quiet, asking for something to look at and `직접 답하기`, which opens the field for words of
 * one's own. Answered and on its way it is one line; a delivery not confirmed or not readable, and a refusal in the desktop's words,
 * keep the question over them, and what was written stays.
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
  const [picked, setPicked] = useState<{ key: number; id: string } | null>(null);
  // What was pressed shows until the core answers for it, refuses it, or asks something else (B26).
  usePressedAnswer(mission, pressed, view, settleMissionAnswer);
  const refusals = (
    <>
      {view.reason ? (
        <p className={cn("break-keep text-body", view.refused ? "text-mission-failed" : "text-muted-foreground")} data-phone-answer-reason={view.reason.kind === "failed" ? view.reason.failure : view.reason.kind}>
          {t(reasonKey(view.reason), { device: mission.device_label ?? "" })}
        </p>
      ) : null}
      {error ? <p role="alert" className="break-keep text-body text-destructive" data-phone-answer-error="true">{noticeText(t, error)}</p> : null}
    </>
  );
  // On its way to the Conductor the answer asks nothing more; an unconfirmed or failed delivery brings the question back.
  if (view.sent && (view.sent.line === "delivered" || view.sent.line === null)) {
    return (
      <section aria-label={mission.decision ?? undefined} className={CARD} data-phone-decision={view.sent.state ?? "answered"} data-phone-decision-tone="sent">
        {/* One line; an answer that has not left yet is whole, on a second line where one is too narrow, since what holds it is what the operator acts on. */}
        <p className="flex min-w-0 items-start gap-sm text-caption text-muted-foreground" data-phone-answer-sent={view.sent.state ?? "answered"}>
          <span className="flex h-lh shrink-0 items-center"><CheckIcon aria-hidden="true" className="size-(--size-icon) text-mission-done" /></span>
          {view.sent.state === "waiting" ? <span className="min-w-0 break-keep">{view.sent.text} · {t(view.sent.word)}</span> : (
            <>
              <span className="min-w-0 truncate">{view.sent.text}</span>
              {view.sent.word ? <span className="shrink-0">· {t(view.sent.word)}</span> : null}
            </>
          )}
        </p>
        {refusals}
      </section>
    );
  }
  return (
    <section aria-label={mission.decision ?? undefined} className={CARD} data-phone-decision={view.sent?.state ?? (view.closed ? "closed" : "open")} data-phone-decision-tone="turn">
      <p className={CARD_HEAD}>
        <StatusMark mark="turn" />
        <span className="min-w-0 break-keep">{stopped ? stopped.title : t("mobile.mission.decision")}</span>
      </p>
      <p className="break-keep text-title font-semibold leading-snug text-foreground" data-phone-question="true">{mission.decision}</p>
      {question?.why ? <p className="break-keep text-micro text-muted-foreground">{question.why}</p> : null}
      {mission.decision_views?.length ? <DecisionViews mission={mission} views={mission.decision_views} reachable={reachable} /> : null}
      {view.sent ? (
        // Typed without the terminal confirming it, or waiting on a Conductor session Hide cannot read: it is not delivered.
        <div className="flex min-w-0 flex-col gap-xs text-body" data-phone-answer-sent={view.sent.line === "unconfirmed" ? "unconfirmed" : "waiting"}>
          <p className="flex min-w-0 items-start gap-xs">
            <CircleAlertIcon aria-hidden="true" className={cn("mt-xxs size-(--size-icon) shrink-0", view.sent.line === "unconfirmed" ? "text-mission-hold" : "text-mission-failed")} />
            <span className="min-w-0 break-keep font-semibold">{view.sent.text}</span>
          </p>
          <p className={cn("break-keep", view.sent.line === "unconfirmed" ? "text-mission-hold" : "text-mission-failed")}>{t(view.sent.word)}</p>
          {view.sent.line === "unconfirmed" ? (
            <Button variant="secondary" className="min-h-(--size-touch-target) self-start" disabled={view.unreachable || !reachable || sent !== null} data-phone-resend="true" onClick={() => answerMission(mission, { resend: true }, view.sent!.text)}>
              {t("mission.banner.resend")}
            </Button>
          ) : null}
        </div>
      ) : (
        <>
          <AskChoices
            size="phone"
            name={mission.decision ?? ""}
            choices={view.options.map((label, index) => ({ id: String(index + 1), label, note: null, recommended: view.recommend === index + 1 }))}
            picked={picked?.key === view.key ? picked.id : null}
            disabled={view.closed || !reachable}
            answer={{ disabled: view.closed || !reachable, onAnswer: (id) => answerMission(mission, { option: Number(id) }, view.options[Number(id) - 1]!) }}
            onPick={(id) => setPicked({ key: view.key, id })}
          />
          <OwnWords mission={mission} view={view} reachable={reachable} />
        </>
      )}
      {refusals}
    </section>
  );
}

/**
 * What stands quiet under the choices: `자료 요청` while nothing is linked to look at, once per question and never holding the answer back,
 * and `직접 답하기`, which opens the written answer (B34). The field stands open from the start where there is no choice to press or where
 * words are left from before; it is kept when the answer is refused (B35), and nothing is sent while the Mac is out of reach (B45).
 */
function OwnWords({ mission, view, reachable }: { mission: PhoneMission; view: AnswerView; reachable: boolean }) {
  const { t } = useInterfaceTranslation();
  const draft = usePhone((s) => s.missionDrafts[mission.id] ?? "");
  const sent = usePhone((s) => answerSentFor(s.missionAnswer, mission.id));
  const [opened, setOpened] = useState(draft !== "");
  const field = useRef<HTMLInputElement>(null);
  // While it is written in, the question over it stays in sight.
  const held = useRef<(() => void) | null>(null);
  const letGo = () => { held.current?.(); held.current = null; };
  useEffect(() => letGo, []);
  const open = opened || view.options.length === 0;
  const blocked = view.closed || !reachable || sent !== null;
  const text = writtenAnswer(draft);
  const left = ANSWER_LIMIT - draft.length;
  const material = !mission.decision_views?.length && mission.question;
  const quiet = "min-h-(--size-touch-target) px-md text-micro text-muted-foreground";
  return (
    <div className="flex min-w-0 flex-col">
      <div className="flex min-w-0 flex-wrap items-center justify-center empty:hidden">
        {!material ? null : material.material_asked ? (
          <p className="flex min-h-(--size-touch-target) items-center gap-xs px-md text-micro text-muted-foreground" data-phone-material="asked">
            <CheckIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-mission-done" />
            {t("mission.banner.asked")}
          </p>
        ) : (
          // The phone has no hover, so a screen reader is told why to ask.
          <Button variant="text" size="inline" className={quiet} aria-description={t("mission.banner.askHint")} disabled={view.closed || view.unreachable || !reachable} data-phone-material="ask" onClick={() => askMissionMaterial(mission)}>
            {t("mission.banner.ask")}
          </Button>
        )}
        {open ? null : (
          <Button
            variant="text" size="inline" className={quiet} disabled={view.closed || !reachable} data-phone-answer-own="true"
            onClick={() => {
              // An iPhone opens its keyboard only for a field focused within the press itself.
              flushSync(() => setOpened(true));
              field.current?.focus();
            }}
          >
            {t("mobile.mission.own")}
          </Button>
        )}
      </div>
      <Unfold open={open}>
        <div className="pt-xs">
          <Composer
            value={draft}
            onChange={(value) => setMissionDraft(mission.id, value)}
            onSubmit={() => { if (text && !blocked) answerMission(mission, { text }, text); }}
            placeholder={t("mobile.mission.replyPlaceholder")}
            ring
            disabled={view.closed}
            away={!reachable}
            sendDisabled={blocked || text.length === 0}
            input={{
              ref: field,
              onFocus: ({ currentTarget }) => {
                const scroller = scrollerOf(currentTarget);
                const bar = currentTarget.closest("main")?.querySelector("header");
                letGo();
                if (scroller && bar) held.current = holdField(currentTarget, scroller, bar);
              },
              onBlur: letGo,
              maxLength: ANSWER_LIMIT, "aria-label": t("mission.banner.input"), "data-phone-answer-input": "true",
            }}
            send={{ "data-phone-answer-send": "true" }}
          />
          {left <= 100 ? <p className="pt-xs text-body text-muted-foreground" data-phone-answer-left={left}>{t("mission.banner.left", { count: left })}</p> : null}
        </div>
      </Unfold>
    </div>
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
