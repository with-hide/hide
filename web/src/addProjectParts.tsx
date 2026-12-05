// The lines every view of Add a project shares (Doop page 프로젝트 추가 리디자인
// 12-05). A view past the first reads as one head line, ← its title and the
// machine it works on; every view ends in one foot line, where the project
// lands and the view's one primary action at the right, so Add, Clone, Create
// and Add N stand in the same place; and Clone and Create name their parent
// folder in the same location field.

import { ArrowLeftIcon, FolderOpenIcon } from "lucide-react";
import type { ReactNode } from "react";
import { DeviceChip } from "./components/device-chip";
import { Button } from "./components/ui/button";
import { DialogFooter, DialogHeader, DialogTitle } from "./components/ui/dialog";
import { Input } from "./components/ui/input";
import { Hint } from "./components/ui/tooltip";
import { useInterfaceTranslation } from "./i18n/client";

type Data = Record<`data-${string}`, string | undefined>;

/** The machine a view works on, as the head names it. */
export type ViewDevice = { label: string; local: boolean };

/** A view's head: Back, its title and the machine, on one line (the dialog's × keeps the corner). */
export function ViewHead({ title, device, onBack, backDisabled = false, back }: { title: string; device: ViewDevice; onBack: () => void; backDisabled?: boolean; back: Data }) {
  const { t } = useInterfaceTranslation();
  return (
    <DialogHeader className="flex-row items-center gap-xxs pl-md pr-xxxl" data-add-project-head="view">
      <Hint label={t("common.back")}>
        <Button type="button" variant="ghost" size="icon-sm" aria-label={t("common.back")} disabled={backDisabled} onClick={onBack} {...back}>
          <ArrowLeftIcon />
        </Button>
      </Hint>
      <DialogTitle className="min-w-0 flex-1 truncate">{title}</DialogTitle>
      <DeviceChip label={device.label} local={device.local} variant="inline" className="shrink-0 text-body" />
    </DialogHeader>
  );
}

/** A view's foot: where the project lands, at the left, and the view's one primary action at the right. */
export function ViewFoot({ place, children, ...data }: { place: ReactNode; children: ReactNode } & Data) {
  return (
    <DialogFooter className="flex-nowrap border-t border-hairline pt-md" data-add-project-foot="true" {...data}>
      <div className="flex min-w-0 flex-1 items-center gap-xs text-caption text-muted-foreground">{place}</div>
      {children}
    </DialogFooter>
  );
}

/** A folder as the foot names it: in the code face, its last name brighter than the folders it sits in, on any system's separator. */
export function FolderPath({ path, ...data }: { path: string } & Data) {
  const cut = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  const parent = cut > 0 ? path.slice(0, cut + 1) : "";
  const last = cut > 0 ? path.slice(cut + 1) : path;
  return (
    <span className="min-w-0 truncate font-mono text-caption text-muted-foreground" title={path} {...data}>
      {parent}
      <span className="text-foreground">{last}</span>
    </span>
  );
}

/** A field's name over it, the same in every view. */
export function Field({ label, htmlFor, children }: { label: string; htmlFor: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col gap-xs">
      <label htmlFor={htmlFor} className="text-caption font-medium text-subtle-foreground">
        {label}
      </label>
      {children}
    </div>
  );
}

/**
 * Where Clone or Create makes its folder: the parent in a field with a folder mark at its end that picks
 * another. With `onChange` the parent can be typed too (Clone); without it the field only shows the parent,
 * and pressing it picks one (Create).
 */
export function LocationField({
  id,
  value,
  onChange,
  onPick,
  disabled = false,
  field,
  pick,
}: {
  id: string;
  value: string;
  onChange?: (value: string) => void;
  onPick: () => void;
  disabled?: boolean;
  field: Data;
  pick: Data;
}) {
  const { t } = useInterfaceTranslation();
  return (
    <Field label={t("addProject.location")} htmlFor={id}>
      <Input
        id={id}
        mono
        value={value}
        disabled={disabled}
        spellCheck={false}
        readOnly={onChange === undefined}
        className={onChange === undefined ? "cursor-pointer" : undefined}
        onChange={onChange ? (event) => onChange(event.target.value) : undefined}
        onClick={onChange ? undefined : onPick}
        end={
          <Hint label={t("addProject.chooseLocation")}>
            <Button type="button" variant="ghost" size="icon-xs" disabled={disabled} aria-label={t("addProject.chooseLocation")} onClick={onPick} {...pick}>
              <FolderOpenIcon className="size-(--size-icon)" />
            </Button>
          </Hint>
        }
        {...field}
      />
    </Field>
  );
}
