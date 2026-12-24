import { CheckIcon, XIcon } from "lucide-react";
import type { ComponentProps, ReactNode } from "react";
import { AgentMark } from "../AgentMark";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import type { checkerState } from "../missions";
import { Button } from "./ui/button";

type CheckerState = ReturnType<typeof checkerState>;

const RING: Record<CheckerState, string> = {
  running: "border-mission-review",
  pass: "border-mission-done",
  fail: "border-mission-failed",
  waiting: "border-dashed border-mission-waiting",
};

/** The checkers' column beside a card, a tether from the card's edge to the first mark; the map puts its marks in it. */
export function SatelliteGroup({ count, dimmed, children }: { count: number; dimmed: boolean; children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  return (
    <span role="group" aria-label={t("mission.checkers")} className={cn("relative flex flex-col gap-xxs pl-xs transition-opacity", dimmed && "opacity-(--opacity-dimmed)")} data-node-satellites={count}>
      {/* The tether from the card's edge to the first mark. */}
      <span aria-hidden="true" className="absolute top-1/2 left-0 h-(--size-mission-edge) w-(--spacing-xs) -translate-y-1/2 bg-border" />
      {children}
    </span>
  );
}

/**
 * One checker's round mark beside a card of the desktop's map: its agent's
 * mark inside a ring of its state's colour, a small check or x once it
 * answered. `label` is its accessible name, `role` the line it checks; what a
 * press opens is the map's.
 */
export function SatelliteMark({ agent, state, profile = null, label, role, className, ...props }: { agent: string; state: CheckerState; profile?: string | null; label: string; role: string } & Omit<ComponentProps<typeof Button>, "children">) {
  return (
    <Button
      {...props}
      variant="ghost"
      size="icon-xs"
      aria-label={label}
      aria-description={role}
      className={cn("relative flex size-(--size-icon-lg) shrink-0 items-center justify-center rounded-full border-2 bg-card p-0", RING[state], className)}
      data-node-satellite={agent}
      data-checker-state={state}
    >
      <AgentMark kind={agent} profile={profile} className="size-(--size-agent-mark)!" />
      {state === "pass" || state === "fail" ? (
        <span aria-hidden="true" className={cn("absolute -right-xs -bottom-xs flex size-(--size-agent-mark) items-center justify-center rounded-full text-status-foreground ring-2 ring-background", state === "pass" ? "bg-mission-done" : "bg-mission-failed")}>
          {state === "pass" ? <CheckIcon strokeWidth={3} className="size-full p-px" /> : <XIcon strokeWidth={3} className="size-full p-px" />}
        </span>
      ) : null}
    </Button>
  );
}
