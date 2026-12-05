import { useCallback, useState, type RefObject } from "react";
import { useInterfaceTranslation } from "../i18n/client";
import type { WorkSession } from "../snapshot";
import { useShellStore } from "../store";
import { NameField } from "./name-field";

/**
 * A row's `Rename…` (`sessionRowMenu.ts`): whether the row's title is the
 * field now, what opens it (nothing while the agent has reported no session),
 * and what closes it, handing the keyboard back to the row's own control.
 */
export function useSessionRename(session: WorkSession | null, row: RefObject<HTMLElement | null>) {
  const [renaming, setRenaming] = useState(false);
  const start = useCallback(() => setRenaming(session !== null), [session]);
  const end = useCallback(() => {
    setRenaming(false);
    row.current?.focus();
  }, [row]);
  return { renaming: renaming && session !== null, start, end };
}

/**
 * A session's name as a field in the place that showed it, a session's row
 * in any list or an agent pane's head, opened by that place's `Rename…`
 * (docs/ui-behavior/sidebar.md, agent-panes.md): the shared `NameField`, its
 * name one of at most 80 characters, an empty one going back to the automatic
 * one, and a refusal shown with the line a tab's rename shows.
 */
export function SessionNameField({
  session,
  name,
  onRename,
  onDone,
  className,
}: {
  session: WorkSession;
  /** The name shown now, selected when the field opens. */
  name: string;
  onRename: (session: WorkSession, name: string, requestId: string) => void;
  /** The field closes: the name was saved, or the edit was left. */
  onDone: () => void;
  className?: string;
}) {
  const { t } = useInterfaceTranslation();
  const receipt = useShellStore((state) => state.rest?.status?.session_rename);
  return (
    <NameField
      name={name}
      limit={80}
      receipt={receipt}
      failure={() => t("shell.renameFailed")}
      label={t("panes.agent.sessionName")}
      onSend={(value, requestId) => onRename(session, value, requestId)}
      onDone={onDone}
      className={className}
      data={{ "data-session-renaming": session.session_id }}
    />
  );
}
