// A Hide Bot thread that asks the operator, its own 내 차례 line (PRD
// hide-bot-threads D-29, B53, B54; Doop frame ⑦): the Hide face with the
// Needs You mark, the thread's first post cut to one line, how long it has
// waited, and a second line of what it asks. A waiting card says what it
// asks leave for; a reply Hide AI read as a question says that question.
// The core names the threads (`agent_scope.desk_asks`) and holds the words
// (`desk_threads.asks`); a press opens the thread's replies tab from any screen.

import { useMemo } from "react";
import type { Actions } from "../actions";
import { deviceScope } from "../agentScope";
import { HideBotFace } from "../AgentMark";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import { deskAskLine, deskAsks, everyDeviceDeskAsks, type DeskAsk } from "../ownAsks";
import { useShellStore } from "../store";
import { Elapsed } from "./elapsed";
import { FoldLane } from "./sidebar-agent-row";
import { SessionRowBody } from "./session-row";
import { StatusMark } from "./status-mark";
import { Button } from "./ui/button";
import { Hint } from "./ui/tooltip";

/** Every device's Hide Bot asks, the front device's first (`everyDeviceDeskAsks`). */
export function useEveryDeviceDeskAsks(frontId: string): DeskAsk[] {
  const rest = useShellStore((s) => s.rest);
  const section = useShellStore((s) => s.deskThreads);
  return useMemo(() => everyDeviceDeskAsks(rest, section, frontId), [rest, section, frontId]);
}

/** One device's Hide Bot asks, as a map of that device lists them beside its automations. */
export function useDeskAsks(deviceId: string | null | undefined): DeskAsk[] {
  const ids = useShellStore((s) => (deviceId ? deviceScope(s.rest, deviceId)?.desk_asks : undefined));
  const section = useShellStore((s) => s.deskThreads);
  return useMemo(() => (deviceId && ids ? deskAsks(section, ids, deviceId) : []), [section, ids, deviceId]);
}

/** `motionKey` names the row for a list that slides its rows (`ListMotion`). */
export function SidebarDeskAskRow({ ask, inset, actions, className, motionKey, ...data }: { ask: DeskAsk; inset: string; actions: Actions; className?: string; motionKey?: string } & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  const line = deskAskLine(ask, t);
  const name = [ask.title, t("desk.name"), line].join(", ");
  return (
    <li data-motion-key={motionKey} data-desk-ask={ask.thread} data-desk-ask-kind={ask.ask.kind} className={cn("group/row relative flex items-start gap-xs rounded-sm py-xs pr-xs text-body hover:bg-accent", className)} style={{ paddingLeft: inset }}>
      <Hint label={name} reveals>
        <Button
          variant="text"
          size="inline"
          aria-label={name}
          data-desk-ask-open={ask.thread}
          {...data}
          className="absolute inset-0 rounded-sm focus-visible:ring-inset"
          onClick={() => actions.openDeskThread(ask.thread)}
        />
      </Hint>
      <SessionRowBody
        markClassName="pointer-events-none"
        mark={<>
          <StatusMark mark="turn" />
          <HideBotFace className="size-(--size-agent-badge-compact)" />
        </>}
        head={<>
          <span aria-hidden="true" className="pointer-events-none min-w-0 flex-1 truncate text-foreground">{ask.title}</span>
          <Elapsed since={ask.since_unix_ms} aria-hidden="true" className="pointer-events-none shrink-0 font-mono text-caption text-muted-foreground" data-desk-ask-elapsed="true" />
          <FoldLane />
        </>}
      >
        <span aria-hidden="true" className="pointer-events-none flex min-w-0 items-baseline leading-(--size-sidebar-line-detail)">
          <span className="min-w-0 truncate text-caption text-warning" data-desk-ask-line="true">{line}</span>
        </span>
      </SessionRowBody>
    </li>
  );
}
