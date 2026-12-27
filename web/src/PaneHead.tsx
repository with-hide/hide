import { MessageCircleMoreIcon } from "lucide-react";
import type { ComponentProps, ReactNode } from "react";
import { Button } from "./components/ui/button";
import { Hint } from "./components/ui/tooltip";
import { useInterfaceTranslation } from "./i18n/client";
import { cn } from "./lib/utils";

/**
 * The head of a session's pane, one row (docs/ui-behavior/agent-panes.md), wherever the session is drawn: a pane's
 * head in the Workspace and the head of the session beside a Hide Bot thread draw through this, so the two read
 * alike. On its left the session, its state and what it made, one row that gives up its width first and clips at its
 * end; then its tools (`children`), which stay whole at any width. It is the container of its own width, so a chip
 * folds below the pane head breakpoints (`pane-head-narrow`, `pane-head-tight`) by the room this head has. `focused`
 * is the pane that holds the keyboard: its title stays foreground while unfocused panes are muted and veiled.
 * `asks` is a pane whose row under the head asks the operator (`PaneAskRow`): the two read as one head, with no line
 * between them, and the title steps back so the question is what stands out.
 * `surface` picks the head's ground: `"card"` (default, for Desk and non-canvas hosts) paints `bg-card` with a bottom
 * hairline; `"pane"` (for rounded workspace pane cards) paints `bg-background` seamlessly into the terminal.
 * `marked` is the keyboard pane among other panes on screen: its head steps up to `bg-card` beside the veiled ones; the
 * pane is found at a glance by the ring it draws once when the operator arrives at it (`PaneArriveRing`), not by a line
 * kept on its head (operator 2026-12-20).
 */
export function PaneHeadBar({ left, focused = false, marked = false, asks = false, surface = "card", className, children, ...props }: Omit<ComponentProps<"header">, "children"> & { left: ReactNode; children: ReactNode; focused?: boolean; marked?: boolean; asks?: boolean; surface?: "card" | "pane" }) {
  return (
    <>
      <header
        className={cn(
          "group/header @container/pane relative flex h-(--size-pane-header) shrink-0 items-center gap-sm pl-sm pr-[calc((var(--size-tab-overflow-control)-var(--size-control-sm))/2)] text-caption",
          surface === "pane" && !marked ? "bg-background" : "bg-card",
          focused && !asks ? "text-foreground" : "text-muted-foreground",
          className,
        )}
        data-pane-head-marked={marked ? "true" : undefined}
        {...props}
      >
        {/* A Workspace pane's head moves the pane from a press on this row (`paneMoveStartTarget`); elsewhere nothing reads it. */}
        <div data-pane-move-row="true" className="flex min-w-0 flex-1 items-center gap-sm self-stretch overflow-hidden">{left}</div>
        {children}
      </header>
      {surface === "card" ? <div className={cn("h-(--size-hairline) shrink-0", asks ? "bg-card" : "bg-border")} /> : null}
    </>
  );
}

/**
 * The head's switch between a session's terminal and its conversation (`⌘J`, `desk_terminal`): one icon, drawn in the
 * accent's `tint` while the conversation shows, the terminal showing otherwise. `pending` is a session whose
 * conversation is still being found, `blocked` a pane that cannot change now (it is moving); either leaves the press
 * inert, dimmed.
 */
export function ConversationToggle({ shown, pending = false, blocked = false, chord, onToggle, className, ...props }: Omit<ComponentProps<typeof Button>, "onClick" | "children"> & {
  shown: boolean;
  pending?: boolean;
  blocked?: boolean;
  chord: string | null;
  onToggle: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const inert = pending || blocked;
  return (
    <Hint label={t(pending ? "panes.conversation.pending" : "panes.conversation.show")} shortcut={chord || undefined}>
      <Button
        variant={shown ? "tint" : "ghost"}
        size="icon-sm"
        className={cn("shrink-0 aria-disabled:opacity-(--opacity-disabled)", className)}
        aria-label={t("panes.conversation.show")}
        aria-pressed={shown}
        aria-disabled={inert}
        onClick={() => {
          if (!inert) onToggle();
        }}
        {...props}
      >
        <MessageCircleMoreIcon aria-hidden="true" />
      </Button>
    </Hint>
  );
}
