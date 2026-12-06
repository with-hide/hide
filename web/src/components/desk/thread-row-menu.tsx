// A Hide Bot thread's one menu (PRD Hide Bot 2 D-13, B12, drawing ③), the
// one every place that lists a thread draws: its room's row and its 내 차례
// line (operator 2026-12-04, one interface for every 내 차례 line). The menu
// says what each pick needs; `useThreadRowMenu` runs the picks, the delete's
// one question included, so no list carries a copy of either.

import { useRef, useState, type ReactNode } from "react";
import type { Actions } from "../../actions";
import { rowBot, rowBotFace } from "../../deskBots";
import { threadRowReference } from "../../agentReference";
import { threadQuote } from "../../deskQuote";
import { callDeskThreads } from "../../deskThreadCall";
import { localDeviceId, type DeskThreadRow } from "../../snapshot";
import { useShellStore } from "../../store";
import { useUiStore } from "../../ui";
import type { MenuEntry } from "../entry-menu";
import { Note } from "../settings-rows";
import { AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "../ui/alert-dialog";
import { useInterfaceTranslation } from "../../i18n/client";

/** What a thread's menu offers. */
export type ThreadRowAction = "open" | "read" | "unread" | "quote" | "reference" | "copy" | "stop" | "cancel" | "delete";

type ThreadMenuRow = Pick<DeskThreadRow, "number" | "bot" | "title" | "replies" | "running" | "state" | "unread" | "mark_read">
  & Partial<Pick<DeskThreadRow, "text" | "text_cut">>;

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
  const [deleting, setDeleting] = useState<{ row: ThreadMenuRow; busy: boolean; failed: boolean; ask: number } | null>(null);
  const deleteAsks = useRef(0);
  const confirmDelete = () => {
    if (!deleting || deleting.busy) return;
    const { row } = deleting;
    const ask = ++deleteAsks.current;
    setDeleting({ row, busy: true, failed: false, ask });
    void callDeskThreads({ delete: { thread: row.number } }).then((answer) => {
      // The answer says only the question this press was made in (review round 2, C8): one closed since, the same
      // thread's asked again, or another thread's asked now, stays as it is.
      const mine = (now: { ask: number } | null) => now?.ask === ask;
      if (!answer.ok) {
        useShellStore.getState().noteDiagnostic(`desk thread delete: ${answer.code}`);
        return setDeleting((now) => (mine(now) ? { row, busy: false, failed: true, ask } : now));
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
        return setDeleting({ row, busy: false, failed: false, ask: 0 });
    }
  };
  const dialog = <ThreadDeleteDialog row={deleting?.row ?? null} busy={deleting?.busy ?? false} failed={deleting?.failed ?? false} onConfirm={confirmDelete} onClose={() => setDeleting(null)} />;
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
 * `스레드 지우기…`'s one question (operator 2026-12-03): the thread's conversation goes and cannot come back, and the
 * sessions it started that still run keep running. The window stays until the core answers, so a refusal is said here.
 */
export function ThreadDeleteDialog({ row, busy, failed, onConfirm, onClose }: { row: ThreadMenuRow | null; busy: boolean; failed: boolean; onConfirm: () => void; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const running = row?.running ?? 0;
  return (
    <AlertDialog open={row !== null} onOpenChange={(next) => (next ? undefined : onClose())}>
      {row ? (
        <AlertDialogContent data-desk-thread-delete={row.number}>
          <AlertDialogHeader>
            <AlertDialogTitle className="break-keep">{t("deskBots.threadDelete.title", { title: row.title })}</AlertDialogTitle>
            <AlertDialogDescription className="break-keep">
              {t("deskBots.threadDelete.body")}
              {running > 0 ? <> {t("deskBots.threadDelete.running", { count: running })}</> : null}
            </AlertDialogDescription>
          </AlertDialogHeader>
          {failed ? <Note tone="error" data-desk-thread-delete-failed="true">{t("deskBots.threadDelete.failed")}</Note> : null}
          <AlertDialogFooter>
            <AlertDialogCancel>{t("deskBots.delete.cancel")}</AlertDialogCancel>
            <AlertDialogAction variant="destructive" disabled={busy} onClick={(event) => {
              event.preventDefault();
              onConfirm();
            }} data-desk-thread-delete-confirm="true">{t("deskBots.threadDelete.confirm")}</AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      ) : null}
    </AlertDialog>
  );
}
