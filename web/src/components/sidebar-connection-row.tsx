// A connection request that waits for the operator, its own 내 차례 line (PRD
// external-connections B21, D-18): the asking program's face with the Needs
// You mark, `<name> 연결 요청` and how long it has waited, and what it asks
// for, on a session row's body. A press opens Settings › 외부 연결, where it
// is approved or refused; its one menu, `⋯` and right-click, refuses it, and
// it is never put away. The row leaves when the core drops the request.

import { useMemo } from "react";
import { useShallow } from "zustand/react/shallow";
import type { Actions } from "../actions";
import { deviceScope } from "../agentScope";
import { frontDeviceId, tileDevices } from "../devices";
import { connectionWords } from "../externalTools";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import { connectionAsks, pressOwnAsk, type ConnectionAsk } from "../ownAsks";
import { ownWindow } from "../pairing";
import { machineName } from "../screenMachine";
import type { Digit } from "../shortcuts";
import { useShellStore } from "../store";
import { ConnectionFace } from "./bot-mark";
import { DeviceChip } from "./device-chip";
import { Elapsed } from "./elapsed";
import { EntryContextMenu, type MenuEntry } from "./entry-menu";
import { RowTimeSlot } from "./row-time-slot";
import { SessionRowBody } from "./session-row";
import { FoldLane } from "./sidebar-agent-row";
import { StatusMark } from "./status-mark";
import { Button } from "./ui/button";
import { Keycap } from "./ui/keycap";
import { Hint } from "./ui/tooltip";

/** The requests the front device's tile counts (`tileDevices`). */
export function useFrontConnectionAsks(frontId: string): ConnectionAsk[] {
  const devices = useShellStore(useShallow((s) => tileDevices(s.rest, frontId)));
  return useMemo(() => connectionAsks(devices), [devices]);
}

/** The requests `deviceId` lists, as its map shows them; only the core's machine lists any. */
export function useConnectionAsks(deviceId: string): ConnectionAsk[] {
  const requests = useShellStore((s) => deviceScope(s.rest, deviceId)?.connection_requests);
  return useMemo(() => (requests ?? []).map((request) => ({ ...request, device_id: deviceId })), [requests, deviceId]);
}

type RowAction = "refuse";

export function SidebarConnectionRow({ ask, inset, actions, motionKey, task = false, number = null, ...data }: { ask: ConnectionAsk; inset: string; actions: Actions; motionKey?: string; /** A 태스크 row's type. */ task?: boolean; /** The digit an ⌥ hold shows on it (`numbering.ts`). */ number?: Digit | null } & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  const { title, line } = connectionWords(t, ask);
  const device = useShellStore((s) => (ask.device_id === frontDeviceId(s.rest) ? null : machineName(s.rest?.navigator?.devices, ask.device_id, t)));
  // Only this machine's own window refuses a request (B38); elsewhere the row says it waits.
  const own = useShellStore((s) => ownWindow(s.pairing));
  const name = [title, device, line].filter(Boolean).join(", ");
  const label = t("taskLens.more", { name: title });
  const items = (): MenuEntry<RowAction>[] => (own ? [{ id: "refuse", label: t("externalTools.refuse"), unavailable: null }] : []);
  const select = () => actions.refuseRequestLine(ask);
  return (
    <EntryContextMenu asChild label={label} title={title} items={items} onSelect={select} data-connection-ask-context={ask.id}>
      <li data-motion-key={motionKey} data-connection-ask={ask.id} className="group/row group/task relative flex items-start gap-xs rounded-sm pr-xs text-body hover:bg-accent" style={{ paddingLeft: inset }}>
        <Hint label={name} reveals>
          <Button
            variant="text"
            size="inline"
            aria-label={name}
            data-connection-ask-open={ask.id}
            {...data}
            className="absolute inset-0 rounded-sm focus-visible:ring-inset"
            onClick={() => pressOwnAsk(actions, { kind: "connection", ask })}
          />
        </Hint>
        <SessionRowBody
          markClassName="pointer-events-none"
          mark={<>
            <StatusMark mark="turn" />
            <ConnectionFace name={ask.name} size="row" />
          </>}
          head={<>
            <span aria-hidden="true" className={cn("pointer-events-none min-w-0 flex-1 truncate text-foreground", task && "text-caption font-medium")}>{title}</span>
            {own ? (
              <RowTimeSlot since={ask.since_unix_ms} label={label} title={title} items={items} onSelect={select}
                elapsed={{ "data-connection-ask-elapsed": "true" }} menu={{ "data-connection-ask-menu": ask.id }} more={{ "data-connection-ask-more": ask.id }} />
            ) : (
              <Elapsed since={ask.since_unix_ms} aria-hidden="true" className="pointer-events-none shrink-0 font-mono text-caption text-muted-foreground" />
            )}
            {task ? null : <FoldLane />}
          </>}
          detail={<span aria-hidden="true" className="pointer-events-none min-w-0 truncate text-warning" data-connection-ask-line="true">{line}</span>}
          foot={device ? <DeviceChip label={device} className="pointer-events-none max-w-2/5" /> : null}
        />
        {number !== null ? <Keycap number={number} /> : null}
      </li>
    </EntryContextMenu>
  );
}
