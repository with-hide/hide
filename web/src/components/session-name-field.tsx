import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { useInterfaceTranslation } from "../i18n/client";
import { composingKey } from "../keys";
import type { WorkSession } from "../snapshot";
import { useShellStore } from "../store";
import { cn } from "../lib/utils";
import { Input } from "./ui/input";
import { Tooltip, TooltipContent, TooltipTrigger } from "./ui/tooltip";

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
 * (docs/ui-behavior/sidebar.md, agent-panes.md): Enter saves the one name
 * every screen calls the session by, an empty name goes back to the automatic
 * one, and Enter on the name it opened with, Escape or leaving the field
 * keeps the name as it was. A refusal keeps the typed words with the line a
 * tab's rename shows, and Enter tries again.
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
  const [value, setValue] = useState(name);
  const [requestId, setRequestId] = useState<string | null>(null);
  const sent = useRef(false);
  const input = useRef<HTMLInputElement>(null);
  const receipt = useShellStore((state) => state.rest?.status?.session_rename);
  const answer = receipt && receipt.request_id === requestId ? receipt : null;
  const failed = answer?.phase === "failed";
  const pending = requestId !== null && !failed;
  useEffect(() => {
    const frame = requestAnimationFrame(() => {
      input.current?.focus();
      input.current?.select();
    });
    return () => cancelAnimationFrame(frame);
  }, []);
  useEffect(() => {
    if (answer?.phase === "succeeded") onDone();
    if (failed) sent.current = false;
  }, [answer?.phase, failed, onDone]);
  return (
    <Tooltip open={failed}>
      <TooltipTrigger asChild>
        <Input
          ref={input}
          aria-label={t("panes.agent.sessionName")}
          data-session-renaming={session.session_id}
          aria-invalid={failed || undefined}
          aria-describedby={failed ? "session-rename-failure" : undefined}
          className={cn("relative z-10 h-(--size-control-sm) min-w-0 flex-1 px-xs text-caption", className)}
          value={value}
          maxLength={80}
          readOnly={pending}
          onChange={(event) => setValue(event.target.value)}
          onPointerDown={(event) => event.stopPropagation()}
          onClick={(event) => event.stopPropagation()}
          onDoubleClick={(event) => event.stopPropagation()}
          onContextMenu={(event) => event.stopPropagation()}
          onBlur={onDone}
          onKeyDown={(event) => {
            event.stopPropagation();
            if (composingKey(event)) return;
            if (event.key === "Escape") {
              event.preventDefault();
              onDone();
            }
            if (event.key === "Enter" && !sent.current) {
              event.preventDefault();
              // The name it opened with is not one a person gave: sending it would fix an automatic title or a goal as the name.
              if (value.trim() === name.trim()) {
                onDone();
                return;
              }
              sent.current = true;
              const id = crypto.randomUUID();
              setRequestId(id);
              onRename(session, value, id);
            }
          }}
        />
      </TooltipTrigger>
      <TooltipContent side="bottom" align="start" className="max-w-none whitespace-nowrap text-destructive" id="session-rename-failure" role="status">
        {t("shell.renameFailed")}
      </TooltipContent>
    </Tooltip>
  );
}
