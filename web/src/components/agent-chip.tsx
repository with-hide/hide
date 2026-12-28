// Who runs a phone's next words, and the choice of it: the agent's logo with the model and effort it runs as one chip, and the rows a
// sheet chooses them in. The start sheet and a pull request's hand-over (`web/src/mobile/AgentChoice.tsx`) and a bot's box on the phone
// (`DeskAgentBar` at the phone's size, `components/desk/desk-composer.tsx`) draw these parts, so the same choice looks the same wherever the phone offers it
// (docs/DESIGN_GUIDE.md, The phone; operator 2026-12-24 and 2026-12-25).

import type { ReactNode } from "react";
import { CheckIcon, ChevronDownIcon } from "lucide-react";
import { AgentMark } from "../AgentMark";
import { cn } from "../lib/utils";
import { DefaultMark } from "./default-mark";
import { Button } from "./ui/button";
import { RowButton } from "./ui/row-button";
import { ToggleGroup, ToggleGroupItem } from "./ui/toggle-group";

/** The chip's look, lower than a finger's height, which its `after` reaches above and below it. */
const CHIP = "relative h-(--size-control-lg) min-w-0 shrink gap-xs rounded-full border-none px-sm text-subhead font-normal text-foreground after:absolute after:inset-x-0 after:-inset-y-sm after:content-['']";

/** The mark at a word's end that says it opens. */
export function WordMark() {
  return <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />;
}

/** The mark of the row a list has chosen. */
export function Chosen() {
  return <CheckIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-primary" data-phone-start-chosen="true" />;
}

/**
 * The agent, its model and its effort as one chip: the logo, the model's words and `· effort`, which leaves where both do not fit, so the
 * model is read whole before anything (a phone's box with ■ beside it).
 * `label` is its name read aloud, and `sheet` says a press opens a sheet of its own rather than the page of the sheet it stands in.
 * With no `onOpen` it only says them, with no chevron, where nothing can be changed here.
 */
export function AgentChip({ kind, profile, model, effort, label, sheet = false, disabled = false, onOpen, ...data }: { kind: string | null; profile: string | null; model: string; effort: string | null; label: string; sheet?: boolean; disabled?: boolean; onOpen?: () => void } & Record<`data-${string}`, string | undefined>) {
  const face = (
    <>
      {kind ? <AgentMark kind={kind} profile={profile} className="size-(--size-icon)" /> : null}
      <span className="flex h-[1.5em] min-w-0 flex-wrap gap-x-xs overflow-hidden leading-normal">
        <span className="max-w-full truncate">{model}</span>
        {effort ? <span className="text-muted-foreground">{`· ${effort}`}</span> : null}
      </span>
    </>
  );
  if (!onOpen) return <span role="note" aria-label={label} className={cn(CHIP, "inline-flex items-center bg-secondary")} {...data}>{face}</span>;
  return (
    <Button variant="secondary" disabled={disabled} aria-label={label} aria-haspopup={sheet ? "dialog" : undefined} onClick={onOpen} className={CHIP} {...data}>
      {face}
      <WordMark />
    </Button>
  );
}

/** The quiet head over a group of a sheet's rows. */
export function ChoiceHead({ children }: { children: ReactNode }) {
  return <h3 className="text-body text-muted-foreground">{children}</h3>;
}

/** A choice of a sheet, chosen or not; a press applies it and the sheet stays. `byDefault` marks what the agent runs when none is chosen, `after` stands before the check, `under` on a line of its own. */
export function ChoiceRow({ chosen, byDefault = false, disabled = false, onPick, after, under, children, ...marks }: { chosen: boolean; byDefault?: boolean; disabled?: boolean; onPick: () => void; after?: ReactNode; under?: ReactNode; children: ReactNode } & Record<`data-${string}`, string | undefined>) {
  return (
    <RowButton role="radio" aria-checked={chosen} disabled={disabled} className="min-h-(--size-touch-target) justify-between gap-sm px-none text-title hover:bg-transparent disabled:opacity-(--opacity-disabled)" onClick={onPick} {...marks}>
      <span className="flex min-w-0 flex-col">
        <span className="flex min-w-0 items-center">
          <span className="min-w-0 truncate">{children}</span>
          {byDefault ? <DefaultMark /> : null}
        </span>
        {under ? <span className="whitespace-normal break-keep text-body text-muted-foreground">{under}</span> : null}
      </span>
      <span className="flex shrink-0 items-center gap-sm">
        {after}
        {chosen ? <Chosen /> : null}
      </span>
    </RowButton>
  );
}

/** The efforts as one strip; the lit one is `value`, `byDefault` wears the default's dot under its word, which widens no cell, a press on another picks it, and a press on the lit one says `""`. */
export function EffortStrip({ efforts, value, byDefault, label, onPick, mark }: { efforts: readonly { id: string; label: string }[]; value: string; byDefault: string | null; label: string; onPick: (id: string) => void; mark?: (id: string) => Record<`data-${string}`, string> }) {
  return (
    <ToggleGroup type="single" value={value} aria-label={label} onValueChange={onPick} className="w-full overflow-x-auto rounded-lg">
      {efforts.map((one) => <ToggleGroupItem key={one.id} value={one.id} size="touch" className="relative flex-1 px-xs text-body" {...mark?.(one.id)}>{one.label}{one.id === byDefault ? <DefaultMark className="absolute inset-x-0 bottom-0 mx-auto" /> : null}</ToggleGroupItem>)}
    </ToggleGroup>
  );
}
