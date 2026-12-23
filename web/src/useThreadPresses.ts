// What a press on a thread's line does wherever a list draws one (the conversation's lines, 개요, the 스레드 tab's
// list): `취소` on one waiting for a seat, `다시 시도` on one whose answer did not finish, and its menu, a refusal
// said on that line until the next press.

import { useCallback, useRef, useState, type ReactNode } from "react";
import type { Actions } from "./actions";
import { useThreadRowMenu } from "./components/desk/thread-row-menu";
import { useInterfaceTranslation } from "./i18n/client";
import type { DeskThreadRow } from "./snapshot";
import { useShellStore } from "./store";
import { cancelThread, retryThread } from "./talkSend";
import { useUiStore } from "./ui";

/** A press on a line the core refused, said where it was pressed until the next press. */
export type LineFailure = { thread: number; text: string };

export type ThreadPresses = {
  onCancel: (thread: number) => void;
  onRetry: (thread: number) => void;
  onMenu: ReturnType<typeof useThreadRowMenu>["select"];
  failure: LineFailure | null;
  /** The menu's one question (`스레드 지우기…`), drawn once beside the list. */
  dialog: ReactNode;
};

/** `rowOf` is read at the press, so the handlers stay the same while the list moves. */
export function useThreadPresses(actions: Actions, rowOf: (thread: number) => DeskThreadRow | null): ThreadPresses {
  const { t } = useInterfaceTranslation();
  const [failure, setFailure] = useState<LineFailure | null>(null);
  const find = useRef(rowOf);
  find.current = rowOf;
  const onCancel = useCallback((thread: number) => {
    setFailure(null);
    const row = find.current(thread);
    const origin = row?.origin?.opened_by === "operator" ? { conversation: row.origin.conversation, item: row.origin.item } : null;
    void cancelThread(thread, origin).then((code) => {
      if (code === null) {
        // What was open there is the message's unsent thread again.
        if (origin && useUiStore.getState().deskRoom.thread === thread) actions.openDeskStart(origin);
        return;
      }
      setFailure({ thread, text: t("desk.list.cancelFailed") });
      useShellStore.getState().noteDiagnostic(`desk thread cancel: ${code}`);
    });
  }, [actions, t]);
  const onRetry = useCallback((thread: number) => {
    setFailure(null);
    void retryThread(thread).then((code) => {
      if (code === null) return;
      setFailure({ thread, text: t("desk.line.retryFailed") });
      useShellStore.getState().noteDiagnostic(`desk thread retry: ${code}`);
    });
  }, [t]);
  const menu = useThreadRowMenu(actions, onCancel);
  const select = useRef(menu.select);
  select.current = menu.select;
  const onMenu = useCallback<ThreadPresses["onMenu"]>((row, action) => select.current(row, action), []);
  return { onCancel, onRetry, onMenu, failure, dialog: menu.dialog };
}
