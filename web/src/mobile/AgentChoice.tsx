// Who a phone sheet starts: the agent, its model and its effort, each a menu
// over the word pressed, as the desktop's picker draws them on one line
// (`components/agent-picker.tsx`). The choice opens on what the last start
// chose, on the desktop or a phone (PRD home-device-rail D-24, B44). The start
// sheet and the pull request's hand-over draw it.

import type { ReactNode } from "react";
import { ArrowUpIcon, ChevronDownIcon, Loader2Icon } from "lucide-react";
import { AgentMark } from "../AgentMark";
import { AgentItemLabel, DefaultWords, agentItemName, itemLeftWord } from "../components/agent-picker";
import { useMinuteClock } from "../components/elapsed";
import { Button } from "../components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuTrigger } from "../components/ui/dropdown-menu";
import { defaultEffort, defaultModel, modelLabel, type ProviderKind } from "../agentPicker";
import { itemName } from "../agentProfiles";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { START_KINDS, startAccount, type StartChoice, type StartSelection } from "./start";
import { usePhone } from "./store";

/** A word of the sheet's lines that opens a choice: a quiet press as tall as a finger, its name cut to one line. */
export const WORD = "h-(--size-touch-target) min-w-0 max-w-full shrink gap-xs px-sm text-title font-normal text-foreground data-[state=open]:bg-accent";

/** The mark at a word's end that says it opens. */
export function WordMark() {
  return <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm) text-muted-foreground" />;
}

/** The sheet a row stands in, as the tests name its parts. */
type SheetName = "start" | "pr-delegate";

/** The foot of a sheet that starts an agent: who starts, and the round send, lime once there is something to send. */
export function AgentRow({ selection, choice, pending, ready, onChange, onSend, send, name }: { selection: StartSelection; choice: StartChoice; /** The start is on its way. */ pending: boolean; ready: boolean; onChange: (choice: StartChoice) => void; onSend: () => void; /** What the send is called. */ send: string; name: SheetName }) {
  return (
    // Where the three words do not fit, at the largest text, the effort goes under the model rather than cutting either.
    <div className="flex shrink-0 items-end gap-xs" {...{ [`data-phone-${name}-who`]: "true" }}>
      <AgentChoice selection={selection} choice={choice} disabled={pending} onChange={onChange} name={name} />
      <Button variant={ready || pending ? "default" : "secondary"} size="icon" aria-label={send} disabled={!ready} onClick={onSend} className="size-(--size-touch-target) shrink-0 rounded-full" {...{ [`data-phone-${name}-submit`]: "true" }}>
        {pending ? <Loader2Icon aria-hidden="true" className="size-(--size-icon-lg) animate-spin" /> : <ArrowUpIcon aria-hidden="true" className="size-(--size-icon-lg)" />}
      </Button>
    </div>
  );
}

/** A menu row's value for the agent's own default, which no model or effort is called. */
const DEFAULT = "__cli_default";

type Row = { id: string; children: ReactNode; trailing?: string };

/** One word and the menu it opens; `mark` names both for the tests, `data-phone-<mark>` on the word and `-option` on each row. */
function ChoiceMenu({ mark, label, value, rows, disabled, className, onPick, children }: { mark: string; label: string; value: string; rows: readonly Row[]; disabled: boolean; className?: string; onPick: (id: string) => void; children: ReactNode }) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="ghost" disabled={disabled} aria-label={label} className={cn(WORD, "gap-xxs px-xs", className)} {...{ [`data-phone-${mark}`]: value }}>
          {children}
          <WordMark />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" collisionPadding={8} keepsField className="rounded-lg" {...{ [`data-phone-${mark}-menu`]: "true" }}>
        <DropdownMenuRadioGroup value={value || DEFAULT} onValueChange={(id) => onPick(id === DEFAULT ? "" : id)}>
          {rows.map((row) => (
            <DropdownMenuRadioItem key={row.id || DEFAULT} value={row.id || DEFAULT} indicator="check" trailing={row.trailing} className="min-h-(--size-touch-target) rounded-md text-title" {...{ [`data-phone-${mark}-option`]: row.id }}>
              {row.children}
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/**
 * The agent by its logo alone, its menu saying whose account a start runs in and how much of its week is left where the machine lists
 * profiles; the model and the effort, `기본` first with what it runs as. An agent whose start takes no model or effort draws no word for
 * it, and neither does a computer that takes no effort from a phone.
 */
function AgentChoice({ selection, choice, disabled, onChange, name }: { selection: StartSelection; choice: StartChoice; disabled: boolean; onChange: (choice: StartChoice) => void; name: SheetName }) {
  const { t } = useInterfaceTranslation();
  const usage = usePhone((s) => s.usage);
  const now = useMinuteClock();
  const { kind, model, effort, efforts, catalog } = selection;
  // An agent as the desktop's menu says it: with the profile a start here runs with, where the machine lists any.
  const agents = START_KINDS.map((row) => {
    const account = startAccount(selection.target, row.id, usage, now);
    return { id: row.id, label: account ? agentItemName(row.id, true) : row.label, profile: account?.profile ?? null, trailing: account ? itemLeftWord(t, account.left) : undefined };
  });
  const chosen = agents.find((row) => row.id === kind);
  const listed = catalog?.state === "ready" ? catalog.models : [];
  // A remembered model the list does not have stays the one sent, so it is listed too.
  const models = model !== null && !listed.includes(model) ? [...listed, model] : listed;
  const byDefault = (value: string | null): Row => ({ id: "", children: <DefaultWords value={value} /> });
  const modelDefault = defaultModel(catalog);
  const effortDefault = defaultEffort({ kind, model }, catalog);
  const words = (picked: string | null, value: string | null) => <span className="min-w-0 truncate">{picked ?? <DefaultWords value={value} />}</span>;
  const spoken = (what: string, picked: string | null, value: string | null) => `${what}: ${picked ?? (value === null ? t("desk.bar.default") : t("desk.bar.defaultIs", { value }))}`;
  const modelName = model && modelLabel(catalog, model);
  return (
    <div className="-ml-xs flex min-w-0 flex-1 flex-wrap items-center">
      <ChoiceMenu
        mark={`${name}-kind`}
        label={chosen ? itemName(t, chosen.label, chosen.profile) : kind}
        value={kind}
        disabled={disabled}
        className="shrink-0"
        rows={agents.map((row) => ({ id: row.id, trailing: row.trailing, children: <AgentItemLabel kind={row.id} label={row.label} profile={row.profile} className="min-w-0 truncate" /> }))}
        onPick={(id) => onChange({ ...choice, kind: id as ProviderKind, model: undefined, effort: undefined })}
      >
        <AgentMark kind={kind} profile={chosen?.profile ?? null} className="size-(--size-icon-lg)" />
      </ChoiceMenu>
      {catalog ? (
        <ChoiceMenu
          mark={`${name}-model`}
          label={spoken(t("common.model"), modelName, modelDefault)}
          value={model ?? ""}
          disabled={disabled || listed.length === 0}
          rows={[byDefault(modelDefault), ...models.map((id) => ({ id, children: modelLabel(catalog, id) }))]}
          onPick={(id) => onChange({ ...choice, model: id })}
        >
          {words(modelName, modelDefault)}
        </ChoiceMenu>
      ) : null}
      {efforts.length > 0 ? (
        <ChoiceMenu
          mark={`${name}-effort`}
          label={spoken(t("desk.bar.effort"), effort, effortDefault)}
          value={effort ?? ""}
          disabled={disabled}
          rows={[byDefault(effortDefault), ...efforts.map((id) => ({ id, children: id }))]}
          onPick={(id) => onChange({ ...choice, effort: id })}
        >
          {words(effort, effortDefault)}
        </ChoiceMenu>
      ) : null}
    </div>
  );
}
