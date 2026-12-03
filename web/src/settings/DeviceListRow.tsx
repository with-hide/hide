// One device of Settings › Devices, the same row for every kind (mission-127,
// Doop ① ②): this computer, a paired Hide, a device reached over SSH or WSL
// and a phone. Its icon, its name with the one word that says how it is
// reached, one sentence under the name, which turns the warning colour when
// it is a problem, one thing at the right (the action its state offers, else
// its state) and ⋯. What each kind says is `rowLines.ts`; the caller hands
// in its button, its menu, what opens under it and what grows under it.

import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { DeviceTile } from "../components/device-tile";
import { Row, Status, type RowFold } from "../components/settings-rows";
import { cn } from "../lib/utils";
import type { RowLine } from "./rowLines";

export function DeviceListRow({
  icon,
  name,
  badge,
  say,
  action,
  menu,
  fold,
  detail,
  nameMark,
  ...data
}: {
  icon: LucideIcon;
  name: string;
  /** The word beside the name that says how it is reached (서버, SSH, WSL). */
  badge?: ReactNode;
  say: RowLine;
  /** The one action the row's state offers; it stands where the state would. */
  action?: ReactNode;
  menu?: ReactNode;
  fold?: RowFold;
  /** What grows under the row because the operator acts on it now (a sign-in, a changed server key, a part of Hide's kit). */
  detail?: ReactNode;
  /** Marks a test reads the name by. */
  nameMark?: Record<`data-${string}`, string>;
} & Record<`data-${string}`, string>) {
  const status = action ? null : say.status;
  return (
    <Row
      {...data}
      // Tiles line the rows up, so a row that opens draws no arrow and one that does not keeps no place for it.
      fold={fold === undefined || fold === "none" ? undefined : { ...fold, arrow: false }}
      label={
        <span className={cn("flex min-w-0 items-center gap-md", say.dimmed && "opacity-(--opacity-dimmed)")} data-device-dimmed={say.dimmed ? "true" : undefined}>
          <DeviceTile icon={icon} />
          <span className="flex min-w-0 flex-col">
            <span className="flex min-w-0 flex-wrap items-center gap-x-xs">
              <span className="break-words font-semibold" {...nameMark}>{name}</span>
              {badge}
            </span>
            {say.line ? (
              <span className={cn("break-words break-keep text-body", say.warn ? "text-warning" : "text-muted-foreground")} data-device-line={say.warn ? "warn" : "muted"}>
                {say.line}
              </span>
            ) : null}
          </span>
        </span>
      }
      detail={detail ? <div className="pl-[calc(var(--size-control-lg)+var(--spacing-md))]">{detail}</div> : undefined}
    >
      {status ? (
        <span className={cn(say.dimmed && "opacity-(--opacity-dimmed)")}>
          <Status tone={status.tone} data-device-status={status.tone}>{status.text}</Status>
        </span>
      ) : null}
      {action}
      {menu}
    </Row>
  );
}
