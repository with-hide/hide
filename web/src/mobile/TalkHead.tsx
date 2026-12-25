// The head of a conversation's page, an agent's, a bot's room's and a bot's thread's alike (docs/ui-behavior/phone-app/conversation.md,
// An agent's page): the title, under it where its work stands and since when, and at the right the one press to the other place it has.
// All else it has to say or open stands in a sheet, which a press on the title opens and which says the title in full.

import { ChevronDownIcon, MessageSquarePlusIcon, SearchIcon, type LucideIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import { flushSync } from "react-dom";
import { taskListWord } from "../agentRow";
import { pullLabel } from "../codeHost";
import { Elapsed } from "../components/elapsed";
import { MissionChipFace, TONE_TEXT } from "../components/mission-tone";
import { StatusMark } from "../components/status-mark";
import { RowButton } from "../components/ui/row-button";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "../components/ui/sheet";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { chipWords, missionStalled, missionToneOf } from "../missions";
import { PR_LOOK } from "../prMark";
import type { RowMark } from "../snapshot";
import { PageHead } from "./layout";
import { progress } from "./missionModel";
import type { PhoneMission, PhonePr, PhoneThreadRow } from "./protocol";
import { SheetPageHead, SheetPages } from "./SheetPages";

/** Where the work stands: its mark, whose colour the word takes, the word and when it came to that. */
export type HeadState = { mark: RowMark | null; word: string; since: number | null };

/** A bot conversation's state from its row, in the task list's words as its line in the bot's threads says it; none for a row of unknown state. */
export function rowHeadState(t: ReturnType<typeof useInterfaceTranslation>["t"], row: Pick<PhoneThreadRow, "mark" | "mark_read" | "moved_at_unix_ms" | "last_at_unix_ms"> | null): HeadState | null {
  const word = row ? taskListWord(t, row.mark, row.mark_read) : null;
  return row && word !== null ? { mark: row.mark_read ? "quiet" : row.mark, word, since: row.moved_at_unix_ms ?? row.last_at_unix_ms } : null;
}

/** What the title opens: its rows (`HeadRow`), given how one goes elsewhere, the sheet closed first, and how one turns to `page`. */
export type HeadSheet = {
  /** The title in words, which the sheet says in full and the press is named by. */
  title: string;
  rows: (go: (act: () => void) => () => void, turn: () => void) => ReactNode;
  page?: { title: string; body: ReactNode };
};

/** The state's word takes the colour of the row's mark; a resting one's is as quiet as the time after it. */
const STATE_TONE: Partial<Record<RowMark, string>> = {
  going: "text-status-working",
  waiting: "text-status-working",
  turn: "text-warning",
  done: "text-success",
};

/** The state's word in its colour and since when: on the head cut to its one line, in the sheet `whole`. */
function StateWords({ state, whole = false }: { state: HeadState; whole?: boolean }) {
  return (
    <span className={cn("flex min-w-0 items-center gap-x-xs", whole && "flex-wrap")} data-phone-status={whole ? undefined : state.word}>
      <span className={cn(state.mark && STATE_TONE[state.mark], whole ? "break-keep" : "truncate")}>{state.word}</span>
      {state.since === null ? null : <span className="shrink-0"><span aria-hidden="true">· </span><Elapsed since={state.since} /></span>}
    </span>
  );
}

/** `sheet` is null where there is nothing more to say, whose title is no press; `unseen` how many Views wait to be looked at, which the head says without the sheet. */
export function TalkHead({ back, lead, title, state, unseen = 0, action, sheet, children }: { back: { label: string; onClick: () => void; tag: string }; lead: ReactNode; title: ReactNode; state: HeadState | null; unseen?: number; action?: ReactNode; sheet: HeadSheet | null; children?: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  // Closed before what is pressed covers this page, which would hold the sheet as it stood until it is on view again.
  const go = (act: () => void) => () => {
    flushSync(() => setOpen(false));
    act();
  };
  const line = state || unseen > 0 || sheet ? (
    // Always the one line: a long state is cut, and the sheet says it whole.
    <span className="flex min-w-0 items-center gap-xs">
      {state ? <StateWords state={state} /> : null}
      {unseen > 0 ? <span className="flex shrink-0 items-center gap-xs pl-xs text-foreground" data-phone-head-unseen={unseen}><StatusMark mark="look" />{unseen}</span> : null}
      {sheet ? <ChevronDownIcon aria-hidden="true" className="size-(--size-icon) shrink-0" /> : null}
    </span>
  ) : null;
  const label = [sheet?.title, state?.word, unseen > 0 ? t("mobile.about.unseen", { count: unseen }) : null].filter(Boolean).join(", ");
  return (
    <>
      <PageHead roomy back={back} lead={lead} title={title} line={line} action={action} press={sheet ? { label, open, onPress: () => setOpen(true) } : undefined}>{children}</PageHead>
      {sheet ? (
        <Sheet open={open} onOpenChange={setOpen}>
          {/* The find's field, which a row opens, keeps the keyboard as the sheet goes. */}
          <SheetContent side="bottom" {...(state ? {} : { "aria-describedby": undefined })} data-phone-head-sheet="" onCloseAutoFocus={(event) => { if (document.activeElement?.matches("input, textarea")) event.preventDefault(); }}>
            <SheetPages<"page">
              words={(turn) => (
                <>
                  <SheetHeader><SheetTitle className="break-keep">{sheet.title}</SheetTitle>{state ? <SheetDescription className="text-muted-foreground"><StateWords state={state} whole /></SheetDescription> : null}</SheetHeader>
                  {sheet.rows(go, () => turn("page"))}
                </>
              )}
              page={(_, onBack) => (sheet.page ? (
                <section aria-label={sheet.page.title} className="flex min-h-0 flex-col gap-sm">
                  <SheetPageHead title={sheet.page.title} onBack={onBack} />
                  <div className="-mx-xl min-h-0 overflow-y-auto overscroll-contain px-xl">{sheet.page.body}</div>
                </section>
              ) : null)}
            />
          </SheetContent>
        </Sheet>
      ) : null}
    </>
  );
}

/** A row of the sheet: what it is, and at the right how many or where it stands. With no `onPress` it only says so. A long one goes on under itself and is never cut. */
export function HeadRow({ label, value, half = false, name, onPress, ...data }: { label: ReactNode; value?: ReactNode; /** `value` can be as long as the label, and takes half of the row at most. */ half?: boolean; /** Its name read aloud, where `value` is drawn in marks. */ name?: string; onPress?: () => void } & Record<`data-${string}`, string | number | undefined>) {
  const look = "-mx-xl flex min-h-(--size-touch-target) w-auto items-center justify-between gap-md px-xl py-lg text-title";
  const words = (
    <>
      <span className="min-w-0 break-keep wrap-break-word text-foreground">{label}</span>
      {value === undefined || value === null ? null : <span className={cn("flex shrink-0 items-center gap-xs text-right break-keep text-muted-foreground", half ? "max-w-1/2" : "max-w-2/3")}>{value}</span>}
    </>
  );
  return onPress ? <RowButton className={cn(look, "rounded-none")} aria-label={name} onClick={onPress} {...data}>{words}</RowButton> : <div className={look} {...data}>{words}</div>;
}

const rowIcon = (Icon: LucideIcon) => <Icon aria-hidden="true" className="size-(--size-icon-lg)" />;

/** The Views it opened, with the mark of one not looked at yet. */
export function OpenedRow({ count, unseen, onPress, ...data }: { count: number; unseen: number; onPress: () => void } & Record<`data-${string}`, string | number | undefined>) {
  const { t } = useInterfaceTranslation();
  const label = t("mobile.tab.looks");
  return <HeadRow label={label} value={<>{unseen > 0 ? <StatusMark mark="look" /> : null}{count}</>} name={[label, count, unseen > 0 ? t("mobile.about.unseen", { count: unseen }) : null].filter((part) => part !== null).join(", ")} onPress={onPress} {...data} />;
}

/** A mission it conducts or works a step of (`step`, that step's name), as its chip says it: `!` for the operator's turn and the steps done. */
export function MissionHeadRow({ mission, turn, step, onPress }: { mission: PhoneMission; turn: boolean; step?: string; onPress: () => void }) {
  const { t } = useInterfaceTranslation();
  const { done, total } = progress(mission);
  const label = `${t("mission.chip")} · ${mission.title}`;
  return (
    <HeadRow
      label={label}
      value={<span className={cn("flex items-center gap-xs", TONE_TEXT[missionToneOf(mission.status, turn, missionStalled(mission))])}><MissionChipFace turn={turn} delay={false} status={mission.status} counts={chipWords(mission).counts} icon="size-(--size-icon)" /></span>}
      name={[label, step, turn ? t("agents.mark.turn") : null, `${done}/${total}`].filter(Boolean).join(", ")}
      onPress={onPress}
      data-phone-head-mission={mission.id}
    />
  );
}

/** A pull request of its, by its number and title, with its state's mark. */
export function PrHeadRow({ pr, onPress }: { pr: PhonePr; onPress: () => void }) {
  const { t } = useInterfaceTranslation();
  const { icon: Icon, tone, word } = PR_LOOK[pr.state];
  return <HeadRow label={<><span className="font-mono">{pullLabel(pr)}</span> {pr.title}</>} value={<Icon aria-hidden="true" className={cn("size-(--size-icon-lg)", tone)} />} name={[pullLabel(pr), pr.title, t(word)].join(", ")} onPress={onPress} data-phone-head-pr={pr.key} />;
}

export function FindRow({ onPress }: { onPress: () => void }) {
  const { t } = useInterfaceTranslation();
  return <HeadRow label={t("shell.findInConversation")} value={rowIcon(SearchIcon)} onPress={onPress} data-phone-find-open="" />;
}

export function TopicRow({ onPress }: { onPress: () => void }) {
  const { t } = useInterfaceTranslation();
  return <HeadRow label={t("desk.topic.title")} value={rowIcon(MessageSquarePlusIcon)} onPress={onPress} data-phone-head-topic="" />;
}
