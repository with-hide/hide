// An update this computer asked of a paired machine that did not happen
// (issue 3786), its own 내 차례 line on this computer's list, the
// one way an update of another computer reaches 내 차례: the Needs You mark
// and that computer's letters as its rail tile draws them, `<name>
// 업데이트하지 못했어요` and how long ago, and why, on a session row's body. A
// press opens that computer's screen, whose `?` asks again; the row leaves
// when that computer runs a newer Hide or is asked again.

import type { Actions } from "../actions";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import { pressOwnAsk, type PeerUpdateAsk } from "../ownAsks";
import { appUpdateFailure, appUpdateUnconfirmed } from "../pairing";
import type { Digit } from "../shortcuts";
import { tileMonogram } from "../tileMonogram";
import { Elapsed } from "./elapsed";
import { SessionRowBody } from "./session-row";
import { FoldLane } from "./sidebar-agent-row";
import { StatusMark } from "./status-mark";
import { Button } from "./ui/button";
import { Keycap } from "./ui/keycap";
import { Hint } from "./ui/tooltip";

export function SidebarPeerUpdateRow({ ask, inset, actions, motionKey, task = false, number = null, ...data }: { ask: PeerUpdateAsk; inset: string; actions: Actions; motionKey?: string; /** A 태스크 row's type. */ task?: boolean; /** The digit an ⌥ hold shows on it (`numbering.ts`). */ number?: Digit | null } & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  const title = t(appUpdateUnconfirmed(ask.update) ? "sidebar.peerUpdate.unconfirmedTitle" : "sidebar.peerUpdate.title", { name: ask.name });
  const reason = appUpdateFailure(ask.update);
  const line = reason ? t(reason) : "";
  const name = [title, line].filter(Boolean).join(", ");
  return (
    <li data-motion-key={motionKey} data-peer-update-ask={ask.peer} className="group/row group/task relative flex items-start gap-xs rounded-sm pr-xs text-body hover:bg-accent" style={{ paddingLeft: inset }}>
      <Hint label={name} reveals>
        <Button
          variant="text"
          size="inline"
          aria-label={name}
          data-peer-update-ask-open={ask.peer}
          {...data}
          className="absolute inset-0 rounded-sm focus-visible:ring-inset"
          onClick={() => pressOwnAsk(actions, { kind: "peer_update", ask })}
        />
      </Hint>
      <SessionRowBody
        markClassName="pointer-events-none"
        mark={<>
          <StatusMark mark="turn" />
          <span aria-hidden="true" className="flex size-(--size-icon-lg) shrink-0 items-center justify-center rounded-sm bg-secondary text-micro font-semibold text-subtle-foreground">{tileMonogram(ask.name)}</span>
        </>}
        head={<>
          <span aria-hidden="true" className={cn("pointer-events-none min-w-0 flex-1 truncate text-foreground", task && "text-caption font-medium")}>{title}</span>
          <Elapsed since={ask.since_unix_ms} aria-hidden="true" className="pointer-events-none shrink-0 font-mono text-caption text-muted-foreground" />
          {task ? null : <FoldLane />}
        </>}
        detail={<span aria-hidden="true" className="pointer-events-none min-w-0 truncate text-warning" data-peer-update-ask-line="true">{line}</span>}
      />
      {number !== null ? <Keycap number={number} /> : null}
    </li>
  );
}
