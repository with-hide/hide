import { CircleAlertIcon, PauseIcon, TriangleAlertIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import type { Actions } from "./actions";
import { Button } from "./components/ui/button";
import { Textarea } from "./components/ui/textarea";
import type { MessageKey } from "./i18n/catalogs";
import { useInterfaceTranslation } from "./i18n/client";
import { composingKey } from "./keys";
import { canSendNow, HOLD_WORD } from "./missionAnswer";
import type { Mission, MissionHalt, MissionHaltPlan } from "./snapshot";

// The operator's stop of a whole mission (operator decision 2026-12-24;
// hide-private docs/missions-stop.md): `모두 멈추기` in a
// running mission's head, and, while everyone rests, the box in its place
// that asks what to change. The core holds the stop, names who could not be
// stopped and hands the words to the Conductor (`MissionView::halt`); this
// words and draws it, and keeps only what is being written.

/** The most characters of what the operator changes (`mission_halt::WORDS_LIMIT`), counted in UTF-16 units so the field never lets past what the core refuses. */
export const WORDS_LIMIT = 2_000;
/** How few characters are left when the count shows. */
const WORDS_LEFT_SHOWN = 100;

/** `모두 멈추기` in the head of a mission at work, and again while its Conductor changes the plan. */
export function HaltButton({ mission, onStop }: { mission: Mission; onStop: () => void }) {
  const { t } = useInterfaceTranslation();
  if (mission.status !== "running" || (mission.halt && mission.halt.stage.at !== "planning")) return null;
  return (
    <Button size="sm" variant="secondary" className="shrink-0" onClick={onStop} data-mission-halt-stop={mission.id}>
      <PauseIcon aria-hidden="true" />
      {t("mission.halt.stop")}
    </Button>
  );
}

const PLAN_WORD: Record<MissionHaltPlan, MessageKey> = {
  conductor: "mission.halt.plan.conductor",
  question: "mission.halt.plan.question",
  error: "mission.halt.plan.error",
  limit: "mission.halt.plan.limit",
  interrupted: "mission.halt.plan.interrupted",
  gone: "mission.halt.plan.gone",
  end: "mission.halt.plan.end",
};

/**
 * Under a stopped mission's head: the box that asks what to change, where its
 * words stand on their way, or, once the Conductor has them, what the others
 * wait on. `focus` puts the keyboard in the box, for the window whose press
 * stopped the mission and no other.
 */
export function HaltBox({ mission, actions, focus, onFocus }: { mission: Mission; actions: Actions; focus: boolean; onFocus: () => void }) {
  const { t } = useInterfaceTranslation();
  const halt = mission.halt;
  if (!halt) return null;
  const { stage } = halt;
  const moving = <Moving halt={halt} mission={mission} actions={actions} />;
  if (stage.at === "planning") {
    const stuck = stage.waits_on !== "conductor" && stage.waits_on !== "end";
    return (
      <Frame at="planning">
        <p className="flex min-w-0 items-start gap-xs text-body" data-mission-halt-plan={stage.waits_on}>
          {stuck ? <span className="flex h-lh shrink-0 items-center"><CircleAlertIcon aria-hidden="true" className="size-(--size-icon-sm) text-muted-foreground" /></span> : null}
          <span className="min-w-0 break-keep text-muted-foreground">{t(PLAN_WORD[stage.waits_on])}</span>
        </p>
        {halt.unsent ? <p className="min-w-0 break-keep text-caption text-muted-foreground" data-mission-halt-unsent="true">{t("mission.halt.unsent", { words: halt.unsent })}</p> : null}
        {moving}
      </Frame>
    );
  }
  if (stage.at === "telling") {
    const unconfirmed = stage.state === "unconfirmed";
    const word = !stage.state ? "mission.halt.told" : unconfirmed ? "mission.banner.unconfirmed" : stage.state === "waiting" ? HOLD_WORD[stage.hold ?? "other"] : "mission.banner.reading";
    return (
      <Frame at="telling">
        <p className="min-w-0 break-keep text-body" data-mission-halt-words="true">{stage.words}</p>
        <div className="flex min-w-0 flex-wrap items-center gap-sm">
          <span className="min-w-0 flex-1 truncate text-caption text-muted-foreground" data-mission-halt-delivery={stage.state ?? "thread"}>{t(word)}</span>
          {unconfirmed ? (
            <Button size="sm" variant="secondary" onClick={() => actions.goOnMission(mission.id, halt.key, stage.words)} data-mission-halt-resend="true">{t("mission.banner.resend")}</Button>
          ) : null}
          {canSendNow(stage.state, stage.hold) ? (
            <Button size="sm" variant="ghost" onClick={() => actions.answerMission(mission.id, halt.key, { now: true })} data-mission-halt-now="true">{t("mission.banner.now")}</Button>
          ) : null}
          <Button
            size="sm" variant="ghost" data-mission-halt-rewrite="true"
            onClick={() => actions.haltMission(mission.id)}
          >
            {t("mission.halt.rewrite")}
          </Button>
        </div>
        {moving}
      </Frame>
    );
  }
  return <Ask key={halt.key} mission={mission} halt={halt} actions={actions} focus={focus} onFocus={onFocus} moving={moving} />;
}

/** What asks what to change: it starts with the words no turn of the Conductor's took, which the core keeps for every window. */
function Ask({ mission, halt, actions, focus, onFocus, moving }: { mission: Mission; halt: MissionHalt; actions: Actions; focus: boolean; onFocus: () => void; moving: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const [draft, setDraft] = useState(halt.unsent ?? "");
  // An agent the doorbell does not ring takes no words from here, and with no Conductor nobody reads them: everyone can still go on.
  const writes = mission.conductor.present && mission.conductor.takes_answers;
  const goOn = () => {
    actions.goOnMission(mission.id, halt.key, writes ? draft : "");
  };
  const left = WORDS_LIMIT - draft.length;
  return (
    <Frame at="stopped">
      {writes ? (
        <label className="flex min-w-0 flex-col gap-xs">
          <span className="text-body text-muted-foreground">{t("mission.halt.ask")}</span>
          <Textarea
            bare
            autoFocus={focus}
            onFocus={onFocus}
            rows={1}
            className="field-sizing-content max-h-(--size-start-text-max) min-h-(--size-control)"
            maxLength={WORDS_LIMIT}
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={(event) => {
              // Enter sends what is written, as every box of words here does; an empty box goes on by its button alone.
              if (event.key !== "Enter" || event.shiftKey || composingKey(event) || !draft.trim()) return;
              event.preventDefault();
              goOn();
            }}
            data-mission-halt-input="true"
          />
        </label>
      ) : (
        <p className="min-w-0 break-keep text-body text-muted-foreground" data-mission-halt-talk="true">{t(mission.conductor.present ? "mission.halt.talk" : "mission.halt.plan.gone")}</p>
      )}
      {halt.failed ? (
        <p className="min-w-0 break-keep text-caption text-mission-failed" data-mission-halt-failed={halt.failed}>{t(`mission.banner.failed.${halt.failed}`)}</p>
      ) : null}
      {moving}
      <div className="flex min-w-0 items-center gap-sm">
        <span className="min-w-0 flex-1 truncate text-caption text-muted-foreground">{t("mission.halt.kept")}</span>
        {left <= WORDS_LEFT_SHOWN ? <span className="shrink-0 text-caption text-muted-foreground tabular-nums">{t("mission.banner.left", { count: left })}</span> : null}
        <Button size="sm" onClick={goOn} data-mission-halt-go-on="true">{t("mission.halt.goOn")}</Button>
      </div>
    </Frame>
  );
}

/** The box itself, in the head's own column; the one that asks takes the keyboard's ring while it is written in. */
function Frame({ at, children }: { at: "stopped" | "telling" | "planning"; children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  return (
    <div
      role="group"
      aria-label={t("mission.halt.ask")}
      className="mx-md mb-sm flex min-w-0 flex-col gap-sm rounded-md border border-border bg-card px-md py-sm focus-within:border-ring focus-within:ring-1 focus-within:ring-ring"
      data-mission-halt={at}
    >
      {children}
    </div>
  );
}

/** The agents not at rest under the stop, each with why, and one press that tries them again. */
function Moving({ halt, mission, actions }: { halt: MissionHalt; mission: Mission; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  if (halt.moving.length === 0) return null;
  // Work left in the background takes no key, so a press would change nothing for it.
  const again = halt.stage.at === "stopped" && halt.moving.some((agent) => agent.why !== "background");
  return (
    <div className="flex min-w-0 items-start gap-sm" data-mission-halt-moving={halt.moving.length}>
      <ul className="flex min-w-0 flex-1 flex-col gap-xxs text-caption">
        {halt.moving.map((agent) => (
          <li key={agent.agent_id} className="flex min-w-0 items-center gap-xs" data-mission-halt-agent={agent.why}>
            <TriangleAlertIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-warning" />
            <Button variant="text" size="inline" className="min-w-0 shrink truncate text-caption text-foreground" title={agent.name} onClick={() => actions.openAgent(agent.pane_id)}>
              {agent.conductor ? t("mission.conductor") : agent.name}
            </Button>
            <span className="min-w-0 shrink-0 text-muted-foreground">· {t(`mission.halt.moving.${agent.why}`)}</span>
          </li>
        ))}
      </ul>
      {again ? <Button size="sm" variant="ghost" className="shrink-0" onClick={() => actions.haltMission(mission.id)} data-mission-halt-again="true">{t("mission.halt.again")}</Button> : null}
    </div>
  );
}
