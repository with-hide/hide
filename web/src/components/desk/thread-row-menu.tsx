// A Hide Bot thread's one menu (PRD Hide Bot 2 D-13, B12, drawing ③), the
// one every place that lists a thread draws: its room's row and its 내 차례
// line (operator 2026-12-04, one interface for every 내 차례 line). The menu
// says what each pick needs; `useThreadRowMenu` runs the picks, the delete's
// one question included, so no list carries a copy of either.

import { useRef, useState, type MouseEvent, type ReactNode } from "react";
import type { Actions } from "../../actions";
import { rowBot, rowBotFace } from "../../deskBots";
import { threadRowReference } from "../../agentReference";
import { threadQuote } from "../../deskQuote";
import { callDeskThreads } from "../../deskThreadCall";
import { localDeviceId, type DeskThreadEnding, type DeskThreadRow } from "../../snapshot";
import { useShellStore } from "../../store";
import { useUiStore } from "../../ui";
import type { MenuEntry } from "../entry-menu";
import { KindIcon } from "../kind-mark";
import { Note } from "../settings-rows";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "../ui/alert-dialog";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";

/** Why a delete's question stays: the thread was not deleted, or it was and a session it started did not end. */
type DeleteFailure = "thread" | "sessions";

/** What a thread's menu offers. */
export type ThreadRowAction = "open" | "read" | "unread" | "quote" | "reference" | "copy" | "stop" | "cancel" | "delete";

type ThreadMenuRow = Pick<DeskThreadRow, "number" | "bot" | "title" | "replies" | "running" | "state" | "unread" | "mark_read">
  & Partial<Pick<DeskThreadRow, "text" | "text_cut" | "ending">>;

/**
 * The thread's menu, each pick dimmed with its reason where it cannot apply. `읽음으로 표시` is a 내 차례 line's
 * 무시하기: a question Hide AI read leaves 내 차례 for 쉬는 중, and `안 읽음으로 표시` brings it back.
 */
export function threadRowMenu(row: ThreadMenuRow, t: ReturnType<typeof useInterfaceTranslation>["t"]): MenuEntry<ThreadRowAction>[] {
  return [
    { id: "open", label: t("deskBots.row.open"), unavailable: null, shortcut: "↵" },
    { id: "read", label: t("deskBots.row.read"), unavailable: row.unread ? null : t("deskBots.row.readAlready") },
    { id: "unread", label: t("deskBots.row.unread"), unavailable: row.replies === 0 ? t("deskBots.row.unreadNone") : row.unread && !row.mark_read ? t("deskBots.row.unreadAlready") : null },
    { id: "quote", label: t("deskBots.row.quote"), unavailable: null, separated: true },
    // The words a session row's `이름·ID 복사` copies, in a thread's shape, which an agent reads with `hide thread read`.
    { id: "reference", label: t("panes.menu.copyReference"), unavailable: null },
    { id: "copy", label: t("deskBots.row.copy"), unavailable: null },
    { id: "stop", label: t("deskBots.row.stop"), unavailable: row.state === "thinking" ? null : t("deskBots.row.stopNone"), separated: true },
    { id: "cancel", label: t("deskBots.row.cancel"), unavailable: row.state === "waiting" ? null : t("deskBots.row.cancelNone") },
    { id: "delete", label: t("deskBots.row.delete"), unavailable: null, separated: true, destructive: true },
  ];
}

/**
 * Runs a thread menu's picks, and holds `스레드 지우기…`'s question (`dialog`, drawn once beside the list): the row it
 * asks about until the core answers, and which press of 지우기 it waits on. `cancel` is the room's, which puts the
 * post back in its box; a line drawn outside the room passes none, where `대기 취소` cannot apply, since a thread that
 * asks does not wait for a seat.
 */
export function useThreadRowMenu(actions: Actions, cancel?: (thread: number) => void): { select: (row: ThreadMenuRow, action: ThreadRowAction) => void; dialog: ReactNode } {
  const [deleting, setDeleting] = useState<{ row: ThreadMenuRow; busy: boolean; failed: DeleteFailure | null; ask: number } | null>(null);
  const deleteAsks = useRef(0);
  const confirmDelete = (endSessions: boolean) => {
    if (!deleting || deleting.busy) return;
    const { row } = deleting;
    const ask = ++deleteAsks.current;
    setDeleting({ row, busy: true, failed: null, ask });
    // `세션도 끝내기` is the same one call: the core ends the sessions the row listed (issue 3784).
    void callDeskThreads({ delete: { thread: row.number, end_sessions: endSessions } }).then((answer) => {
      // The answer says only the question this press was made in (review round 2, C8): one closed since, the same
      // thread's asked again, or another thread's asked now, stays as it is.
      const mine = (now: { ask: number } | null) => now?.ask === ask;
      if (!answer.ok) {
        useShellStore.getState().noteDiagnostic(`desk thread delete: ${answer.code}`);
        // The thread is gone and a session it started did not end (review round 1, R2): the question stays and says
        // so, where 세션도 끝내기 again ends what is left and 스레드만 지우기 leaves it running.
        const failed: DeleteFailure = answer.code === "desk_thread_sessions_not_ended" ? "sessions" : "thread";
        if (failed === "sessions" && useUiStore.getState().deskRoom.thread === row.number) actions.deskCloseSession();
        return setDeleting((now) => (mine(now) ? { row, busy: false, failed, ask } : now));
      }
      setDeleting((now) => (mine(now) ? null : now));
      // Its pane at the right closes here at once; another window's closes when its page reads the thread gone.
      if (useUiStore.getState().deskRoom.thread === row.number) actions.deskCloseSession();
    });
  };
  const select = (row: ThreadMenuRow, action: ThreadRowAction) => {
    switch (action) {
      case "open":
        return actions.openDeskThread(row.number, rowBot(row));
      case "read":
        return actions.deskThreadRead(row.number);
      case "unread":
        return actions.deskThreadUnread(row.number);
      case "quote":
        return void quoteInRoom(actions, row);
      case "reference": {
        const state = useShellStore.getState();
        const device = localDeviceId(state.rest);
        // With no machine to name, the address could read another machine's thread of the same number.
        if (device === "") return state.noteDiagnostic("thread reference: this machine's id is not known yet");
        return void actions.copyText(threadRowReference(row, state.desk, device), "thread reference");
      }
      case "copy":
        return void copyFirstPost(actions, row);
      case "stop":
        return actions.deskStop(row.number);
      case "cancel":
        return cancel?.(row.number);
      case "delete":
        return setDeleting({ row, busy: false, failed: null, ask: 0 });
    }
  };
  const dialog = <ThreadDeleteDialog row={deleting?.row ?? null} busy={deleting?.busy ?? false} failed={deleting?.failed ?? null} onConfirm={confirmDelete} onClose={() => setDeleting(null)} />;
  return { select, dialog };
}

/**
 * `인용해 말하기` (mission-135): the thread's last reply, its first post when it has none, quoted over its bot room's
 * new-post box as `인용해 답글` quotes a post over a thread's box, replacing a quote the box held; that room comes forward.
 */
async function quoteInRoom(actions: Actions, row: ThreadMenuRow): Promise<void> {
  const page = await callDeskThreads({ read: { thread: row.number } });
  if (!page.ok) return useShellStore.getState().noteDiagnostic(`desk thread quote: ${page.code}`);
  const bot = rowBot(row);
  useUiStore.getState().setDeskPostQuote(bot, threadQuote(row.number, page.value, rowBotFace(row, useShellStore.getState().desk).name));
  actions.openDeskBot(bot);
}

/** `첫 글 복사`: the thread's first post whole, read from its page when the row holds only its first part (1 KiB). */
async function copyFirstPost(actions: Actions, row: ThreadMenuRow): Promise<void> {
  let text = row.text;
  if (text === undefined || row.text_cut) {
    const page = await callDeskThreads({ read: { thread: row.number } });
    if (!page.ok) return useShellStore.getState().noteDiagnostic(`desk thread copy: ${page.code}`);
    text = page.value.head.text;
  }
  await actions.copyText(text, "thread first post");
}

/**
 * `스레드 지우기…`'s one question (operator 2026-12-03): the thread's conversation goes and cannot come back. While
 * sessions it started itself run, it lists them with their marks and offers `스레드만 지우기`, the Enter default, and
 * `세션도 끝내기`, as an agent's close offers to close its children (issue 3784, Doop `스레드 지우기 선택
 * (12-08)`, design A); a mission it handed off runs on either way, and the question says so. The window stays until the
 * core answers, so a refusal is said here.
 */
export function ThreadDeleteDialog({ row, busy, failed, onConfirm, onClose }: { row: ThreadMenuRow | null; busy: boolean; failed: DeleteFailure | null; onConfirm: (endSessions: boolean) => void; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const sessions = row?.ending?.sessions ?? [];
  const choice = sessions.length > 0;
  const press = (endSessions: boolean) => (event: MouseEvent) => {
    event.preventDefault();
    onConfirm(endSessions);
  };
  return (
    <AlertDialog open={row !== null} onOpenChange={(next) => (next ? undefined : onClose())}>
      {row ? (
        <AlertDialogContent data-desk-thread-delete={row.number} initialFocus={choice ? "action" : "container"}>
          <AlertDialogHeader>
            <AlertDialogTitle className="break-keep">{t("deskBots.threadDelete.title", { title: row.title })}</AlertDialogTitle>
            <AlertDialogDescription className="break-keep">{t("deskBots.threadDelete.body")}</AlertDialogDescription>
          </AlertDialogHeader>
          {choice || row.ending ? (
            <div className="flex min-w-0 flex-col gap-xs">
              {choice ? <EndingSessions sessions={sessions} /> : null}
              {row.ending ? <KeptMissions ending={row.ending} /> : null}
              {choice ? <p className="break-keep text-caption text-muted-foreground">{t("deskBots.threadDelete.endNote")}</p> : null}
            </div>
          ) : null}
          {failed ? (
            <Note tone="error" data-desk-thread-delete-failed={failed}>
              {t(failed === "sessions" ? "deskBots.threadDelete.sessionsFailed" : "deskBots.threadDelete.failed")}
            </Note>
          ) : null}
          <AlertDialogFooter>
            <AlertDialogCancel>{t("deskBots.delete.cancel")}</AlertDialogCancel>
            {choice ? (
              <>
                <Button variant="secondary" disabled={busy} onClick={press(false)} data-initial-focus="true" data-desk-thread-delete-confirm="thread">
                  {t("deskBots.threadDelete.threadOnly")}
                </Button>
                <Button variant="destructive" disabled={busy} onClick={press(true)} data-desk-thread-delete-confirm="sessions">
                  {t("deskBots.threadDelete.endSessions")}
                </Button>
              </>
            ) : (
              <AlertDialogAction variant="destructive" disabled={busy} onClick={press(false)} data-desk-thread-delete-confirm="thread">
                {t("deskBots.threadDelete.confirm")}
              </AlertDialogAction>
            )}
          </AlertDialogFooter>
        </AlertDialogContent>
      ) : null}
    </AlertDialog>
  );
}

/**
 * The sessions `세션도 끝내기` ends, as the list of what an agent's close takes with it draws them (`SubtreeList`): a
 * summary of how many work now, then each with its row's mark, its title and its project, one at rest dimmed.
 */
function EndingSessions({ sessions }: { sessions: DeskThreadEnding["sessions"] }) {
  const { t } = useInterfaceTranslation();
  // The core's read of whether each one's work goes on now (`DeskThreadEndingSession.working`), a background task too.
  const working = sessions.filter((session) => session.working).length;
  // None works now: they all rest, a finished one not read yet among them (review round 1, R6).
  const resting = working === 0;
  return (
    <>
      <p className="flex flex-wrap items-center gap-x-sm gap-y-xxs text-caption text-subtle-foreground">
        <span>{t("deskBots.threadDelete.sessions", { count: sessions.length })}</span>
        {working > 0 ? (
          <span className="inline-flex items-center gap-xxs" data-desk-thread-ending-working={working}>
            <StatusMark mark="going" />
            {t("deskBots.threadDelete.working", { count: working })}
          </span>
        ) : resting ? (
          <span className="inline-flex items-center gap-xxs" data-desk-thread-ending-resting="true">
            <StatusMark mark="quiet" />
            {t("deskBots.threadDelete.resting")}
          </span>
        ) : null}
      </p>
      <ul className="flex max-h-(--size-relationship-list-max) min-w-0 flex-col gap-xxs overflow-y-auto rounded-md border border-border p-xs" aria-label={t("deskBots.threadDelete.listLabel")}>
        {sessions.map((session) => (
          <li key={session.pane_id} data-desk-thread-ending-session={session.pane_id} className={cn("flex min-w-0 items-baseline gap-xs px-xs py-xxs", session.mark === "quiet" && "opacity-(--opacity-read-status)")}>
            <span className="flex w-(--size-agent-mark) shrink-0 justify-center self-center">
              <StatusMark mark={session.mark} />
            </span>
            <span className="min-w-0 truncate text-foreground">{session.title}</span>
            {session.working ? <span className="shrink-0 text-subtle-foreground">{t("agents.subtree.working")}</span> : null}
            <span className="ms-auto shrink-0 text-caption text-muted-foreground">{session.project}</span>
          </li>
        ))}
      </ul>
    </>
  );
}

/** How many names a line of running sessions gives before it says `외 N개`, and how long one may be. */
const KEPT_NAMES_SHOWN = 2;
const KEPT_NAME_LENGTH = 20;

/** A session's name as one line carries it: cut at a length, by whole characters, never through one. */
function cutName(name: string): string {
  const letters = Array.from(name.trim());
  return letters.length > KEPT_NAME_LENGTH ? `${letters.slice(0, KEPT_NAME_LENGTH).join("")}…` : letters.join("");
}

/**
 * The first names of the sessions a delete leaves running, the rest as a count: `A, B 외 3개`. The count of the line
 * is the core's `mission_sessions`, which includes a session that has no row to name, so those are in the rest. None
 * when no name is known.
 */
function keptNames(ending: DeskThreadEnding, t: ReturnType<typeof useInterfaceTranslation>["t"]): string | null {
  const named = (ending.kept ?? []).map((session) => cutName(session.title)).filter((name) => name !== "");
  if (named.length === 0) return null;
  const shown = named.slice(0, KEPT_NAMES_SHOWN).join(t("deskBots.threadDelete.nameJoin"));
  const rest = ending.mission_sessions - Math.min(named.length, KEPT_NAMES_SHOWN);
  return rest > 0 ? t("deskBots.threadDelete.namesMore", { names: shown, count: rest }) : shown;
}

/** What runs on whichever answer: the missions the thread handed off and their sessions, which no delete ends. */
function KeptMissions({ ending }: { ending: DeskThreadEnding }) {
  const { t } = useInterfaceTranslation();
  const count = ending.mission_sessions;
  if (count === 0) return null;
  const [one] = ending.missions;
  if (!one) {
    // With a name to give, the line says which sessions run on; with none (a session that has no row yet), only how many.
    const names = keptNames(ending, t);
    return (
      <p className="text-caption text-subtle-foreground [overflow-wrap:anywhere]" data-desk-thread-ending-kept={count}>
        {names === null ? t("deskBots.threadDelete.running", { count }) : t("deskBots.threadDelete.runningNamed", { count, names })}
      </p>
    );
  }
  return (
    <p className="flex min-w-0 items-center gap-xs text-caption text-subtle-foreground" data-desk-thread-ending-missions={ending.missions.length}>
      <KindIcon kind="mission" className="size-(--size-icon-sm)" />
      <span className="min-w-0 break-keep">
        {ending.missions.length === 1 ? (
          <>
            <span className="font-medium text-kind-mission">{one.title}</span> {t("deskBots.threadDelete.missionKept", { count })}
          </>
        ) : (
          t("deskBots.threadDelete.missionsKept", { missions: ending.missions.length, count })
        )}
      </span>
    </p>
  );
}
