// What's new scene for answering on the pane's own sheet: an agent's turn
// ends on two questions, the row under the pane's head says so, and a press
// on 답하기 opens the sheet where the operator is. The first question says why
// it is asked and takes typed words; the second is left to the agent with
// 알아서 해 줘; 보내기 types both into the session as one message, and the agent
// goes on. The sheet is the pane's own (`AskSheet`), drawn from an example,
// and the work is invented, never the operator's.

import { useMemo, useRef } from "react";
import type { Actions } from "../../actions";
import { useInterfaceTranslation } from "../../i18n/translator";
import { sessionAnswers } from "../../deskQuote";
import { AskSheet, type SheetExample } from "../../PaneAskSheet";
import type { PaneAsks } from "../../PaneAskRow";
import { cn } from "../../lib/utils";
import { AgentLogo } from "../agent-logo";
import type { AskLine } from "../open-asks";
import { ScenePointer, usePointerAt } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const ANSWER_SHEET_LOOP_MS = 12_000;
/** The pointer comes to 답하기 and presses it; the sheet opens. */
const POINT = 600;
const OPEN = 1_300;
/** The first answer is typed, letter by letter, and Enter takes it. */
const TYPE = 2_600;
const TYPED = 4_000;
const NEXT = 4_500;
/** 알아서 해 줘 answers the second. */
const LEAVE_POINT = 5_600;
const LEAVE = 6_400;
/** 보내기, and the message in the session. */
const SEND_POINT = 7_000;
const SEND = 7_900;
/** The agent goes on. */
const MOVED = 9_300;
/** The moment a still picture shows: one question answered, the next open with why it is asked. */
export const ANSWER_SHEET_STILL_MS = 5_200;

/** How long the questions have waited, in ms: the second one's line says it. */
const WAITED = 3 * 60_000;

const NONE = () => undefined;
const NO_ACTIONS = {} as Actions;

/** What a sheet reads of a pane that asks `items` and nothing else, none of them put away. */
export function exampleAsks(items: AskLine[], lead: string, more: Partial<PaneAsks> = {}): PaneAsks {
  return {
    band: null, laid: null, open: items, questions: items.length, waiting: [], closed: false, returned: [], asker: null, human: null, lead, behind: null, session: null, sending: false, refused: false, inTerminal: false,
    hold: { lines: items, isAway: () => false, putAway: NONE, bringBack: NONE },
    ...more,
  };
}

export function AnswerSheetScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const scene = useRef<HTMLDivElement>(null);
  const asked = useMemo(() => Date.now() - WAITED, []);
  const beat = at >= MOVED ? "moved" : at >= SEND ? "sent" : at >= OPEN ? "open" : "asked";
  // Each message ends in the question it asks, which is the sentence the sheet lights.
  const asks: AskLine[] = (["1", "2"] as const).map((id) => ({ id, text: t(`whatsNewScene.answerSheet.question${id}`), at_unix_ms: asked }));
  const words = t("whatsNewScene.answerSheet.answer");
  const letters = [...words];
  const typed = letters.slice(0, Math.max(0, Math.ceil(((at - TYPE) / (TYPED - TYPE)) * letters.length))).join("");
  const left = t("openAsks.leaveWords");
  const answered = at >= LEAVE ? 2 : at >= NEXT ? 1 : 0;
  const example: SheetExample = {
    held: {
      drafts: [{ id: "1", question: asks[0]!.text, words: answered > 0 ? words : typed, done: answered > 0 }, ...(answered > 1 ? [{ id: "2", question: asks[1]!.text, words: left, done: true }] : [])],
      current: answered === 0 ? "1" : answered === 1 ? "2" : null,
    },
    messages: Object.fromEntries((["1", "2"] as const).map((id) => [id, `${t(`whatsNewScene.answerSheet.why${id}`)} ${t(`whatsNewScene.answerSheet.question${id}`)}`])),
  };
  const lead = t("openAsks.count", { count: asks.length });
  const target = at >= SEND_POINT ? "[data-pane-answer-send]" : at >= LEAVE_POINT ? "[data-pane-answer-leave]" : at < OPEN ? "[data-scene-reply]" : null;
  const place = usePointerAt(scene, target, { left: 90, top: 10 }, at);
  const pressed = (at >= OPEN && at < OPEN + 500) || (at >= LEAVE && at < LEAVE + 400) || at >= SEND;
  return (
    <div ref={scene} className={cn("relative flex flex-col overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="answer-sheet" data-scene-beat={beat} aria-hidden inert>
      <style>{SCENE_CSS}</style>
      <div className="flex h-(--size-pane-header) shrink-0 items-center gap-sm bg-card px-sm text-caption text-muted-foreground">
        <AgentLogo agent="claude" size="sm" />
        <span className="min-w-0 flex-1 truncate">{t("whatsNewScene.answerSheet.agent")}</span>
      </div>
      <div className="shrink-0 border-b border-hairline bg-card">
        {beat === "open" ? (
          <AskSheet key="sheet" paneId="whats-new" agent={undefined} asks={exampleAsks(asks, lead)} actions={NO_ACTIONS} writing={false} onPutAway={NONE} onClose={NONE} example={example} />
        ) : beat === "asked" ? (
          <div className="flex h-(--size-pane-header) items-center gap-sm px-sm text-caption">
            <span className="shrink-0 font-medium text-open-ask tabular-nums">{lead}</span>
            <span className="min-w-0 flex-1 truncate text-body font-medium">{asks[0]!.text}</span>
            <span className="shrink-0 text-subtle-foreground" data-scene-reply="true">{t("desk.asks.answer")}</span>
          </div>
        ) : (
          <div className="wns-fade flex h-(--size-pane-header) items-center px-sm text-caption text-muted-foreground"><span className="truncate">{t("whatsNewScene.answerSheet.working")}</span></div>
        )}
      </div>
      <div className="min-h-0 flex-1 overflow-hidden px-md py-md font-mono text-caption text-muted-foreground">
        {beat === "sent" || beat === "moved" ? <p className="wns-rise whitespace-pre-wrap text-foreground" data-scene-message="true">{sessionAnswers([{ question: asks[0]!.text, words }, { question: asks[1]!.text, words: left }], t("desk.asks.answered"))}</p> : <p>❯</p>}
        {beat === "moved" ? <p className="wns-rise mt-md" data-scene-went-on="true">● {t("whatsNewScene.answerSheet.next")}</p> : null}
      </div>
      <ScenePointer {...place} shown={(at >= POINT && at < OPEN + 600) || (at >= LEAVE_POINT && at < SEND + 600)} pressed={pressed} />
    </div>
  );
}
