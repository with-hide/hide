// Who a phone sheet starts, on one line with its send: the agent's logo with
// the model and effort a start runs, one press that turns the sheet to
// `AgentPage`, where all three are chosen (operator 2026-12-24). The choice
// opens on what the last start chose, on the desktop or a phone (PRD
// home-device-rail D-24, B44). The start sheet and the pull request's
// hand-over draw it.

import { useLayoutEffect, useRef, type ReactNode } from "react";
import { ArrowUpIcon, CheckIcon, ChevronDownIcon, Loader2Icon } from "lucide-react";
import { AgentMark } from "../AgentMark";
import { DefaultWords, agentItemName, itemLeftWord } from "../components/agent-picker";
import { useMinuteClock } from "../components/elapsed";
import { Button } from "../components/ui/button";
import { RowButton } from "../components/ui/row-button";
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group";
import { defaultEffort, defaultModel, modelLabel, type ProviderKind } from "../agentPicker";
import { itemName } from "../agentProfiles";
import { useInterfaceTranslation } from "../i18n/translator";
import { SheetPageHead } from "./SheetPages";
import { START_KINDS, startAccount, type StartChoice, type StartSelection } from "./start";
import { usePhone } from "./store";

/** A word of the sheet's lines that opens a choice: a quiet press as tall as a finger, its name cut to one line. */
export const WORD = "h-(--size-touch-target) min-w-0 max-w-full shrink gap-xs px-sm text-title font-normal text-foreground data-[state=open]:bg-accent";

/** The mark at a word's end that says it opens. */
export function WordMark() {
  return <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />;
}

/** The mark of the row a list has chosen. */
export function Chosen() {
  return <CheckIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-primary" data-phone-start-chosen="true" />;
}

/** The sheet a row stands in, as the tests name its parts. */
type SheetName = "start" | "pr-delegate";

/** The agents as a start in the chosen place runs them: with the profile, and what is left of its account's week, where the machine lists any. */
function useAgents(selection: StartSelection) {
  const usage = usePhone((s) => s.usage);
  const now = useMinuteClock();
  return START_KINDS.map((row) => {
    const account = startAccount(selection.target, row.id, usage, now);
    return { id: row.id, label: account ? agentItemName(row.id, true) : row.label, profile: account?.profile ?? null, left: account ? account.left : undefined };
  });
}

/** The foot of a sheet that starts an agent: what joins its words (`lead`, `trail`), who starts, and the round send, lime once there is something to send. */
export function AgentRow({ selection, pending, ready, lead, trail, onOpen, onSend, send, name }: { selection: StartSelection; /** The start is on its way. */ pending: boolean; ready: boolean; lead?: ReactNode; trail?: ReactNode; /** The sheet turns to `AgentPage`. */ onOpen: () => void; onSend: () => void; /** What the send is called. */ send: string; name: SheetName }) {
  return (
    <div className="flex shrink-0 items-center gap-xs" {...{ [`data-phone-${name}-who`]: "true" }}>
      {lead ? <div className="-ml-md shrink-0">{lead}</div> : null}
      <div className="flex min-w-0 flex-1"><AgentChip selection={selection} disabled={pending} onOpen={onOpen} name={name} /></div>
      {trail}
      <Button variant={ready || pending ? "default" : "secondary"} size="icon" aria-label={send} disabled={!ready} onClick={onSend} className="size-(--size-touch-target) shrink-0 rounded-full" {...{ [`data-phone-${name}-submit`]: "true" }}>
        {pending ? <Loader2Icon aria-hidden="true" className="size-(--size-icon-lg) animate-spin" /> : <ArrowUpIcon aria-hidden="true" className="size-(--size-icon-lg)" />}
      </Button>
    </div>
  );
}

/**
 * The agent, its model and its effort as a start runs them, the default by what it runs as, or `기본` where the agent's CLI does not
 * say. An agent whose start takes no model stands by its name, and one that takes no effort says none. Short of room the model's name
 * is cut and the effort stays.
 */
function AgentChip({ selection, disabled, onOpen, name }: { selection: StartSelection; disabled: boolean; onOpen: () => void; name: SheetName }) {
  const { t } = useInterfaceTranslation();
  const { kind, model, effort, efforts, catalog } = selection;
  const agent = useAgents(selection).find((row) => row.id === kind);
  const called = agent ? itemName(t, agent.label, agent.profile) : kind;
  const byDefault = t("desk.bar.default");
  const modelWord = catalog ? (model ? modelLabel(catalog, model) : defaultModel(catalog)) : called;
  const effortWord = efforts.length > 0 ? (effort ?? defaultEffort({ kind, model }, catalog)) : null;
  // Neither known, one `기본` stands for both.
  const says = effortWord ?? (efforts.length > 0 && modelWord !== null ? byDefault : null);
  const spoken = [called, ...(catalog ? [`${t("common.model")}: ${modelWord ?? byDefault}`] : []), ...(efforts.length > 0 ? [`${t("desk.bar.effort")}: ${effortWord ?? byDefault}`] : [])].join(", ");
  return (
    // Lower than a finger's height, which its `after` reaches above and below it.
    <Button variant="secondary" disabled={disabled} aria-label={spoken} onClick={onOpen} className="relative h-(--size-control-lg) min-w-0 shrink gap-xs rounded-full border-none px-sm text-subhead font-normal text-foreground after:absolute after:inset-x-0 after:-inset-y-sm after:content-['']" {...{ [`data-phone-${name}-agent`]: kind, "data-model": model ?? "", "data-effort": effort ?? "" }}>
      <AgentMark kind={kind} profile={agent?.profile ?? null} className="size-(--size-icon)" />
      <span className="min-w-0 truncate">{modelWord ?? byDefault}</span>
      {says ? <span className="shrink-0 text-muted-foreground">{`· ${says}`}</span> : null}
      <WordMark />
    </Button>
  );
}

/** A choice of the page, chosen or not; a press applies it and stays. */
function ChoiceRow({ chosen, onPick, children, ...marks }: { chosen: boolean; onPick: () => void; children: ReactNode } & Record<`data-${string}`, string>) {
  return (
    <RowButton role="radio" aria-checked={chosen} className="min-h-(--size-touch-target) justify-between px-none text-title hover:bg-transparent" onClick={onPick} {...marks}>
      <span className="min-w-0 truncate">{children}</span>
      {chosen ? <Chosen /> : null}
    </RowButton>
  );
}

const HEAD = "text-body text-muted-foreground";

/**
 * The page a sheet turns to for who starts: the agents in a row that scrolls sideways, with whose account a start here runs in and how
 * much of its week is left where the machine lists profiles; the chosen agent's models, `기본` first with what it runs; and its efforts
 * as one strip. The default effort is the lit one until another is chosen, and a press on what is lit goes back to it. A press applies
 * at once and the page stays; `‹` is the one way back.
 */
export function AgentPage({ selection, choice, onChange, onBack, name }: { selection: StartSelection; choice: StartChoice; onChange: (choice: StartChoice) => void; onBack: () => void; name: SheetName }) {
  const { t } = useInterfaceTranslation();
  const { kind, model, effort, efforts, catalog } = selection;
  const agents = useAgents(selection);
  const row = useRef<HTMLDivElement>(null);
  // The chosen agent is in sight as the page opens; only the row moves, never the sheet around it.
  useLayoutEffect(() => {
    const at = row.current?.querySelector<HTMLElement>('[data-state="on"]');
    if (at) row.current!.scrollLeft = at.offsetLeft - (row.current!.clientWidth - at.offsetWidth) / 2;
  }, []);
  const listed = catalog?.state === "ready" ? catalog.models : [];
  // A remembered model the list does not have stays the one sent, so it is listed too.
  const models = model !== null && !listed.includes(model) ? [...listed, model] : listed;
  const effortDefault = defaultEffort({ kind, model }, catalog);
  const mark = (what: string, id: string) => ({ [`data-phone-${name}-${what}-option`]: id });
  const title = t("common.agent");
  return (
    <section aria-label={title} className="flex min-h-0 flex-col gap-sm" data-phone-agent-page={name}>
      <SheetPageHead title={title} onBack={onBack} />
      <div className="-mx-xl flex min-h-0 flex-col gap-md overflow-y-auto overscroll-contain px-xl">
        <ToggleGroup ref={row} type="single" variant="soft" value={kind} aria-label={title} onValueChange={(id) => { if (id) onChange({ ...choice, kind: id as ProviderKind, model: undefined, effort: undefined }); }} className="relative -mx-xl w-auto shrink-0 overflow-x-auto px-xl">
          {agents.map((one) => (
            <ToggleGroupItem key={one.id} value={one.id} variant="soft" size="touch" {...mark("kind", one.id)}>
              <AgentMark kind={one.id} profile={one.profile} className="size-(--size-icon)" />
              {itemName(t, one.label, one.profile)}
              {one.left === undefined ? null : <span className="text-body text-muted-foreground">{itemLeftWord(t, one.left)}</span>}
            </ToggleGroupItem>
          ))}
        </ToggleGroup>
        {catalog ? (
          <div className="shrink-0" role="radiogroup" aria-label={t("common.model")}>
            <h3 className={HEAD}>{t("common.model")}</h3>
            <ChoiceRow chosen={model === null} onPick={() => onChange({ ...choice, model: "" })} {...mark("model", "")}><DefaultWords value={defaultModel(catalog)} /></ChoiceRow>
            {models.map((id) => <ChoiceRow key={id} chosen={id === model} onPick={() => onChange({ ...choice, model: id })} {...mark("model", id)}>{modelLabel(catalog, id)}</ChoiceRow>)}
          </div>
        ) : null}
        {efforts.length > 0 ? (
          <div className="flex shrink-0 flex-col gap-xs">
            <h3 className={HEAD}>
              {t("desk.bar.effort")}
              {` · ${effortDefault === null ? t("desk.bar.default") : t("mobile.start.effortDefault", { value: effortDefault })}`}
            </h3>
            <ToggleGroup type="single" value={effort ?? effortDefault ?? ""} aria-label={t("desk.bar.effort")} onValueChange={(id) => onChange({ ...choice, effort: id === effortDefault ? "" : id })} className="w-full overflow-x-auto rounded-lg">
              {efforts.map((id) => <ToggleGroupItem key={id} value={id} size="touch" className="flex-1 px-xs text-body" {...mark("effort", id)}>{id}</ToggleGroupItem>)}
            </ToggleGroup>
          </div>
        ) : null}
      </div>
    </section>
  );
}
