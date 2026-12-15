// One thread as a row of a list (contract B17, B19, B20; drawings 01, 10, 18): its face (`thread-face.tsx`), and at its
// end its number, how long it has been at work or how long ago it last moved. 개요's groups, `모든 스레드` and `외부 대화`
// draw every thread through it, on the phone too (`size`), so a thread reads the same wherever it is listed. A press
// anywhere opens it.

import type { ReactNode } from "react";
import { agentProductName } from "../../agentAdapters";
import type { LineFailure } from "../../useThreadPresses";
import { rowWords, type LineWords } from "../../talkLines";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { deskAskLine } from "../../ownAsks";
import type { DeskJob, DeskThreadAsk, DeskThreadProject, DeskThreadRow, Mission } from "../../snapshot";
import { useShellStore } from "../../store";
import { Elapsed } from "../elapsed";
import { EntryContextMenu } from "../entry-menu";
import { StatusMark } from "../status-mark";
import { RowOverlayButton } from "../ui/row-button";
import { GLANCE_ROW, GlanceSlot } from "./glance-panel";
import { AgoWords } from "./thread-clock";
import { ThreadFace, useFaceAction, useThreadFacts, type FaceAction, type ThreadFacts } from "./thread-face";
import { ThreadMark } from "./thread-mark";
import { threadRowMenu, type ThreadRowAction } from "./thread-row-menu";

/** What stands at a row's end: the thread's `#n`, how long it has been at work, or how long ago it last moved. */
export type ThreadRowEnd = "number" | "worked" | "ago";

/** The line of a thread a find's words stand in, and the words, lit in it. */
export type ThreadRowFound = { text: string; term: string };

/** The row as drawn, from what it is given alone: `ThreadRow` reads it from the window's store, the phone from its own. */
export function ThreadRowView({ number, title, mark, words, at, worked, end, found = null, projects = NO_PROJECTS, action = null, failure = null, size = "desktop", onOpen }: {
  number: number;
  title: string;
  mark: ReactNode;
  words: LineWords;
  /** When it last moved. */
  at: number;
  /** Since when it has been at work, at the end of a row whose `end` is `worked`. */
  worked: number;
  end: ThreadRowEnd;
  found?: ThreadRowFound | null;
  /** The projects it worked in besides its bot's start folder, named before its end (inventory Q-21). */
  projects?: readonly DeskThreadProject[];
  /** `취소` or `다시 시도`, where the row stands among what goes on now. */
  action?: FaceAction | null;
  failure?: string | null;
  size?: "desktop" | "phone";
  onOpen: () => void;
}) {
  const phone = size === "phone";
  const small = phone ? "text-body" : "text-caption";
  return (
    <div className={cn("relative rounded-xs py-xs hover:bg-accent", phone ? "min-h-(--size-touch-target) px-lg" : GLANCE_ROW)} data-desk-thread-row={number} data-desk-thread-row-tone={words.tone}>
      <RowOverlayButton hover={false} aria-label={[title, found?.text ?? words.text].filter(Boolean).join(", ")} onClick={onOpen} data-desk-thread-row-open="true" />
      <div className="pointer-events-none relative flex min-w-0 flex-col">
        <ThreadFace
          name="desk-thread-row" place={phone ? "phone" : "row"} mark={<GlanceSlot className="h-lh">{mark}</GlanceSlot>} title={title}
          says={words} clock={end !== "worked"} found={found} failure={failure} action={action}
          lead={projects.length > 0 ? <span className={cn("min-w-0 truncate", small)} data-desk-thread-row-projects={projects.length}>{projects.map((project, index) => <span key={project.id} className={cn(project.gone && "opacity-(--opacity-dimmed)")}>{index > 0 ? ", " : null}{project.label}</span>)}</span> : null}
          end={<span className={cn("shrink-0 tabular-nums", small)} data-desk-thread-row-end={end}>{end === "number" ? `#${number}` : end === "worked" ? <Elapsed since={worked} /> : <AgoWords at={at} />}</span>}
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
export function ThreadRow({ thread, row, ask: asked = null, jobs, end, found = null, projects, presses }: { thread: number; row: DeskThreadRow | null; ask?: DeskThreadAsk | null; jobs: Readonly<Record<string, DeskJob>>; end: ThreadRowEnd; found?: ThreadRowFound | null; projects?: readonly DeskThreadProject[]; presses: ThreadRowPresses }) {
  const { t } = useInterfaceTranslation();
  const { live, ask: held, resting } = useThreadFacts(thread);
  const first = row?.child_work?.missions?.[0] ?? null;
  const mission = useShellStore((s) => (first === null ? null : (s.rest?.missions?.items.find((one) => one.id === first) ?? null)));
  const ask = held ?? asked;
  const open = () => presses.onOpen(thread);
  if (!row) {
    return <ThreadRowView number={thread} title={ask?.title ?? `#${thread}`} mark={<StatusMark mark="turn" />} words={ask ? { ...NO_WORDS, text: deskAskLine(ask, t) } : NO_WORDS} at={ask?.since_unix_ms ?? 0} worked={ask?.since_unix_ms ?? 0} end="number" onOpen={open} />;
  }
  return <HeldRow row={row} ask={ask} live={live} resting={resting} mission={mission} jobs={jobs} end={end} found={found} projects={projects} presses={presses} />;
}

/** The row of a thread the window holds. */
function HeldRow({ row, ask, live, resting, mission, jobs, end, found, projects, presses }: ThreadFacts & { row: DeskThreadRow; mission: Mission | null; jobs: Readonly<Record<string, DeskJob>>; end: ThreadRowEnd; found: ThreadRowFound | null; projects?: readonly DeskThreadProject[]; presses: ThreadRowPresses }) {
  const { t } = useInterfaceTranslation();
  const thread = row.number;
  const action = useFaceAction(row, presses);
  const words = rowWords(row, { live, ask, resting, mission, agent: agentProductName(row.agent) ?? "", jobs }, t);
  const at = row.moved_at_unix_ms ?? row.last_at_unix_ms;
  return (
    <EntryContextMenu label={t("deskBots.row.menu")} title={row.title} items={() => threadRowMenu(row, t)} onSelect={(picked) => presses.onMenu(row, picked)} data-desk-thread-menu={String(thread)}>
      <ThreadRowView
        number={thread} title={row.title} mark={<ThreadMark row={row} />} words={words} at={ask?.since_unix_ms ?? row.last_at_unix_ms} worked={words.turn?.since ?? at} end={end} found={found} projects={projects} action={action}
        failure={presses.failure?.thread === thread ? presses.failure.text : null} onOpen={() => presses.onOpen(thread)}
      />
    </EntryContextMenu>
  );
}
