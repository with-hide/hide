// One thread as a row of a list (contract B17, B19, B20; drawings 01, 10, 18): its face (`thread-face.tsx`), and at its
// end how long it has been at work or how long ago it last moved, its line led by where it was opened when that is not
// the room. 개요's `지금` and the 스레드 tab's list draw every thread through it, on the phone too (`size`), so a thread
// reads the same wherever it is listed. A press anywhere opens it.

import { useContext, type ReactNode } from "react";
import { useWordsIn } from "../../automationMarks";
import { whenText } from "../../automationWords";
import { agentProductName } from "../../agentAdapters";
import type { LineFailure } from "../../useThreadPresses";
import { useLimitWords } from "../../deskLimit";
import { rowWords, type LineAsk, type LineWords } from "../../talkLines";
import { lineFaceBot } from "../../botTalk";
import { TalkFace, useTalkNames } from "./bot-talk";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { deskAskLine } from "../../ownAsks";
import type { DeskJob, DeskThreadAsk, DeskThreadProject, DeskThreadRow, Mission } from "../../snapshot";
import { useShellStore } from "../../store";
import { EntryContextMenu } from "../entry-menu";
import { StatusMark } from "../status-mark";
import { RowOverlayButton } from "../ui/row-button";
import { GLANCE_ROW, GlanceSlot } from "./glance-panel";
import { ThreadAutos, ThreadFace, useFaceAction, useThreadFacts, type FaceAction, type ThreadFacts } from "./thread-face";
import { talkAbout } from "../../ask/ask";
import { ThreadMark } from "./thread-mark";
import { unsaidTurn } from "./working-line";
import { AgentMark } from "../../AgentMark";
import { placeName } from "./glance-connections";
import { threadRowMenu, type ThreadRowAction } from "./thread-row-menu";

/** The line of a thread a find's words stand in, and the words, lit in it. */
export type ThreadRowFound = { text: string; term: string };

/** The row as drawn, from what it is given alone: `ThreadRow` reads it from the window's store, the phone from its own. */
export function ThreadRowView({ number, title, mark, logo = null, face = null, words, row, ask, numbered = true, found = null, projects = NO_PROJECTS, action = null, failure = null, size = "desktop", onOpen }: {
  number: number;
  title: string;
  mark: ReactNode;
  /** The logo of the agent that runs it, after its mark (Doop frames 11, 17); none on the phone, whose row is its own size. */
  logo?: ReactNode;
  /** Another bot leading it, whose face stands for its agent's logo, on the phone too (PRD bot-to-bot-talk 3). */
  face?: ReactNode;
  words: LineWords;
  row?: DeskThreadRow;
  ask?: LineAsk | null;
  numbered?: boolean;
  found?: ThreadRowFound | null;
  /** The projects it worked in besides its bot's start folder, named before its end (inventory Q-21). */
  projects?: readonly DeskThreadProject[];
  /** `취소` or `다시 시도`, where the row stands among what goes on now. */
  action?: FaceAction | null;
  failure?: string | null;
  size?: "desktop" | "phone";
  onOpen: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const phone = size === "phone";
  const small = phone ? "text-body" : "text-caption";
  // A Hide & Peek conversation names what it was about, its first picture's name, where projects stand.
  const about = row?.source === "hotkey" ? talkAbout(row) : null;
  return (
    <div className={cn("relative rounded-xs py-xs hover:bg-accent", phone ? "min-h-(--size-touch-target) px-lg" : GLANCE_ROW)} data-desk-thread-row={number} data-desk-thread-row-tone={words.tone}>
      <RowOverlayButton hover={false} aria-label={[title, found?.text ?? words.text, unsaidTurn(t, words)].filter(Boolean).join(", ")} onClick={onOpen} data-desk-thread-row-open="true" />
      <div className="pointer-events-none relative flex min-w-0 flex-col">
        <ThreadFace
          name="desk-thread-row" place={phone ? "phone" : "row"} mark={<GlanceSlot className="h-lh">{mark}</GlanceSlot>} logo={face ?? (phone ? null : logo)} title={title}
          number={numbered ? number : undefined} row={row} ask={ask} says={words} found={found} failure={failure} action={action}
          lead={about ? <span className={cn("min-w-0 truncate rounded-sm bg-secondary px-xs", small)} data-desk-thread-row-about="true">{about}</span> : projects.length > 0 ? <span className={cn("min-w-0 truncate", small)} data-desk-thread-row-projects={projects.length}>{projects.map((project, index) => <span key={project.id} className={cn(project.gone && "opacity-(--opacity-dimmed)")}>{index > 0 ? ", " : null}{project.label}</span>)}</span> : null}
        />
      </div>
    </div>
  );
}

const NO_PROJECTS: readonly DeskThreadProject[] = [];
const NO_WORDS: LineWords = { tone: "ask", text: null, turn: null };

/** What a press on a row does, each for its thread. */
export type ThreadRowPresses = {
  onOpen: (thread: number) => void;
  onMenu: (row: DeskThreadRow, action: ThreadRowAction) => void;
  /** `취소` and `다시 시도`; none where the list only finds a thread. */
  onCancel?: (thread: number) => void;
  onRetry?: (thread: number) => void;
  failure?: LineFailure | null;
};

/** A thread of the window's store as a row; one the store holds only the 내 차례 line of (`ask`) reads from that. */
export function ThreadRow({ thread, row, ask: asked = null, jobs, numbered = true, found = null, projects, presses }: { thread: number; row: DeskThreadRow | null; ask?: DeskThreadAsk | null; jobs: Readonly<Record<string, DeskJob>>; numbered?: boolean; found?: ThreadRowFound | null; projects?: readonly DeskThreadProject[]; presses: ThreadRowPresses }) {
  const { t } = useInterfaceTranslation();
  const { live, ask: held, resting } = useThreadFacts(thread);
  const first = row?.child_work?.missions?.[0] ?? null;
  const mission = useShellStore((s) => (first === null ? null : (s.rest?.missions?.items.find((one) => one.id === first) ?? null)));
  const ask = held ?? asked;
  const open = () => presses.onOpen(thread);
  if (!row) {
    return <ThreadRowView number={thread} title={ask?.title ?? `#${thread}`} mark={<StatusMark mark="turn" />} words={ask ? { ...NO_WORDS, text: deskAskLine(ask, t) } : NO_WORDS} ask={ask} numbered={numbered && !!ask} onOpen={open} />;
  }
  return <HeldRow row={row} ask={ask} live={live} resting={resting} mission={mission} jobs={jobs} numbered={numbered} found={found} projects={projects} presses={presses} />;
}

/**
 * A row's line led by where its thread was opened when that is not the room (mission-168 frame 11): `Hermes에서 · …` for
 * talk from outside, the hotkey's and a terminal's by those names, and `자동화가 열었어요 · …` for an automation's. A line
 * that says the turn its agent runs says the turn alone.
 */
function openedWords(row: DeskThreadRow, words: LineWords, t: ReturnType<typeof useInterfaceTranslation>["t"], resting: string | null, marked: boolean): LineWords {
  if ((words.turn !== null && words.text === null) || row.source === "conversation") return words;
  // An automation's thread at rest says when it wakes next (S17, `쉬는 중 · 다음 10:00`).
  if (resting !== null && words.tone !== "ask" && words.tone !== "stop") return { ...words, text: words.text ? `${resting} · ${words.text}` : resting };
  const named = row.opener.kind === "connection" ? row.opener.name : row.opener.kind === "operator" ? row.opener.from : undefined;
  // An automation's thread the bolt already marks says no `자동화가 열었어요` (round-3 정한 것 16).
  const from = row.source ? t("desk.row.from", { place: placeName({ place: row.source, name: named }, t) }) : row.opener.kind === "automation" && !marked ? t("desk.row.byAutomation") : null;
  return from === null ? words : { ...words, text: words.text ? `${from} · ${words.text}` : from };
}

/** The row of a thread the window holds. */
function HeldRow({ row, ask, live, resting, mission, jobs, numbered, found, projects, presses }: ThreadFacts & { row: DeskThreadRow; mission: Mission | null; jobs: Readonly<Record<string, DeskJob>>; numbered: boolean; found: ThreadRowFound | null; projects?: readonly DeskThreadProject[]; presses: ThreadRowPresses }) {
  const { t, i18n } = useInterfaceTranslation();
  const thread = row.number;
  const action = useFaceAction(row, presses);
  const names = useTalkNames(row, true);
  // Another bot leading it wears that bot's face in place of its agent's logo (PRD bot-to-bot-talk 3, `ThreadListRow` `by`).
  const face = lineFaceBot(row);
  const reads = useContext(ThreadAutos);
  const auto = reads.useAuto(thread);
  const clock = useWordsIn(reads.useZone());
  const rests = auto?.kind === "repeat" && auto.next !== null && row.state === "done" ? t("autoCard.threadResting", { when: whenText(auto.next, clock.now, clock.zone, clock.language, clock.t) }) : null;
  const limit = useLimitWords(row.limit);
  const words = openedWords(row, rowWords(row, { limit, live, ask, resting, mission, agent: agentProductName(row.agent) ?? "", jobs, talk: { names, language: i18n.language } }, t), t, rests, auto !== null);
  return (
    <EntryContextMenu label={t("deskBots.row.menu")} title={row.title} items={() => threadRowMenu(row, t)} onSelect={(picked) => presses.onMenu(row, picked)} data-desk-thread-menu={String(thread)}>
      <ThreadRowView
        number={thread} title={row.title} mark={<ThreadMark row={row} />} face={face !== null ? <span className="flex h-lh shrink-0 items-center"><TalkFace bot={face} row={row} size="line" /></span> : null} logo={row.agent ? <span className="flex h-lh shrink-0 items-center" data-desk-thread-row-agent={row.agent}><AgentMark kind={row.agent} /></span> : null} words={words} row={row} ask={ask} numbered={numbered} found={found} projects={projects} action={action}
        failure={presses.failure?.thread === thread ? presses.failure.text : null} onOpen={() => presses.onOpen(thread)}
      />
    </EntryContextMenu>
  );
}
