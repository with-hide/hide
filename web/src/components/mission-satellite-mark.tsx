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

/** The checkers' column beside a card, a tether from the card's edge to the first mark; each map puts its own marks in it. */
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
 * One checker's round mark, the same on the desktop's map and the phone's:
 * its agent's mark inside a ring of its state's colour, a small check or x
 * once it answered. `label` is its accessible name, `role` the line it checks;
 * what a press opens is the map's. On a touch screen (`touch`) the press is a
 * touch target's size around the same ring, its margins taking the extra back
 * so the column stands where the desktop's does.
 */
export function SatelliteMark({ agent, state, profile = null, label, role, touch = false, className, ...props }: { agent: string; state: CheckerState; profile?: string | null; label: string; role: string; touch?: boolean } & Omit<ComponentProps<typeof Button>, "children">) {
  const ring = cn("relative flex size-(--size-icon-lg) shrink-0 items-center justify-center rounded-full border-2 bg-card p-0", RING[state]);
  const face = (
    <>
      <AgentMark kind={agent} profile={profile} className="size-(--size-agent-mark)!" />
      {state === "pass" || state === "fail" ? (
        <span aria-hidden="true" className={cn("absolute -right-xs -bottom-xs flex size-(--size-agent-mark) items-center justify-center rounded-full text-status-foreground ring-2 ring-background", state === "pass" ? "bg-mission-done" : "bg-mission-failed")}>
          {state === "pass" ? <CheckIcon strokeWidth={3} className="size-full p-px" /> : <XIcon strokeWidth={3} className="size-full p-px" />}
        </span>
      ) : null}
    </>
  );
  return (
    <Button
      {...props}
      variant="ghost"
      size="icon-xs"
      aria-label={label}
      aria-description={role}
      // The touch press is (touch target - ring) / 2 = spacing-md larger on each side, and gives it back in its margin.
      className={cn(touch ? "-m-md size-(--size-touch-target) rounded-full p-0 hover:bg-transparent active:bg-transparent" : ring, className)}
      data-node-satellite={agent}
      data-checker-state={state}
    >
      {touch ? <span aria-hidden="true" className={ring} data-node-satellite-face="true">{face}</span> : face}
    </Button>
  );
}
