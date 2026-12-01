// A Hide Bot thread that asks the operator, its own 내 차례 line (PRD
// hide-bot-threads D-29, B53, B54; Doop frame ⑦): the Hide face with the
// Needs You mark, the thread's first post cut to one line, how long it has
// waited, and a second line of what it asks. A waiting card says what it
// asks leave for; a reply Hide AI read as a question says that question.
// The core names the threads (`agent_scope.desk_asks`) and holds the words
// (`desk_threads.asks`); a press opens the thread's replies tab from any screen.

import { useMemo } from "react";
import type { Actions } from "../actions";
import { HideBotFace } from "../AgentMark";
import { useInterfaceTranslation } from "../i18n/client";
import type { MessageKey } from "../i18n/catalogs";
import { cn } from "../lib/utils";
import { deskAsks, type DeskAsk } from "../ownAsks";
import type { DeskCardKind } from "../snapshot";
import { useShellStore } from "../store";
import { Elapsed } from "./elapsed";
import { FoldLane } from "./sidebar-agent-row";
import { SessionRowBody } from "./session-row";
import { StatusMark } from "./status-mark";
import { Button } from "./ui/button";
import { Hint } from "./ui/tooltip";

const CARD_ASK: Record<DeskCardKind, MessageKey> = {
  command: "desk.ask.command",
  edit: "desk.ask.edit",
  read: "desk.ask.read",
  other: "desk.ask.other",
};

/** Every device's Hide Bot asks, the front device's first, as the sidebar's 내 차례 lists every device's rows; only the machine that runs Hide Bot names any. */
export function useEveryDeviceDeskAsks(frontId: string): DeskAsk[] {
  const devices = useShellStore((s) => s.rest?.navigator?.devices);
  const section = useShellStore((s) => s.deskThreads);
  return useMemo(() => {
    if (!devices) return [];
    const ordered = [...devices.filter((device) => device.id === frontId), ...devices.filter((device) => device.id !== frontId)];
    return ordered.flatMap((device) => deskAsks(section, device.agent_scope.desk_asks ?? [], device.id));
  }, [devices, section, frontId]);
}

/** What the thread asks, as its 내 차례 line's second line and its notice's body say it (D-29). */
export function deskAskLine(ask: Pick<DeskAsk, "ask">, t: ReturnType<typeof useInterfaceTranslation>["t"]): string {
  return ask.ask.kind === "approval" ? t(CARD_ASK[ask.ask.card]) : ask.ask.line;
}

export function SidebarDeskAskRow({ ask, inset, actions, className, ...data }: { ask: DeskAsk; inset: string; actions: Actions; className?: string } & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  const line = deskAskLine(ask, t);
  const name = [ask.title, t("desk.name"), line].join(", ");
  return (
    <li data-desk-ask={ask.thread} data-desk-ask-kind={ask.ask.kind} className={cn("group/row relative flex items-start gap-xs rounded-sm py-xs pr-xs text-body hover:bg-accent", className)} style={{ paddingLeft: inset }}>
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
