import { useEffect, useRef, useState, type ReactNode } from "react";
import { composingKey } from "../keys";
import { cn } from "../lib/utils";
import { Input } from "./ui/input";
import { Tooltip, TooltipContent, TooltipTrigger } from "./ui/tooltip";
import type { RenamePhase } from "../generated/snapshot";

/** The core's answer to a rename, as `status.session_rename` and `status.mission_rename` carry it. */
export type RenameReceipt = { request_id: string; phase: RenamePhase; reason?: string | null };

/** How many characters a counted field has left before its number shows. */
export const NAME_COUNT_FROM = 20;

/**
 * A name as a field in the place that showed it: a session's row or pane head, a mission's or a node's title
 * (docs/ui-behavior/sidebar.md, agent-panes.md, missions.md). It opens with the name selected; Enter sends it and the core's
 * answer closes the field, an empty name going back to the automatic one (the session's, the plan's); Enter on the name it
 * opened with, Escape or leaving the field keeps the name as it was. A refusal keeps the typed words with its line, and Enter
 * tries again. `limit` caps the characters: one the field will not type past, or with `counted` one whose last
 * `NAME_COUNT_FROM` are counted beside it, in red and below zero past it, where Enter sends nothing.
 */
export function NameField({
  name,
  placeholder,
  limit,
  counted = false,
  receipt,
  failure,
  label,
  onSend,
  onDone,
  className,
  boxClassName,
  data,
}: {
  /** The name shown now, selected when the field opens. */
  name: string;
  /** What an empty field goes back to. */
  placeholder?: string;
  limit: number;
  counted?: boolean;
  /** The core's last answer to a rename of this kind; only the one to this field's request is read. */
  receipt: RenameReceipt | null | undefined;
  /** The line a refusal shows. */
  failure: (answer: RenameReceipt) => ReactNode;
  label: string;
  onSend: (value: string, requestId: string) => void;
  /** The field closes: the name was saved, or the edit was left. */
  onDone: () => void;
  /** The input's own classes: its type size and weight. */
  className?: string;
  /** A counted field's box, the input and its number together: its width in the place it stands. */
  boxClassName?: string;
  data?: { [name: `data-${string}`]: string | undefined };
}) {
  const [value, setValue] = useState(name);
  const [requestId, setRequestId] = useState<string | null>(null);
  const sent = useRef(false);
  const input = useRef<HTMLInputElement>(null);
  const answer = receipt && receipt.request_id === requestId ? receipt : null;
  const failed = answer?.phase === "failed";
  const pending = requestId !== null && !failed;
  const left = limit - [...value].length;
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
  const field = (
    <Input
      ref={input}
      aria-label={label}
      {...data}
      aria-invalid={failed || (counted && left < 0) || undefined}
      aria-describedby={failed ? "name-field-failure" : undefined}
      className={cn("relative z-10 h-(--size-control-sm) min-w-0 flex-1 px-xs text-caption", className)}
      value={value}
      placeholder={placeholder}
      maxLength={counted ? undefined : limit}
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
          // The name it opened with is not one a person gave: sending it would fix an automatic title or the plan's as the name.
          if (value.trim() === name.trim()) {
            onDone();
            return;
          }
          if (left < 0) return;
          sent.current = true;
          const id = crypto.randomUUID();
          setRequestId(id);
          onSend(value, id);
        }
      }}
    />
  );
  return (
    <Tooltip open={failed}>
      <TooltipTrigger asChild>
        {counted ? (
          <span className={cn("flex min-w-0 flex-1 items-center gap-xs", boxClassName)}>
            {field}
            {left <= NAME_COUNT_FROM ? (
              <span className={cn("shrink-0 text-caption tabular-nums", left < 0 ? "text-destructive" : "text-muted-foreground")} data-name-field-left={left}>
                {left}
              </span>
            ) : null}
          </span>
        ) : field}
      </TooltipTrigger>
      <TooltipContent side="bottom" align="start" className="max-w-max whitespace-nowrap text-destructive" id="name-field-failure" role="status">
        {answer && failed ? failure(answer) : null}
      </TooltipContent>
    </Tooltip>
  );
}
