import type { TFunction } from "i18next";
import { useEffect, type ReactNode } from "react";
import type { Actions } from "../actions";
import { AgentMark } from "../AgentMark";
import { agentProductName } from "../agentAdapters";
import { defaultEffort, defaultModelId, effortsFor, effortToSend, modelLabel, modelToSend, pickedChoice, selectKind, providerLabel, startKinds, type AgentKind, type AgentSelection, type ModelCatalog, type ProviderKind } from "../agentPicker";
import { itemName, startCatalog, type StartItem } from "../agentProfiles";
import { useShallow } from "zustand/react/shallow";
import { useInterfaceTranslation } from "../i18n/client";
import { useShellStore } from "../store";
import { cn } from "../lib/utils";
import { DefaultMark } from "./default-mark";
import { ModelNameSelect, noListReason } from "./model-name";
import { Select, SelectContent, SelectGroup, SelectItem, SelectLabel, SelectTrigger, SelectValue } from "./ui/select";
import { Hint } from "./ui/tooltip";

// The one kind, model and effort control every start surface shares (PRD
// home-device-rail D-18, D-20): ⌘N's panel, an empty tab's start, New worktree,
// Start from an issue and Delegate. The kind menu carries the provider marks;
// the model menu is the chosen kind's catalog where the start would run
// (`startCatalog`), and the effort menu stands beside it for an agent that
// takes one. All are controlled by the surface, which starts from the
// remembered choice (`rememberedSelection`) and sends what is chosen
// (`modelToSend`, `effortToSend`). While any picker shows, the catalog is
// observed.

/**
 * The agent menu as items (PRD agent-profiles-phase2 D-01): each agent with
 * its machine's profiles, `profile` the chosen item's profile id for the
 * chosen kind, `showLeft` whether each item shows its account's percent left.
 */
export type ItemMenu = { list: readonly StartItem[]; profile: string; showLeft: boolean; onItem: (item: StartItem) => void; defaultOpen?: boolean; /** Why the list is the built-in items alone, worded; drawn under the items as the menu's quiet description. */ note?: string | null };

const itemKey = (kind: ProviderKind | "terminal", profile: string) => `${kind}/${profile}`;

/**
 * One item of an agent menu as every menu that picks an agent and its profile draws it (D-01): the agent's mark with
 * its profile's badge, then the agent's name with `· <profile>` for a profile other than the built-in one. The start
 * panel's menu draws it, and a bot box's agent menu (mission-132), so the two read alike.
 */
export function AgentItemLabel({ kind, label, profile, badge = profile, className }: { kind: string; label: string; profile: string | null; /** What the mark wears, where that is not the profile named: none for the one a start uses by itself. */ badge?: string | null; className?: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <>
      <AgentMark kind={kind} profile={badge} />
      <span className={className}>{itemName(t, label, profile)}</span>
    </>
  );
}

/**
 * The agent's name on an item of an agent menu: its product's name while the menu shows each account's usage, else the
 * picker's short label (`Claude` rather than `Claude Code`), the same in the start panel's menu and a bot box's.
 */
export function agentItemName(kind: ProviderKind, showLeft: boolean): string {
  return showLeft ? agentProductName(kind) : providerLabel(kind);
}

/** What an item's line ends in while its menu shows each account's usage (D-11): the weekly percent left, `—` where it is not known. */
export function itemLeftWord(t: TFunction<"translation">, left: number | null): string {
  return left === null ? "—" : t("agentProfiles.state.left", { percent: left });
}

/** Observes the catalog while the caller shows a picker, again after a reconnect drops hided's side of it. */
function useCatalogObservation(actions: Actions) {
  const live = useShellStore((s) => s.connection === "live");
  useEffect(() => {
    if (!live) return undefined;
    return actions.observeCatalog();
  }, [actions, live]);
}

/** The list a start of `kind` in `project` is chosen from (`startCatalog`): in `profile`, else in the one the core picks there. */
export function useStartCatalog(kind: AgentKind, project: { device_id: string; id: string }, profile?: string): ModelCatalog | null {
  // Shallow, so a snapshot that moved none of the list's parts draws nothing again.
  return useShellStore(useShallow((s) => startCatalog(s.rest, kind, { deviceId: project.device_id, workspaceId: project.id }, profile)));
}

export function AgentPicker({
  actions,
  value,
  catalog,
  onChange,
  items,
  withTerminal = false,
  withEffort = true,
  disabled = false,
  kindNote,
  variant,
  className,
}: {
  actions: Actions;
  value: AgentSelection;
  /** The chosen kind's list where the start would run (`startCatalog`), which the surface also sends from; null for a kind that takes no model. */
  catalog: ModelCatalog | null;
  onChange: (next: AgentSelection) => void;
  /** The start panel's agent menu as items (D-01); the other surfaces list the agents alone. */
  items?: ItemMenu;
  /** New worktree offers a tab with no agent as the kind menu's first item; it is never remembered. */
  withTerminal?: boolean;
  /** Off where the surface draws an effort of its own kind beside the picker (an automation's). */
  withEffort?: boolean;
  disabled?: boolean;
  /** A word about the chosen agent, drawn right after its menu (the start panel's sign-in mark). */
  kindNote?: ReactNode;
  /** `ghost` draws both menus as quiet words, for a composer's row (the start panel). */
  variant?: "default" | "ghost";
  className?: string;
}) {
  useCatalogObservation(actions);
  const start = useShellStore((s) => s.rest?.ui_state?.agent_start);
  return (
    <AgentPickerView
      value={value}
      catalog={catalog}
      items={items}
      onKind={(kind) => onChange(selectKind(kind, start))}
      onModel={(model) => onChange({ ...value, model })}
      onEffort={withEffort ? (effort) => onChange({ ...value, effort }) : undefined}
      withTerminal={withTerminal}
      disabled={disabled}
      kindNote={kindNote}
      variant={variant}
      className={className}
    />
  );
}

/** The menus over what the store says; the connected picker above supplies the remembered choice. */
export function AgentPickerView({
  value,
  catalog,
  items,
  onKind,
  onModel,
  onEffort,
  withTerminal = false,
  disabled = false,
  kindNote,
  variant,
  className,
}: {
  value: AgentSelection;
  /** The chosen kind's catalog; null for a terminal, which has no model. */
  catalog: ModelCatalog | null;
  items?: ItemMenu;
  onKind: (kind: AgentKind) => void;
  onModel: (model: string | null) => void;
  /** Absent where the surface draws no effort here. */
  onEffort?: (effort: string | null) => void;
  withTerminal?: boolean;
  disabled?: boolean;
  kindNote?: ReactNode;
  variant?: "default" | "ghost";
  className?: string;
}) {
  const { t } = useInterfaceTranslation();
  const efforts = effortsFor(value, catalog);
  const kinds: readonly AgentKind[] = withTerminal ? ["terminal", ...startKinds()] : startKinds();
  return (
    <div className={cn("flex min-w-0 gap-xs", className)} data-agent-picker="true">
      {items ? (
        <Select
          value={itemKey(value.kind, items.profile)}
          defaultOpen={items.defaultOpen}
          disabled={disabled}
          onValueChange={(next) => {
            const item = items.list.find((row) => itemKey(row.kind, row.profile) === next);
            if (item) items.onItem(item);
          }}
        >
          <SelectTrigger variant={variant} aria-label={t("agentPicker.kind")} className="w-auto min-w-0" data-agent-kind={value.kind} data-agent-item={itemKey(value.kind, items.profile)}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {items.list.map((item) => {
              const key = itemKey(item.kind, item.profile);
              return (
                <SelectItem key={key} value={key} trailing={items.showLeft ? itemLeftWord(t, item.left) : undefined} data-agent-kind-option={item.kind} data-agent-item-option={key} data-agent-item-left={item.left ?? ""}>
                  <AgentItemLabel kind={item.kind} label={agentItemName(item.kind, items.showLeft)} profile={item.name} badge={item.badge} />
                </SelectItem>
              );
            })}
            {items.note ? (
              <SelectGroup>
                <SelectLabel data-agent-item-note="true" className="max-w-(--size-picker-popover) whitespace-normal break-keep font-normal">{items.note}</SelectLabel>
              </SelectGroup>
            ) : null}
          </SelectContent>
        </Select>
      ) : (
        <Select value={value.kind} disabled={disabled} onValueChange={(next) => onKind(next as AgentKind)}>
          <SelectTrigger variant={variant} aria-label={t("agentPicker.kind")} className="w-auto min-w-0" data-agent-kind={value.kind}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {kinds.map((kind) => (
              <SelectItem key={kind} value={kind} data-agent-kind-option={kind}>
                <AgentMark kind={kind === "terminal" ? null : kind} />
                {kind === "terminal" ? t("agentPicker.terminalOnly") : providerLabel(kind)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      )}
      {kindNote}
      {value.kind === "terminal" || catalog === null ? null : (
        <ModelSelect kind={value.kind} catalog={catalog} disabled={disabled} model={modelToSend(value)} onChange={onModel} variant={variant} />
      )}
      {onEffort && efforts.length > 0 ? (
        <ChoiceSelect
          name="effort"
          label={t("desk.bar.effort")}
          value={effortToSend(value, catalog)}
          byDefault={defaultEffort(value, catalog)}
          options={efforts.map((id) => ({ id, label: id }))}
          disabled={disabled}
          onChange={onEffort}
          variant={variant}
          className="shrink-0"
        />
      ) : null}
    </div>
  );
}

/**
 * One menu of an agent's models or efforts, each listed once, in every surface that chooses one: the row the agent's CLI
 * runs by default wears `DefaultMark` and is the checked one while nothing is chosen, and a press on it chooses nothing
 * again (`pickedChoice`). Where the CLI does not say its default nothing is marked, and with nothing chosen the closed
 * menu says what it chooses. `name` marks it for the tests.
 */
export function ChoiceSelect({
  name,
  label,
  placeholder = label,
  value,
  byDefault,
  options,
  clears = true,
  disabled = false,
  onChange,
  variant,
  size,
  className,
  ...marks
}: {
  name?: "model" | "effort";
  label: string;
  /** What the closed menu says with nothing chosen and no known default, its name when not given. */
  placeholder?: string;
  /** The value chosen, or null for the default. */
  value: string | null;
  /** The value the default runs as; null where the agent's CLI does not say. */
  byDefault: string | null;
  options: readonly { id: string; label: string }[];
  /** Whether nothing chosen can be sent; false where a value must always be named. */
  clears?: boolean;
  disabled?: boolean;
  onChange: (value: string | null) => void;
  variant?: "default" | "ghost";
  size?: "sm" | "default";
  className?: string;
} & Record<`data-${string}`, string | undefined>) {
  const pick = (id: string) => (clears ? pickedChoice(id, value, byDefault) : id);
  const shown = value ?? (options.some((row) => row.id === byDefault) ? byDefault : null);
  return (
    <Select value={shown ?? ""} disabled={disabled} onValueChange={(next) => onChange(pick(next))}>
      <SelectTrigger variant={variant} size={size} aria-label={label} className={cn("w-auto min-w-0", className)} {...(name ? { [`data-agent-${name}`]: value ?? "" } : {})} {...marks}>
        <SelectValue placeholder={placeholder} />
      </SelectTrigger>
      <SelectContent>
        {options.map((row) => (
          <SelectItem
            key={row.id}
            value={row.id}
            mark={row.id === byDefault ? <DefaultMark hint /> : undefined}
            onRepick={row.id === value && pick(row.id) === null ? () => onChange(null) : undefined}
            {...(name ? { [`data-agent-${name}-option`]: row.id } : {})}
          >
            {row.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}

function ModelSelect({
  kind,
  catalog,
  disabled,
  model: shown,
  onChange,
  variant,
}: {
  kind: ProviderKind;
  catalog: ModelCatalog;
  disabled: boolean;
  /** The model a start sends, or null for the CLI default. */
  model: string | null;
  onChange: (model: string | null) => void;
  variant?: "default" | "ghost";
}) {
  const { t } = useInterfaceTranslation();
  // With no list to open, the menu opens to one line to type a name.
  if (catalog.state === "unavailable") {
    return <ModelNameSelect key={kind} label={t("common.model")} model={shown} reason={noListReason(catalog, t)} disabled={disabled} onChange={onChange} variant={variant} data-agent-model={shown ?? ""} data-agent-model-kind={kind} />;
  }
  const loading = catalog.state === "loading";
  const listed = catalog.state === "ready" ? catalog.models : [];
  // A remembered model the list does not have stays a selectable value, so the trigger names what a start sends.
  const models = shown !== null && !listed.includes(shown) ? [...listed, shown] : listed;
  const select = (
    <ChoiceSelect
      name="model"
      label={t("common.model")}
      value={shown}
      byDefault={defaultModelId(catalog)}
      options={models.map((id) => ({ id, label: modelLabel(catalog, id) }))}
      disabled={disabled || loading}
      onChange={onChange}
      variant={variant}
      data-agent-model-kind={kind}
    />
  );
  if (!loading) return select;
  // A disabled control takes no pointer events; its wrapper carries the tooltip.
  return (
    <Hint label={t("agentPicker.catalogLoading")} reveals>
      <span className="flex min-w-0" data-agent-model-reason="true" tabIndex={0}>
        {select}
      </span>
    </Hint>
  );
}
