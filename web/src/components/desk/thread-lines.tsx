// The threads started from one message of a bot's conversation, each one line under it (contract B5; drawing 00): a
// branch that grows out of the message's words and turns into it, its status mark, its agent's logo, title, `#n`, pull
// request mark, its replies and how long ago, what it does or says now, and the way on at its end. The whole line
// opens the thread at the right. A new thread not sent yet is a dashed line with the words written so far. The core
// decides a thread's state and mark; `talkLines.ts` says what the line reads from them.

import { ChevronRightIcon, CircleDashedIcon } from "lucide-react";
import { createContext, memo, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { agentProductName } from "../../agentAdapters";
import { AgentMark } from "../../AgentMark";
import { useAgentLogosShown } from "../../agentLogoMode";
import { startBox, unsentDraft, type ThreadStart } from "../../deskBoxes";
import { useTrayNames, wireMentions } from "../../deskComposer";
import { namedText } from "../../deskQuote";
import { useLimitWords } from "../../deskLimit";
import { lineWords, overWork, shownLines, type LineAsk } from "../../talkLines";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { LiveTurnFacts } from "../../desk";
import type { DeskJob, DeskThreadRow, SessionPull } from "../../snapshot";
import { sameData, useSteady } from "../../steady";
import { useUiStore } from "../../ui";
import type { LineFailure } from "../../useThreadPresses";
import { RAIL_ELBOW } from "../agent-tree";
import { FoundWash } from "../conversation/found-wash";
import { MessageSide } from "../conversation/thread-message";
import type { RailSize } from "../conversation/rail";
import { EntryContextMenu } from "../entry-menu";
import { AgentPrMark } from "../pr-mark";
import { Button } from "../ui/button";
import { RowOverlayButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { askSaidBelow, ThreadChildWork, useStandingWork, type ChildWorkActions, type RowPulls } from "./thread-child-work";
import { ThreadFace, useFaceAction, useThreadFacts } from "./thread-face";
import { ThreadMark } from "./thread-mark";
import { TalkFace, useTalkNames } from "./bot-talk";
import { lineFaceBot } from "../../botTalk";
import { threadRowMenu, type ThreadRowAction } from "./thread-row-menu";
import { unsaidTurn, WorkingLine } from "./working-line";

/** What a press on a line does, each for its thread; the phone has no menu and takes nothing back, so it gives neither. */
export type ThreadLineActions = {
  onOpen: (thread: number) => void;
  /** `취소` on one waiting for a seat. */
  onCancel?: (thread: number) => void;
  /** `다시 시도` on one whose answer did not finish. */
  onRetry?: (thread: number) => void;
  onMenu?: (row: DeskThreadRow, action: ThreadRowAction) => void;
  /** Where the lines of its missions and sessions press to. */
  child: (thread: number) => ChildWorkActions;
  pulls: RowPulls;
};

const NO_PULLS: readonly SessionPull[] = [];
const NO_MISSIONS: readonly string[] = [];

/**
 * What the screen knows of a line's thread beside its row: its agent's turn now, and its 내 차례 line, read or not. `mission` is
 * what its mission does now in one line, where the screen draws that in place of the mission's own line (the phone, drawing 14).
 */
type LineFacts = { live: LiveTurnFacts | null; ask: LineAsk | null; resting: LineAsk | null; mission?: string | null };

/** Where the lines read what their rows do not carry, each a hook over one store: the window's, or the phone's, whose screen provides its own. */
export type ThreadLineSource = {
  size: RailSize;
  useFacts: (thread: number) => LineFacts;
  /** A new thread's words so far, and how many files its box holds. */
  useDraft: (start: ThreadStart) => { words: string; files: number };
  /** Whether a line draws its agent's logo: the window's view mode (`agentLogoMode.ts`); the phone always draws it, as its rows do. */
  useLogos: () => boolean;
};

/** The window's stores, which the desktop's conversation reads. */
const WINDOW_LINES: ThreadLineSource = {
  size: "desktop",
  useFacts: useThreadFacts,
  // Read from its own box, so a key draws this line alone.
  useDraft: (start) => {
    const key = startBox(start);
    const draft = useUiStore((s) => (s.deskBoxes[key] ? unsentDraft(s.deskBoxes[key]) : null));
    const kept = useUiStore((s) => s.deskBoxes[key]?.kept.length ?? 0);
    const files = useTrayNames(key);
    return { words: draft ? namedText(draft.text, wireMentions(draft.mentions)) : "", files: (files === "" ? 0 : files.split("\n").length) + kept };
  },
  useLogos: useAgentLogosShown,
};

export const ThreadLineReads = createContext<ThreadLineSource>(WINDOW_LINES);

/** Where the first line's branch leaves the words: clear at the top, whole a little below. */
const OUT_OF_WORDS = "[mask-image:linear-gradient(to_bottom,transparent,currentColor_calc(var(--spacing-xs)+var(--spacing-xxs)))]";

/**
 * A line's frame: the branch down from the message's words, turning at its title's middle with the agent tree's corner
 * and running on to the state's mark, above the line's fill, then on to the next one (`last` ends it); the first grows
 * out of the words, its upright pieces faint where they leave them, so its turn is never cut at the rail (operator
 * 2026-12-18, a turn stopping short of the mark read as broken). Then
 * the line itself, pressed whole behind what it holds; the one open at the right stands on a hovered line's fill inside
 * an edge, with no colour, since lime there read as a second focus in the conversation (operator 2026-12-18).
 * Under the operator's own bubble a line has no branch and no edge (Doop frame 23 section 3, A): it stands right under
 * the bubble at the right, the one open at the right on the fill alone, its title (my words) in its name and its hint.
 */
function LineFrame({ first, last, selected, label, onOpen, arrived = false, children, ...data }: { first: boolean; last: boolean; selected: boolean; label: string; onOpen: () => void; arrived?: boolean; children: ReactNode } & Record<`data-${string}`, string | number | undefined>) {
  const [lit, setLit] = useState(arrived);
  const phone = useContext(ThreadLineReads).size === "phone";
  const right = useContext(MessageSide) === "right";
  const turn = first ? "h-[calc(var(--spacing-sm)+var(--spacing-xxs)+var(--spacing-xs)+var(--size-hairline)+var(--size-icon-lg)/2)]" : "h-[calc(var(--spacing-xs)+var(--size-hairline)+var(--size-icon-lg)/2)]";
  const press = <RowOverlayButton hover={false} aria-label={label} aria-current={selected ? "true" : undefined} className="rounded-sm" onClick={onOpen} data-desk-line-open="true" />;
  return (
    <div className={cn("group/line flex min-w-0", arrived && "motion-safe:animate-line-arrive")} data-desk-line-side={right ? "right" : undefined} {...data}>
      {right ? null : (
        <span aria-hidden="true" className={cn("pointer-events-none relative z-1 w-lg shrink-0 opacity-(--opacity-secondary)", first && "-mt-[calc(var(--spacing-sm)+var(--spacing-xxs))]")} data-desk-line-branch="true">
          {last ? null : <span className={cn("absolute inset-y-0 left-0 w-(--size-hairline) bg-lineage-rail", first && OUT_OF_WORDS)} />}
          <span className={cn("absolute top-0 left-0 w-[calc(var(--spacing-lg)+var(--spacing-xs)+var(--spacing-xxs))]", turn, RAIL_ELBOW, first && OUT_OF_WORDS)} />
        </span>
      )}
      <div className={cn("relative isolate min-w-0 flex-1 rounded-sm py-[calc(var(--spacing-xs)+var(--size-hairline))] pr-sm pl-xs", phone && "min-h-(--size-touch-target)", selected ? cn("bg-accent", !right && "ring-1 ring-border ring-inset") : "hover:bg-accent")} data-desk-line-selected={selected ? "true" : undefined}>
        {lit ? <span className="motion-reduce:hidden"><FoundWash press={1} onEnd={() => setLit(false)} /></span> : null}
        {right ? <Hint label={label}>{press}</Hint> : press}
        <div className="pointer-events-none relative flex min-w-0 flex-col">{children}</div>
      </div>
    </div>
  );
}

/**
 * The way on at a line's end: shown while the line is hovered or open at the right, and always on the phone, which has
 * no pointer to hover with, and under the operator's bubble, where it ends the line in place of a title (Doop frame 23 A).
 */
function On({ shown }: { shown: boolean }) {
  return <ChevronRightIcon aria-hidden="true" className={cn("size-(--size-icon-sm) shrink-0 text-muted-foreground", !shown && "opacity-0 group-hover/line:opacity-100")} />;
}

/**
 * One thread's line. While its agent works its second line is the conversation's own working line, Hide AI's words once
 * they came, with the time counting beside the title. Its missions and sessions at work hang from its title in that
 * line's place, over it only when it says what the operator acts on (`LineWords` `yields`), and are left out while the one
 * thing it says is what one of them asks; the agent's own step is then in the line's name alone.
 */
const ThreadLine = memo(function ThreadLine({ row, first, last, selected, arrived, jobs, failure, actions }: { row: DeskThreadRow; first: boolean; last: boolean; selected: boolean; arrived: Set<number>; jobs: Readonly<Record<string, DeskJob>>; failure: string | null; actions: ThreadLineActions }) {
  const { t } = useInterfaceTranslation();
  const number = row.number;
  // Drawn again (a fold, another page) it has arrived already.
  const [slides] = useState(() => arrived.has(number));
  useEffect(() => void arrived.delete(number), [arrived, number]);
  const facts = useContext(ThreadLineReads).useFacts(number);
  const line = <ThreadLineView row={row} first={first} last={last} selected={selected} slides={slides} jobs={jobs} failure={failure} facts={facts} actions={actions} />;
  const { onMenu } = actions;
  if (!onMenu) return line;
  return (
    <EntryContextMenu label={t("deskBots.row.menu")} title={row.title} items={() => threadRowMenu(row, t)} onSelect={(action) => onMenu(row, action)} data-desk-thread-menu={String(number)}>
      {line}
    </EntryContextMenu>
  );
}, sameData);

/** What thread `row` says now, as its line does and as the message of a called bot that has not answered yet does over that line. */
function useSays(row: DeskThreadRow, facts: LineFacts, jobs: Readonly<Record<string, DeskJob>>, inMessage = false) {
  const { t, i18n } = useInterfaceTranslation();
  const names = useTalkNames(row, true);
  const limit = useLimitWords(row.limit);
  const own = lineWords(row, { ...facts, limit, agent: agentProductName(row.agent) ?? "", jobs, said: row.in_room?.current, inMessage, talk: { names, language: i18n.language } }, t);
  const words = overWork(own, facts.mission ?? null);
  const { ask } = facts;
  const work = useStandingWork(ask && (ask.ask.kind === "mission" || ask.ask.kind === "session") ? undefined : row.child_work);
  const wordless = work !== null && (words.yields === "work" || (words.yields === "ask" && askSaidBelow(facts.resting, row, work)));
  return { words, work, wordless };
}

/**
 * A called bot's message before its first answer (`CalledMessage`): what its thread's line would say, in the message's own
 * size, `mark` before the words while its turn runs, and that it ended with no answer once nothing is left to say. Nothing
 * where the lines of its work say it.
 */
export function ThreadSays({ row, jobs, mark }: { row: DeskThreadRow; jobs: Readonly<Record<string, DeskJob>>; mark: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const facts = useContext(ThreadLineReads).useFacts(row.number);
  const { words, wordless } = useSays(row, facts, jobs, true);
  if (wordless) return null;
  // Its turn is over, as one stopped with ■ before its first word, and the message says so rather than stand with a name alone; an answer the row names is on its way to the page.
  if (!words.text && words.turn === null) return row.in_room?.answers?.length ? null : <p className="text-subhead text-muted-foreground" data-desk-called-says="none">{t("desk.called.none")}</p>;
  return (
    <div className="flex min-w-0 items-center gap-sm text-subhead" data-desk-called-says={words.tone}>
      {words.turn ? mark : null}
      {words.text !== null ? <span className={cn("min-w-0 break-keep", SAYS_TONE[words.tone])}>{words.text}</span>
        : words.turn ? <WorkingLine dense className="text-subhead" phase={words.turn.phase} since={null} place={words.turn.place} line={words.turn.line} /> : null}
    </div>
  );
}

const SAYS_TONE = { ask: "text-warning", stop: "text-destructive", read: "text-muted-foreground", quiet: "text-muted-foreground" } as const;

/** The line as drawn, from what it is given alone: a picture of one (the What's new window) gives it an example's. */
export function ThreadLineView({ row, first = true, last, selected = false, slides = false, jobs, failure = null, facts, actions }: { row: DeskThreadRow; first?: boolean; last: boolean; selected?: boolean; slides?: boolean; jobs: Readonly<Record<string, DeskJob>>; failure?: string | null; facts: LineFacts; actions: Pick<ThreadLineActions, "onOpen" | "onCancel" | "onRetry" | "child" | "pulls"> }) {
  const { t } = useInterfaceTranslation();
  const number = row.number;
  const source = useContext(ThreadLineReads);
  // Another bot leading it wears that bot's face in place of its agent's logo (PRD bot-to-bot-talk 3, frames 2, 3).
  const face = lineFaceBot(row);
  const phone = source.size === "phone";
  const logos = source.useLogos();
  const { ask } = facts;
  const child = useSteady(actions.child)!;
  const { words, work, wordless: byWork } = useSays(row, facts, jobs);
  // Under a called bot's message with no answer yet, that message says it, but for how a talk ended that never answered there.
  const wordless = byWork || (row.in_room !== undefined && !row.in_room.answers?.length && row.talk?.ended === undefined);
  const action = useFaceAction(row, actions);
  const pulls = actions.pulls.of(row) ?? NO_PULLS;
  const lines = useMemo(() => (work ? child(number) : null), [child, work !== null, number]);
  const doing = unsaidTurn(t, words, wordless);
  const logo = face !== null ? <TalkFace bot={face} row={row} size="line" /> : logos && row.agent ? <span className="flex shrink-0" data-desk-line-agent={row.agent}><AgentMark kind={row.agent} /></span> : null;
  const strong = words.tone === "ask" || words.tone === "read";
  const mine = useContext(MessageSide) === "right";
  const back = !strong && words.tone !== "stop" && words.turn === null && row.state === "done" && !row.child_work;
  return (
    <LineFrame first={first} last={last} selected={selected} arrived={slides} label={[`#${number} ${row.title}`, doing].filter(Boolean).join(", ")} onOpen={() => actions.onOpen(number)} data-desk-line={number} data-desk-line-state={row.state} data-desk-line-tone={words.tone}>
      <ThreadFace
        name="desk-line" place={phone ? "phone-line" : "line"} mark={<ThreadMark row={row} data-desk-line-mark={row.mark ?? "none"} />} title={row.title} weight={strong ? "bold" : back ? "back" : "plain"}
        logo={logo}
        number={number} row={row} ask={ask}
        beside={pulls.length > 0 ? <span className="pointer-events-auto relative -mx-xxs flex shrink-0 text-caption text-muted-foreground" data-desk-line-pr={number}><AgentPrMark agent={null} pulls={pulls} side="bottom" onOpen={(pull) => actions.pulls.onOpen(pull, number)} /></span> : null}
        says={words} wordless={wordless} failure={failure} action={action} end={<On shown={selected || phone || mine} />} mine={mine}
      />
      {work && lines ? <ThreadChildWork work={work} asking={row.asking_missions ?? NO_MISSIONS} onThread={() => actions.onOpen(number)} actions={lines} from={mine ? null : logo ? "logo" : "mark"} /> : null}
    </LineFrame>
  );
}

/**
 * A new thread not sent yet (contract B6, drawing 07): a dashed ring, `새 스레드` and the words written so far; `지우기` lets
 * it go without a trace.
 */
function DraftLine({ start, first, last, selected, onOpen, onClear }: { start: ThreadStart; first: boolean; last: boolean; selected: boolean; onOpen: () => void; onClear: () => void }) {
  const { t } = useInterfaceTranslation();
  const source = useContext(ThreadLineReads);
  const draft = source.useDraft(start);
  const words = draft.words.replace(/\s+/gu, " ").trim();
  return (
    <LineFrame first={first} last={last} selected={selected} label={t("desk.talk.new")} onOpen={onOpen} data-desk-line-draft={start.item}>
      <ThreadFace
        name="desk-line" place={source.size === "phone" ? "phone-line" : "line"} mark={<CircleDashedIcon aria-hidden="true" className="size-(--size-agent-mark) shrink-0 text-muted-foreground" />} title={t("desk.talk.new")} weight="back"
        says={{ tone: "draft", text: `${t("desk.talk.draft")} · ${words || t("desk.list.files", { count: draft.files })}`, turn: null }} action={{ name: "clear", label: t("desk.line.clear"), onPress: onClear }} end={<On shown={selected || source.size === "phone"} />}
      />
    </LineFrame>
  );
}

/**
 * The lines under one message, in the order they were opened, its unsent one last; from four on the finished ones fold
 * into `지난 스레드 n개 더 보기` (`shownLines`). One the bot opened while the conversation was drawn (`arrived`) slides in and
 * lights once.
 */
export function ThreadLines({ rows, draft, open, openDraft, arrived, jobs, failure, actions, onDraft, onClearDraft }: {
  rows: readonly DeskThreadRow[];
  /** The threads the bot opened since the conversation was drawn and no line has shown yet. */
  arrived: Set<number>;
  /** The message's new thread not sent yet, while its box holds anything. */
  draft: ThreadStart | null;
  /** The thread open at the right, whose line stands on the selection. */
  open: number | null;
  /** The message's new thread stands open at the right. */
  openDraft: boolean;
  jobs: Readonly<Record<string, DeskJob>>;
  failure: LineFailure | null;
  actions: ThreadLineActions;
  onDraft: (start: ThreadStart) => void;
  onClearDraft: (start: ThreadStart) => void;
}) {
  const { t } = useInterfaceTranslation();
  const [unfolded, setUnfolded] = useState(false);
  const { shown, folded } = shownLines(rows, open, unfolded);
  const more = folded > 0 || unfolded;
  const right = useContext(MessageSide) === "right";
  return (
    <div className={cn("mt-sm flex min-w-0 flex-col", right && "max-w-full self-end")} data-desk-lines={rows.length}>
      {shown.map((row, index) => (
        <ThreadLine key={row.number} row={row} first={index === 0} last={index === shown.length - 1 && !draft} selected={open === row.number} arrived={arrived} jobs={jobs} failure={failure?.thread === row.number ? failure.text : null} actions={actions} />
      ))}
      {draft ? <DraftLine start={draft} first={shown.length === 0} last selected={openDraft} onOpen={() => onDraft(draft)} onClear={() => onClearDraft(draft)} /> : null}
      {more ? (
        <Button variant="text" size="inline" className={cn("mt-xxs text-caption text-subtle-foreground", right ? "self-end pr-sm" : "self-start pl-lg")} aria-expanded={unfolded} onClick={() => setUnfolded(!unfolded)} data-desk-lines-more={folded}>
          {unfolded ? t("desk.list.postLess") : t("desk.line.more", { count: folded })}
        </Button>
      ) : null}
    </div>
  );
}
