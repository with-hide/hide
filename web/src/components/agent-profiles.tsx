// Agent profiles, drawn from values a caller holds: an agent's profile rows
// with their one state, the add and edit form, the delete confirmation, the
// start panel's profile menu and a project's Agent accounts group. Nothing
// here reads the store or sends an event: Settings › Agents
// (`settings/AgentProfiles.tsx`), the start panel and Project settings pass
// the values and the handlers in, and the gallery's `scene=agent-profiles`
// draws every state with none.

import { ChevronRightIcon, FolderOpenIcon, GlobeIcon, LoaderCircleIcon, LockIcon, PlusIcon, SquareTerminalIcon, XIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import type { AgentProfileLogin } from "../snapshot";
import { usageTone } from "../usage";
import { AgentLogo } from "./agent-logo";
import { DialogPageHead } from "./dialog-page-head";
import { Group, Note, Row, Status } from "./settings-rows";
import { AlertDialog, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle, AlertDialogAction } from "./ui/alert-dialog";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { Dialog, DialogBody, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "./ui/dialog";
import { Input } from "./ui/input";
import { RowOverlayButton } from "./ui/row-button";
import { Switch } from "./ui/switch";
import { Select, SelectContent, SelectItem, SelectSeparator, SelectTrigger, SelectValue } from "./ui/select";
import { Hint } from "./ui/tooltip";
import { WayButton } from "./way-button";

/** How an agent's definition keeps accounts apart: a folder, or a name the agent owns (omp). */
export type ProfileAccountWay = "folder" | "name";
export type ProfileInstall = "installed" | "installing" | "failed" | "removing" | "remove_failed";
export type ProfileLogin = AgentProfileLogin;

export type ProfileView = {
  id: string;
  /** The built-in profile: no account variable, the agent's own folder; never edited or deleted. */
  builtIn: boolean;
  name: string;
  /** Whose sign-in its account is, by the email the agent says; null where that is not known. */
  who: string | null;
  /** The id of the row above it that is signed in as the same one. */
  sameAs: string | null;
  /** The agent's default profile, the one a start uses with no project default. */
  isDefault: boolean;
  /** The account folder or omp name as registered; the agent's own folder on the built-in row. */
  account: string | null;
  program: string | null;
  envKeys: readonly string[];
  /** Null where the profile has no install target of its own (the built-in row, a shared location). */
  install: ProfileInstall | null;
  /** Null where nothing is shown: a wrapper, or no way to check. */
  login: ProfileLogin | null;
  /** Percent left of the account's limit; `shared` when another profile owns the same location. */
  usageLeft: number | "shared" | null;
  /** The program started the agent in another registered folder (B25). */
  wrapperFolder: boolean;
  /** Its account shares the default one's rules, skills and commands. */
  shares: boolean;
};

/** `자동 계정 전환` of an agent with accounts to go on in: whether it is on, and the profiles the operator kept out of it. */
export type AutoSwitchView = { on: boolean; skipped: (id: string) => boolean };

export type AgentProfilesView = { agent: string; label: string; way: ProfileAccountWay; program: string; profiles: readonly ProfileView[] };

/** A device's profile list: live, read-only while it is disconnected, or absent on a build that has none. */
export type ProfilesMachine = "live" | "offline" | "unsupported";

type StateWord = { tone: "error" | "warn" | "pending" | "muted"; key: string; action: "reinstall" | "retry" | "open" | null };

/** The one state a profile row shows, the most urgent first: what the operator can act on before what only informs. */
export function profileState(profile: ProfileView): StateWord | null {
  if (profile.install === "failed") return { tone: "error", key: "agentProfiles.state.failed", action: "reinstall" };
  if (profile.install === "remove_failed") return { tone: "error", key: "agentProfiles.state.removeFailed", action: "retry" };
  if (profile.install === "installing") return { tone: "pending", key: "agentProfiles.state.installing", action: null };
  if (profile.install === "removing") return { tone: "pending", key: "agentProfiles.state.removing", action: null };
  if (profile.wrapperFolder) return { tone: "warn", key: "agentProfiles.state.wrapperFolder", action: null };
  if (profile.login === "signed_out") return { tone: "warn", key: "agentProfiles.state.signedOut", action: "open" };
  if (profile.login === "unknown") return { tone: "muted", key: "agentProfiles.state.unknown", action: null };
  return null;
}

/** What a list and a sentence call the profile. */
export function profileName(profile: ProfileView, t: ReturnType<typeof useInterfaceTranslation>["t"]) {
  return profile.builtIn ? (profile.who ?? t("agentProfiles.builtIn")) : profile.name;
}

/** The row's right end: its one state with the action that answers it, or the account's usage when all is well. */
export function ProfileStateCell({ profile, readOnly = false, onAction }: { profile: ProfileView; readOnly?: boolean; onAction?: (action: "reinstall" | "retry" | "open") => void }) {
  const { t } = useInterfaceTranslation();
  if (readOnly) return null;
  const state = profileState(profile);
  if (state) {
    return (
      <span className="flex min-w-0 shrink-0 flex-wrap items-center justify-end gap-x-sm gap-y-xxs" data-profile-state={state.key.slice("agentProfiles.state.".length)}>
        <Status tone={state.tone}>{t(state.key as "agentProfiles.state.failed")}</Status>
        {state.action ? (
          <Button variant="secondary" size="sm" className="pointer-events-auto" onClick={() => onAction?.(state.action!)} data-profile-action={state.action}>
            {t(state.action === "reinstall" ? "agentProfiles.reinstall" : state.action === "retry" ? "agentProfiles.retry" : "agentProfiles.openToSignIn")}
          </Button>
        ) : null}
      </span>
    );
  }
  if (profile.sameAs !== null) {
    return (
      <Hint label={t("agentProfiles.sameAccountNote")}>
        <span tabIndex={0} className="pointer-events-auto shrink-0 text-body text-muted-foreground" data-profile-same-as={profile.sameAs}>{t("agentProfiles.sameAccount")}</span>
      </Hint>
    );
  }
  return <ProfileUsage left={profile.usageLeft} />;
}

function ProfileUsage({ left }: { left: ProfileView["usageLeft"] }) {
  const { t } = useInterfaceTranslation();
  if (left === null) return null;
  if (left === "shared") {
    return (
      <Hint label={t("agentProfiles.state.shared")}>
        <span tabIndex={0} className="pointer-events-auto shrink-0 text-body text-muted-foreground" data-profile-usage="shared">—</span>
      </Hint>
    );
  }
  // As little as the usage lists call nearly spent: the next turns may stop there.
  const low = usageTone(100 - left) === "danger";
  return (
    <span className="flex shrink-0 items-center gap-sm" data-profile-usage={left} data-profile-low={low || undefined}>
      <span aria-hidden="true" className="h-xs w-[calc(var(--size-control-lg)*2+var(--spacing-sm))] overflow-hidden rounded-full bg-border">
        <span className={cn("block h-full rounded-full", low ? "bg-warning" : "bg-subtle-foreground")} style={{ width: `${Math.min(Math.max(left, 0), 100)}%` }} />
      </span>
      <span className={cn("min-w-[calc(var(--text-body)*4.5)] text-right text-body tabular-nums", low ? "text-warning" : "text-subtle-foreground")}>{t("agentProfiles.state.left", { percent: left })}</span>
    </span>
  );
}

function DefaultBadge() {
  const { t } = useInterfaceTranslation();
  return <Badge variant="outline" data-profile-default="true">{t("agentProfiles.startsByDefault")}</Badge>;
}

/**
 * One profile as a line: its name with the default mark and its state; where
 * it runs (its account, its program) is the edit dialog's. The whole line
 * opens that dialog, lit on hover and marked by the chevron at its end; the
 * state's own button stays its own, so the press goes to a RowOverlayButton
 * behind the content.
 */
export function ProfileRow({ profile, agentLabel, readOnly = false, skipped = false, onOpen, onAction }: { profile: ProfileView; agentLabel: string; readOnly?: boolean; /** The agent switches accounts by itself, and not to this one. */ skipped?: boolean; onOpen?: () => void; onAction?: (action: "reinstall" | "retry" | "open") => void }) {
  const { t } = useInterfaceTranslation();
  const name = profileName(profile, t);
  return (
    <div className="relative" data-profile-row={profile.id}>
      {onOpen && !readOnly ? <RowOverlayButton aria-label={t("agentProfiles.editTitle", { agent: agentLabel, profile: name })} onClick={onOpen} /> : null}
      <div className="pointer-events-none relative flex min-h-[calc(var(--size-control)+var(--spacing-sm))] min-w-0 flex-wrap items-center gap-x-md gap-y-xxs px-md py-xs">
        <span className="flex min-w-0 flex-1 basis-[calc(var(--size-control-lg)*4)] flex-wrap items-center gap-x-sm gap-y-xxs">
          <span className="min-w-0 max-w-full truncate text-subhead text-foreground">{name}</span>
          {profile.who !== null && profile.who !== name ? <span className="min-w-0 max-w-full truncate text-body text-muted-foreground" data-profile-who={profile.who}>{profile.who}</span> : null}
          {profile.isDefault ? <DefaultBadge /> : null}
          {skipped ? <Badge variant="outline" data-profile-skipped={profile.id}>{t("agents.autoSwitch.skipped")}</Badge> : null}
        </span>
        <span className="ml-auto flex min-w-0 items-center gap-sm">
          <ProfileStateCell profile={profile} readOnly={readOnly} onAction={onAction} />
          {onOpen && !readOnly ? <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" data-profile-opens="true" /> : null}
        </span>
      </div>
    </div>
  );
}

/**
 * Where the keyboard goes once an account's dialog closes: the account's row,
 * or the agent's add where that row is gone or not there yet. The first
 * account moves the add from the agent's row to the box, and deleting the last
 * one moves it back, so what held the keyboard before may be gone.
 */
function backTo(agent: string, profile?: string) {
  return () => (profile ? document.querySelector<HTMLElement>(`[data-inline-profiles="${agent}"] [data-profile-row="${profile}"] button`) : null)
    ?? document.querySelector<HTMLElement>(`[data-profile-add="${agent}"]`);
}

/** `계정 추가`: at the foot of an agent's accounts, or `short` in the row of an agent with the one account it came with, named with that agent. */
export function AddProfileButton({ agent, label, short = false, onAdd }: { agent: string; label: string; short?: boolean; onAdd?: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <Button variant="text" size="sm" className={short ? "text-caption text-muted-foreground" : undefined} aria-label={t("agentProfiles.addTitle", { agent: label })} onClick={onAdd} data-profile-add={agent}>
      <PlusIcon aria-hidden="true" />
      {t(short ? "agentProfiles.addShort" : "agentProfiles.add")}
    </Button>
  );
}

/** Where a device's list cannot be changed, the one line that says why (B30). */
export function ProfilesMachineNote({ machine, device }: { machine: ProfilesMachine; device: string }) {
  const { t } = useInterfaceTranslation();
  if (machine === "live") return null;
  return <Note tone={machine === "offline" ? "warn" : "muted"} data-profiles-machine={machine}>{machine === "offline" ? t("agentProfiles.offline", { device }) : t("agentProfiles.unsupported")}</Note>;
}

/** Whether the agent has an account of the operator's beside the one it came with. */
export function hasAccounts(view: AgentProfilesView): boolean {
  return view.profiles.some((profile) => !profile.builtIn);
}

/**
 * An agent's accounts under its row in the installed list, in one box that
 * starts at the agent's name: a line each, then the box's foot with
 * `계정 추가` and the switch that goes on in the next account. An agent with
 * nothing but the account it came with draws no box; its row holds the add
 * (`AddProfileButton short`). An agent that is `off` keeps its accounts there,
 * dimmed, to open or delete, and has no foot. Add and edit open `ProfileFormDialog`.
 * `signIn` is the agent's own sign-in command, which the caller gives only
 * while the agent's default account reads signed out: it stands in for that
 * account's row while none is drawn.
 */
export function InlineProfiles({ view, machine = "live", off = false, signIn, autoSwitch, onAutoSwitch, onAdd, onOpen, onAction }: { view: AgentProfilesView; machine?: ProfilesMachine; off?: boolean; signIn?: ReactNode; /** Given for an agent whose conversation Hide can carry to another account. */ autoSwitch?: AutoSwitchView; onAutoSwitch?: (on: boolean) => void; onAdd?: () => void; onOpen?: (id: string) => void; onAction?: (id: string, action: "reinstall" | "retry" | "open") => void }) {
  const { t } = useInterfaceTranslation();
  const readOnly = machine !== "live";
  const several = hasAccounts(view);
  if (machine === "unsupported" || (!several && (!signIn || readOnly || off))) return null;
  return (
    <div className={cn("mb-md ml-[calc(var(--spacing-md)+var(--size-icon-lg)+var(--spacing-sm))] mr-md overflow-hidden rounded-md bg-secondary", (readOnly || off) && "opacity-(--opacity-dimmed)")} data-inline-profiles={view.agent}>
      {several ? view.profiles.map((profile) => (
        <ProfileRow key={profile.id} profile={profile} agentLabel={view.label} readOnly={readOnly} skipped={autoSwitch?.on && autoSwitch.skipped(profile.id)} onOpen={() => onOpen?.(profile.id)} onAction={(action) => onAction?.(profile.id, action)} />
      )) : (
        <div className="flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xxs px-md py-sm" data-profile-sign-in={view.agent}>
          <Status tone="warn">{t("agentProfiles.state.signedOut")}</Status>
          {signIn}
        </div>
      )}
      {several && !readOnly && !off ? (
        <div className="flex min-w-0 flex-wrap items-center justify-between gap-x-md gap-y-xs border-t border-hairline px-xs py-xs" data-profiles-foot={view.agent}>
          <AddProfileButton agent={view.agent} label={view.label} onAdd={onAdd} />
          {autoSwitch ? (
            <label className="flex min-w-0 items-center gap-sm px-xs text-caption text-muted-foreground" data-auto-switch={view.agent}>
              <span className="min-w-0 break-keep">{t("agents.autoSwitch.short")}</span>
              <Hint label={t("agents.autoSwitch.note")}>
                <Switch checked={autoSwitch.on} onCheckedChange={onAutoSwitch} aria-label={t("agents.autoSwitch.short")} />
              </Hint>
            </label>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

/** `자동 계정 전환` with its switch at the end, for one account in its dialog. */
function AutoSwitchRow(props: Omit<Parameters<typeof SwitchRow>[0], "title">) {
  const { t } = useInterfaceTranslation();
  return <SwitchRow title={t("agents.autoSwitch.title")} {...props} />;
}

/** `내 규칙과 스킬 함께 쓰기` of one account. */
function SharesRow({ profile, ...props }: { profile: string; on: boolean; onChange?: (on: boolean) => void }) {
  const { t } = useInterfaceTranslation();
  return <SwitchRow title={t("agentProfiles.shares")} note={t("agentProfiles.sharesNote")} {...props} data-profile-shares={profile} />;
}

function SwitchRow({ title, note, on, onChange, ...data }: { title: string; note: string; on: boolean; onChange?: (on: boolean) => void } & { [data: `data-${string}`]: string }) {
  return (
    <label className="flex min-w-0 items-center justify-between gap-md py-xs" {...data}>
      <span className="flex min-w-0 flex-col">
        <span className="text-subhead text-foreground">{title}</span>
        <span className="break-keep text-caption text-muted-foreground">{note}</span>
      </span>
      <Switch checked={on} onCheckedChange={onChange} />
    </label>
  );
}

export type EnvPair = { key: string; value: string };
export type ProfileDraft = { name: string; account: string; program: string; env: readonly EnvPair[] };
/** A refusal under its field, as the node answers it (B4, B5): which field, and the words. */
export type ProfileRefusal = { field: "name" | "account" | "program" | "env"; text: string; envKey?: string };

function Field({ label, optional = false, htmlFor, children, note, refusal }: { label: string; optional?: boolean; htmlFor?: string; children: ReactNode; note?: ReactNode; refusal?: string | null }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex flex-col gap-xs" data-profile-field={label}>
      <label htmlFor={htmlFor} className="flex items-baseline gap-sm text-subhead text-foreground">
        {label}
        {optional ? <span className="text-caption text-muted-foreground">{t("agentProfiles.optional")}</span> : null}
      </label>
      {children}
      {refusal ? <Note tone="error">{refusal}</Note> : null}
      {note ? <p className="break-keep text-caption text-muted-foreground">{note}</p> : null}
    </div>
  );
}

/**
 * The profile's fields, the same for adding and editing (B3, B26). The
 * account field follows the agent's way: a folder with a chooser, an omp name,
 * or a disabled field with the reason. Editing locks the account and saves each
 * field as it is left (`onCommit`), so it has no Save button. Without
 * `onDraft` the fields only show the draft.
 */
export function ProfileForm({ view, mode, draft, refusals = [], builtIn = false, readOnly = false, idPrefix, onDraft, onCommit, onChooseFolder, canChoose = true, envLoading = false }: { view: AgentProfilesView; mode: "add" | "edit"; draft: ProfileDraft; refusals?: readonly ProfileRefusal[]; builtIn?: boolean; readOnly?: boolean; idPrefix: string; onDraft?: (draft: ProfileDraft) => void; onCommit?: (draft: ProfileDraft) => void; onChooseFolder?: () => void; canChoose?: boolean; envLoading?: boolean }) {
  const { t } = useInterfaceTranslation();
  const refusal = (field: ProfileRefusal["field"]) => refusals.find((row) => row.field === field && !row.envKey)?.text ?? null;
  const editing = mode === "edit";
  const off = readOnly || builtIn;
  const fixed = !onDraft;
  const set = (patch: Partial<ProfileDraft>) => onDraft?.({ ...draft, ...patch });
  const commit = () => onCommit?.(draft);
  const setEnv = (index: number, pair: Partial<EnvPair>) => set({ env: draft.env.map((row, at) => (at === index ? { ...row, ...pair } : row)) });
  const removeEnv = (index: number) => {
    const next = { ...draft, env: draft.env.filter((_, at) => at !== index) };
    onDraft?.(next);
    onCommit?.(next);
  };
  const accountLabel = view.way === "name" ? t("agentProfiles.field.ompName") : t("agentProfiles.field.folder");
  const accountNote = editing ? null : view.way === "name" ? t("agentProfiles.ompNote") : t("agentProfiles.folderNote");
  return (
    <div className="flex flex-col gap-lg" data-profile-form={mode} data-profile-way={view.way}>
      {builtIn ? <Note>{t("agentProfiles.builtInNote")}</Note> : null}
      {builtIn ? null : (
        <Field label={t("agentProfiles.field.name")} htmlFor={`${idPrefix}-name`} refusal={refusal("name")}>
          <Input id={`${idPrefix}-name`} value={draft.name} readOnly={fixed} onChange={(event) => set({ name: event.target.value })} onBlur={commit} disabled={off} aria-invalid={refusal("name") ? true : undefined} data-profile-input="name" />
        </Field>
      )}
      <Field label={accountLabel} optional={!editing} htmlFor={`${idPrefix}-account`} refusal={refusal("account")} note={editing && !builtIn ? <span className="flex items-center gap-xs"><LockIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />{t("agentProfiles.locked")}</span> : accountNote}>
        <span className="flex min-w-0 gap-sm">
          <Input id={`${idPrefix}-account`} mono value={draft.account} readOnly={editing || fixed} onChange={(event) => set({ account: event.target.value })} disabled={editing || off} aria-invalid={refusal("account") ? true : undefined} data-profile-account={view.way} />
          {view.way === "folder" && !editing && canChoose ? <Button variant="secondary" disabled={off} onClick={onChooseFolder} data-profile-choose="true">{t("agentProfiles.chooseFolder")}</Button> : null}
        </span>
      </Field>
      {builtIn ? null : (
        <>
          <Field label={t("agentProfiles.field.program")} optional htmlFor={`${idPrefix}-program`} refusal={refusal("program")} note={t("agentProfiles.programNote")}>
            <Input id={`${idPrefix}-program`} mono value={draft.program} readOnly={fixed} onChange={(event) => set({ program: event.target.value })} onBlur={commit} disabled={off} placeholder={t("agentProfiles.programPlaceholder", { program: view.program })} aria-invalid={refusal("program") ? true : undefined} data-profile-input="program" />
          </Field>
          <Field label={t("agentProfiles.field.env")} optional note={t("agentProfiles.envNote")} refusal={refusal("env")}>
            <div className="flex flex-col gap-xs" data-profile-env={envLoading ? "loading" : "true"}>
              {draft.env.map((pair, index) => {
                const refused = refusals.find((row) => row.field === "env" && row.envKey === pair.key)?.text ?? null;
                return (
                  // A row keeps its place while its name is typed, so it is keyed by place.
                  <div key={index} className="flex flex-col gap-xxs" data-profile-env-row={index}>
                    <span className="flex min-w-0 items-center gap-xs">
                      <Input mono aria-label={t("agentProfiles.envKey")} value={pair.key} readOnly={fixed} onChange={(event) => setEnv(index, { key: event.target.value })} onBlur={commit} disabled={off || envLoading} className="basis-2/5" aria-invalid={refused ? true : undefined} />
                      <span aria-hidden="true" className="font-mono text-muted-foreground">=</span>
                      <Input mono aria-label={t("agentProfiles.envValue")} value={pair.value} readOnly={fixed} onChange={(event) => setEnv(index, { value: event.target.value })} onBlur={commit} disabled={off || envLoading} className="flex-1" />
                      <Hint label={t("agentProfiles.envRemove", { key: pair.key })}>
                        <Button variant="ghost" size="icon-sm" disabled={off || envLoading} onClick={() => removeEnv(index)} aria-label={t("agentProfiles.envRemove", { key: pair.key })}><XIcon /></Button>
                      </Hint>
                    </span>
                    {refused ? <Note tone="error">{refused}</Note> : null}
                  </div>
                );
              })}
              <Button variant="text" size="sm" className="self-start" disabled={off || envLoading} onClick={() => set({ env: [...draft.env, { key: "", value: "" }] })} data-profile-env-add="true"><PlusIcon aria-hidden="true" />{t("agentProfiles.envAdd")}</Button>
            </div>
          </Field>
        </>
      )}
      {editing && !builtIn && !readOnly ? <p className="break-keep text-caption text-muted-foreground">{t("agentProfiles.nextStart")}</p> : null}
    </div>
  );
}

/** The edit form's own actions: make it the agent's default, delete it. The built-in row offers only the first (B28). */
function ProfileEditActions({ profile, busy = false, onMakeDefault, onDelete }: { profile: ProfileView; busy?: boolean; onMakeDefault?: () => void; onDelete?: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <>
      {profile.isDefault ? null : <Button variant="secondary" disabled={busy} onClick={onMakeDefault} data-profile-make-default="true">{t("agentProfiles.makeDefault")}</Button>}
      {profile.builtIn ? null : <Button variant="text" className="text-destructive" disabled={busy} onClick={onDelete} data-profile-delete="true">{t("agentProfiles.delete")}</Button>}
    </>
  );
}

/** What the dialog does with the operator's presses; the gallery passes none. */
export type ProfileDialogHandlers = {
  /** Back to the two ways to add an account, for an agent that has both. */
  onBack?: () => void;
  onDraft?: (draft: ProfileDraft) => void;
  onCommit?: (draft: ProfileDraft) => void;
  onSubmit?: () => void;
  onMakeDefault?: () => void;
  onDelete?: () => void;
  onChooseFolder?: () => void;
  canChoose?: boolean;
  /** A change is on its way: the form's buttons wait. */
  busy?: boolean;
  /** The variables' values are still being read: their fields wait. */
  envLoading?: boolean;
  /** A refusal that names no field. */
  error?: string | null;
  /** Whether the agent, which switches accounts by itself, goes on in this one too; absent while it does not. */
  switchedTo?: boolean;
  /** Whether the account shares the default one's rules, skills and commands; absent where it cannot. */
  shares?: boolean;
  onShares?: (on: boolean) => void;
  onSwitchedTo?: (on: boolean) => void;
};

/** Adding or editing a profile in a dialog over the Agents list. */
export function ProfileFormDialog({ open, onOpenChange, view, mode, profile, draft, refusals, ...on }: { open: boolean; onOpenChange?: (open: boolean) => void; view: AgentProfilesView; mode: "add" | "edit"; profile?: ProfileView; draft: ProfileDraft; refusals?: readonly ProfileRefusal[] } & ProfileDialogHandlers) {
  const { t } = useInterfaceTranslation();
  const title = mode === "add" || !profile ? t("agentProfiles.addTitle", { agent: view.label }) : t("agentProfiles.editTitle", { agent: view.label, profile: profileName(profile, t) });
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent showCloseButton initialFocus={mode === "edit" ? "container" : "first"} returnFocusTo={backTo(view.agent, profile?.id)} className="w-(--size-add-device-sheet-w)" data-profile-dialog={mode}>
        {on.onBack ? (
          <DialogPageHead title={t("agentProfiles.signIn.byHand")} onBack={on.onBack} back={{ "data-profile-back": "true" }}>
            <span className="flex shrink-0 items-center gap-xs text-body text-muted-foreground"><AgentLogo agent={view.agent} />{view.label}</span>
          </DialogPageHead>
        ) : (
          <DialogHeader>
            <DialogTitle className="flex items-center gap-sm"><AgentLogo agent={view.agent} />{title}</DialogTitle>
          </DialogHeader>
        )}
        <DialogBody>
          <ProfileForm view={view} mode={mode} draft={draft} refusals={refusals} builtIn={profile?.builtIn} idPrefix={`profile-${mode}`} onDraft={on.onDraft} onCommit={on.onCommit} onChooseFolder={on.onChooseFolder} canChoose={on.canChoose} envLoading={on.envLoading} />
          {mode === "edit" && (on.shares !== undefined || on.switchedTo !== undefined) ? (
            <div className="pt-md">
              {on.shares === undefined ? null : <SharesRow on={on.shares} onChange={on.onShares} profile={profile?.id ?? ""} />}
              {on.switchedTo === undefined ? null : <AutoSwitchRow note={t("agents.autoSwitch.skipNote")} on={on.switchedTo} onChange={on.onSwitchedTo} data-profile-switched-to={profile?.id ?? ""} />}
            </div>
          ) : null}
          {on.error ? <div className="pt-md"><Note tone="error" data-profile-error="true">{on.error}</Note></div> : null}
        </DialogBody>
        <DialogFooter className={mode === "edit" ? "justify-between" : undefined}>
          {mode === "add" ? (
            <>
              <Button variant="secondary" onClick={() => onOpenChange?.(false)}>{t("common.cancel")}</Button>
              <Button disabled={on.busy || (Boolean(on.onSubmit) && !draft.name.trim())} onClick={on.onSubmit} data-profile-submit="true">{t("common.add")}</Button>
            </>
          ) : profile ? <ProfileEditActions profile={profile} busy={on.busy} onMakeDefault={on.onMakeDefault} onDelete={on.onDelete} /> : null}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Where a new account stands: which way to add it, named for the agent to open in, in the browser, waiting for its name, one the machine has already (as `profile`), or over with no account. */
export type SignInStep =
  // `opens`: the agent signs in on its own screen, which Hide opens, rather than in the browser.
  | { step: "choose"; opens?: boolean }
  // Named before it is there; `types` is what the operator types on the agent's screen, none where it asks by itself.
  | { step: "open"; types: string | null }
  | { step: "waiting"; address: string | null; elsewhere?: SignInElsewhere }
  | { step: "named"; who: string | null }
  | { step: "same"; who: string | null; profile: string }
  | { step: "failed"; code: string | null };

const SIGN_IN_FAILURES = ["late", "busy", "not_installed", "refused", "code_refused", "machine_unavailable"] as const;

/**
 * A sign-in on a machine the operator does not sit at: they open the page here, and a code goes between it and that
 * machine, theirs to paste (`paste_code`) or to type on the page (`type_code`).
 */
export type SignInElsewhere = { way: "paste_code" | "type_code"; code: string | null; checking: boolean; refused: string | null };

/**
 * `계정 추가`. It opens on the two ways to add one, so nothing opens before it is asked for. An agent that signs in on its
 * own screen alone is named here and opened in the account Hide makes. In the browser: the operator signs in there, comes back and names the account, and Hide makes its folder.
 * Closing it at any step before `추가` leaves nothing behind.
 */
export function AccountSignInDialog({ view, machine, step, name, refusal, error, busy = false, switchedTo, shares, onName, onSwitchedTo, onShares, onClose, onCopy, onOpen, onCode, onBrowser, onManual, onBack, onAgain, onSubmit }: {
  view: AgentProfilesView;
  /** Where the account is made, when the operator sits at another machine. */
  machine?: string;
  step: SignInStep;
  name: string;
  /** The machine's word under the name. */
  refusal?: string | null;
  error?: string | null;
  /** The account is being added. */
  busy?: boolean;
  /** Whether the agent, which switches accounts by itself, goes on in this one too; absent while it does not. */
  switchedTo?: boolean;
  /** Whether the account shares the default one's rules, skills and commands; absent where it cannot. */
  shares?: boolean;
  onShares?: (on: boolean) => void;
  onName?: (name: string) => void;
  onSwitchedTo?: (on: boolean) => void;
  onClose?: () => void;
  /** Copies the address, or the code the page asks for; answers whether it went. */
  onCopy?: (text: string) => Promise<boolean>;
  /** Opens the page in the operator's browser. */
  onOpen?: (address: string) => void;
  /** The code the page gave. */
  onCode?: (code: string) => void;
  /** The first way was picked: the browser's, or the agent's own screen. */
  onBrowser?: () => void;
  /** The form's. */
  onManual?: () => void;
  /** Back to the two ways; a sign-in that waits ends. */
  onBack?: () => void;
  onAgain?: () => void;
  onSubmit?: () => void;
}) {
  const { t } = useInterfaceTranslation();
  // Both are the one page's: another sign-in starts with neither.
  const [copied, setCopied] = useState<string | null>(null);
  const [typed, setTyped] = useState<{ address: string | null; code: string }>({ address: null, code: "" });
  const agent = view.label;
  const address = step.step === "waiting" ? step.address : null;
  const elsewhere = step.step === "waiting" ? step.elsewhere : undefined;
  const code = typed.address === address ? typed.code : "";
  const copy = (text: string, words: string, size: "sm" | "default" = "sm") => (
    <Button variant="secondary" size={size} className="shrink-0" onClick={() => { void onCopy?.(text).then((went) => { if (went) setCopied(text); }); }} data-account-sign-in-copy="true">{copied === text ? t("agentProfiles.signIn.copied") : words}</Button>
  );
  const open = (variant: "default" | "secondary") => (address ? <Button variant={variant} onClick={() => onOpen?.(address)} data-account-sign-in-open="true">{t("agentProfiles.signIn.open")}</Button> : null);
  const otherAccount = address ? (
    <div className="flex items-center justify-between gap-md rounded-md border border-border px-md py-sm">
      <span className="min-w-0 break-keep text-body text-muted-foreground">{t("agentProfiles.signIn.otherAccount")}</span>
      {copy(address, t("agentProfiles.signIn.copy"))}
    </div>
  ) : null;
  const failure = step.step === "failed" ? (SIGN_IN_FAILURES.find((code) => code === step.code) ?? "other") : null;
  const place = machine ? <span className="min-w-0 truncate text-body font-normal text-muted-foreground" data-account-sign-in-machine="true">{machine}</span> : null;
  const foot = elsewhere?.way === "type_code" ? open("default")
    : elsewhere?.way === "paste_code" && address && !elsewhere.checking ? <Button type="submit" form="account-sign-in-code" disabled={!code.trim()} data-account-sign-in-check="true">{t("agentProfiles.signIn.check")}</Button>
    : step.step === "same" || step.step === "failed" ? <Button onClick={onAgain} data-account-sign-in-again="true">{t("agentProfiles.signIn.again")}</Button>
    : step.step === "named" || step.step === "open" ? (
      <>
        <Button variant="secondary" disabled={busy} onClick={onClose} data-account-sign-in-cancel="true">{t("common.cancel")}</Button>
        <Button type="submit" form={step.step === "open" ? "account-open" : "account-sign-in"} disabled={busy || !name.trim()} data-profile-submit="true">{t(step.step === "open" ? "agentProfiles.open.add" : "common.add")}</Button>
      </>
    ) : null;
  return (
    <Dialog open onOpenChange={(next) => { if (!next && !busy) onClose?.(); }}>
      <DialogContent showCloseButton initialFocus={step.step === "named" || step.step === "open" || step.step === "choose" ? "first" : "container"} returnFocusTo={backTo(view.agent)} className="w-(--size-add-device-sheet-w)" data-account-sign-in={step.step}>
        {step.step === "choose" || step.step === "named" ? (
          <DialogHeader>
            <DialogTitle className="flex items-center gap-sm"><AgentLogo agent={view.agent} />{t("agentProfiles.addTitle", { agent })}{place}</DialogTitle>
          </DialogHeader>
        ) : (
          <DialogPageHead title={t(step.step === "open" ? "agentProfiles.open.way" : "agentProfiles.signIn.way")} onBack={onBack} backDisabled={busy} back={{ "data-account-sign-in-back": "true" }}>
            <span className="flex min-w-0 shrink-0 items-center gap-xs text-body text-muted-foreground"><AgentLogo agent={view.agent} />{place ?? agent}</span>
          </DialogPageHead>
        )}
        <DialogBody>
          {step.step === "choose" ? (
            <div className="grid grid-cols-2 gap-sm">
              {step.opens
                ? <WayButton icon={SquareTerminalIcon} label={t("agentProfiles.open.way")} note={t("agentProfiles.open.wayNote")} onClick={onBrowser} data-account-add-way="open" />
                : <WayButton icon={GlobeIcon} label={t("agentProfiles.signIn.way")} note={t("agentProfiles.signIn.wayNote")} onClick={onBrowser} data-account-add-way="browser" />}
              <WayButton icon={FolderOpenIcon} label={t("agentProfiles.signIn.byHand")} note={t("agentProfiles.signIn.byHandNote")} onClick={onManual} data-account-add-way="form" />
            </div>
          ) : step.step === "open" ? (
            <form className="flex flex-col gap-lg" id="account-open" onSubmit={(event) => { event.preventDefault(); if (name.trim() && !busy) onSubmit?.(); }}>
              <Field label={t("agentProfiles.field.name")} htmlFor="account-open-name" refusal={refusal} note={t("agentProfiles.open.note")}>
                <Input id="account-open-name" autoFocus value={name} onChange={(event) => onName?.(event.target.value)} disabled={busy} aria-invalid={refusal ? true : undefined} data-profile-input="name" />
              </Field>
              {step.types ? (
                <div className="flex items-center justify-between gap-md rounded-md border border-border px-md py-sm">
                  <span className="min-w-0 break-keep text-body text-muted-foreground">{t("agentProfiles.open.types")}</span>
                  <code className="shrink-0 font-mono text-body text-foreground" data-account-open-types="true">{step.types}</code>
                </div>
              ) : null}
              {error ? <Note tone="error" data-profile-form-error="true">{error}</Note> : null}
            </form>
          ) : elsewhere && (!address || elsewhere.checking) ? (
            <Pending>{t(elsewhere.checking ? "agentProfiles.signIn.checking" : "agentProfiles.signIn.preparing")}</Pending>
          ) : elsewhere?.way === "paste_code" ? (
            <form className="flex flex-col gap-lg" id="account-sign-in-code" onSubmit={(event) => { event.preventDefault(); if (code.trim()) onCode?.(code); }}>
              <p className="break-keep text-subhead text-foreground">{t("agentProfiles.signIn.paste")}</p>
              <span className="flex flex-wrap items-center gap-sm">{open(code.trim() ? "secondary" : "default")}{address ? copy(address, t("agentProfiles.signIn.copy"), "default") : null}</span>
              <Field label={t("agentProfiles.signIn.code")} htmlFor="account-sign-in-code-field" refusal={elsewhere.refused ? t(elsewhere.refused === "code_not_whole" ? "agentProfiles.signIn.codeNotWhole" : "agentProfiles.signIn.codeUnsent") : null}>
                <Input id="account-sign-in-code-field" autoFocus autoComplete="off" spellCheck={false} value={code} onChange={(event) => setTyped({ address, code: event.target.value })} aria-invalid={elsewhere.refused ? true : undefined} data-account-sign-in-code="true" />
              </Field>
            </form>
          ) : elsewhere ? (
            <div className="flex flex-col gap-md">
              <p className="break-keep text-subhead text-foreground">{t("agentProfiles.signIn.type")}</p>
              {elsewhere.code ? (
                <span className="flex items-center justify-between gap-md rounded-md border border-border px-md py-sm">
                  <code className="min-w-0 break-all font-mono text-title text-foreground" data-account-sign-in-page-code="true">{elsewhere.code}</code>
                  {copy(elsewhere.code, t("common.copy"))}
                </span>
              ) : null}
              {otherAccount}
              <Pending>{t("agentProfiles.signIn.waiting")}</Pending>
            </div>
          ) : step.step === "waiting" ? (
            <div className="flex flex-col gap-lg">
              <div role="status" className="flex flex-col items-center gap-xs py-md text-center">
                <LoaderCircleIcon aria-hidden="true" className="mb-sm size-(--size-icon-lg) text-muted-foreground motion-safe:animate-spin" />
                <p className="text-balance break-keep text-subhead text-foreground">{t("agentProfiles.signIn.title")}</p>
                <p className="text-balance break-keep text-body text-muted-foreground">{t("agentProfiles.signIn.note")}</p>
              </div>
              {otherAccount}
            </div>
          ) : step.step === "named" ? (
            <form className="flex flex-col gap-lg" id="account-sign-in" onSubmit={(event) => { event.preventDefault(); if (name.trim() && !busy) onSubmit?.(); }}>
              <Status tone="ok" data-account-sign-in-who="true">{step.who ? t("agentProfiles.signIn.done", { who: step.who }) : t("agentProfiles.signIn.doneUnnamed")}</Status>
              <Field label={t("agentProfiles.field.name")} htmlFor="account-sign-in-name" refusal={refusal}>
                {/* The dialog is open since the browser: the cursor comes to the name with it. */}
                <Input id="account-sign-in-name" autoFocus value={name} onChange={(event) => onName?.(event.target.value)} onFocus={(event) => event.target.select()} disabled={busy} aria-invalid={refusal ? true : undefined} data-profile-input="name" />
              </Field>
              {shares === undefined && switchedTo === undefined ? null : (
                <div className="flex flex-col">
                  {shares === undefined ? null : <SharesRow on={shares} onChange={onShares} profile="new" />}
                  {switchedTo === undefined ? null : <AutoSwitchRow note={t("agents.autoSwitch.skipNote")} on={switchedTo} onChange={onSwitchedTo} data-profile-switched-to="new" />}
                </div>
              )}
              {error ? <Note tone="error" data-profile-error="true">{error}</Note> : null}
            </form>
          ) : step.step === "same" ? (
            <div className="flex flex-col gap-xs">
              <Status tone="warn" data-account-sign-in-same="true">{step.who ? t("agentProfiles.signIn.same", { who: step.who, profile: step.profile }) : t("agentProfiles.signIn.sameUnnamed", { profile: step.profile })}</Status>
              <p className="break-keep text-body text-muted-foreground">{t("agentProfiles.signIn.sameNote")}</p>
            </div>
          ) : <Note tone="error" data-account-sign-in-failed={failure}>{t(`agentProfiles.signIn.failed.${failure ?? "other"}`, { agent, machine: machine ?? t("agentProfiles.signIn.thisComputer") })}</Note>}
        </DialogBody>
        {foot ? <DialogFooter>{foot}</DialogFooter> : null}
      </DialogContent>
    </Dialog>
  );
}

function Pending({ children }: { children: ReactNode }) {
  return <p role="status" className="flex items-center gap-sm text-body text-subtle-foreground"><LoaderCircleIcon aria-hidden="true" className="size-(--size-icon) motion-safe:animate-spin" />{children}</p>;
}

/** An agent running with the profile, or starting with it before it has a pane to show (`starting`). */
export type InUseAgent = { id: string; title: string; place: string; asleep: boolean; starting?: boolean };

/**
 * What a delete leaves without the profile, one row each in its dialog (B27;
 * PRD agent-profiles-phase2 B22, D-16): a project that starts with it, which
 * goes back to the agent's default, and the Settings › Mission candidates
 * that name it, which stay as a missing profile.
 * Hide AI's Runs on or fallback item of it stays as a missing profile too, which Hide AI passes over (B21).
 */
export type ProfileUse = { kind: "project"; name: string } | { kind: "candidates"; count: number } | { kind: "hide_ai" };

/** A use's row: what it is, then what the delete does to it. */
function useWords(use: ProfileUse, t: ReturnType<typeof useInterfaceTranslation>["t"]): { what: string; effect: string } {
  switch (use.kind) {
    case "project":
      return { what: use.name, effect: t("agentProfiles.use.projectEffect") };
    case "candidates":
      return { what: t("agentProfiles.use.candidates", { count: use.count }), effect: t("agentProfiles.use.candidatesEffect") };
    case "hide_ai":
      return { what: t("agentProfiles.use.hideAi"), effect: t("agentProfiles.use.hideAiEffect") };
  }
}

/**
 * Deleting a profile (B27): refused while agents run with it, sleeping ones
 * included, each with the way to it; otherwise what the delete takes away and
 * what uses the profile, each with what the delete does to it, before it does.
 */
export function ProfileDeleteDialog({ open, onOpenChange, of, profile, location, inUse, uses, busy = false, onConfirm, onShow }: { open: boolean; onOpenChange?: (open: boolean) => void; /** The row it was opened over, for the keyboard's way back. */ of?: { agent: string; id: string }; profile: string; location: string; inUse: readonly InUseAgent[]; uses: readonly ProfileUse[]; busy?: boolean; onConfirm?: () => void; onShow?: (id: string) => void }) {
  const { t } = useInterfaceTranslation();
  const refused = inUse.length > 0;
  return (
    <AlertDialog open={open} onOpenChange={onOpenChange}>
      <AlertDialogContent returnFocusTo={of ? backTo(of.agent, of.id) : undefined} data-profile-delete-dialog={refused ? "refused" : "confirm"}>
        <AlertDialogHeader>
          <AlertDialogTitle>{refused ? t("agentProfiles.inUseTitle", { profile }) : t("agentProfiles.deleteTitle", { profile })}</AlertDialogTitle>
          <AlertDialogDescription className="break-keep">{refused ? t("agentProfiles.inUse") : t("agentProfiles.deleteBody", { location })}</AlertDialogDescription>
        </AlertDialogHeader>
        {refused ? (
          <ul className="flex flex-col divide-y divide-border rounded-md border border-border" data-profile-in-use="true">
            {inUse.map((agent, index) => (
              <li key={agent.id || `starting-${index}`} className="flex min-w-0 items-center gap-sm px-md py-sm" data-profile-in-use-starting={agent.starting ? "true" : undefined}>
                <span className="min-w-0 flex-1 truncate text-body text-foreground">
                  {agent.title}
                  {agent.place ? <span className="text-muted-foreground"> · {agent.place}</span> : null}
                </span>
                {agent.starting ? <Badge>{t("agentProfiles.starting")}</Badge> : agent.asleep ? <Badge>{t("agentProfiles.asleep")}</Badge> : null}
                {agent.starting ? null : (
                  <Button variant="text" size="inline" onClick={() => onShow?.(agent.id)} data-profile-in-use-open={agent.id}>
                    {t("agentProfiles.show")}
                  </Button>
                )}
              </li>
            ))}
          </ul>
        ) : uses.length > 0 ? (
          <div className="flex flex-col gap-xs" data-profile-delete-uses="true">
            <p className="break-keep text-body text-subtle-foreground">{t("agentProfiles.deleteUses")}</p>
            <ul className="flex flex-col gap-xxs pl-md">
              {uses.map((use) => {
                const words = useWords(use, t);
                return (
                  <li key={`${use.kind}:${words.what}`} className="list-disc break-keep text-body text-foreground" data-profile-use={use.kind}>
                    {words.what}
                    <span className="text-muted-foreground"> · {words.effect}</span>
                  </li>
                );
              })}
            </ul>
          </div>
        ) : null}
        <AlertDialogFooter>
          {refused ? <AlertDialogCancel>{t("common.close")}</AlertDialogCancel> : (
            <>
              <AlertDialogCancel>{t("agentProfiles.deleteKeep")}</AlertDialogCancel>
              <AlertDialogAction
                disabled={busy}
                onClick={(event) => {
                  // The dialog stays until the core answers: a delete it
                  // refuses lists what refused it here.
                  event.preventDefault();
                  onConfirm?.();
                }}
                data-profile-delete-confirm="true"
              >{t("agentProfiles.deleteConfirm", { profile })}</AlertDialogAction>
            </>
          )}
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

/** A project's chosen profile per agent: an id, or null to follow the agent default. */
export type ProjectProfileChoice = { view: AgentProfilesView; chosen: string | null };

const FOLLOW = "__agent_default";

/**
 * Project settings › Working style › Agent accounts (B15): one row per agent
 * that has profiles on the project's device; none, and the group is absent.
 */
export function ProjectAgentAccounts({ rows, disabled = false, onChange, status }: { rows: readonly ProjectProfileChoice[]; disabled?: boolean; onChange?: (agent: string, profile: string | null) => void; status?: (agent: string) => ReactNode }) {
  const { t } = useInterfaceTranslation();
  const shown = rows.filter((row) => row.view.profiles.some((profile) => !profile.builtIn));
  if (shown.length === 0) return null;
  return (
    <Group title={t("agentProfiles.project.title")} caption={t("agentProfiles.project.caption")} note={t("agentProfiles.project.note")} data-project-agent-accounts="true">
      {shown.map(({ view, chosen }) => {
        const agentDefault = view.profiles.find((profile) => profile.isDefault) ?? view.profiles[0]!;
        return (
          <Row key={view.agent} label={<span className="flex min-w-0 items-center gap-sm"><AgentLogo agent={view.agent} /><span className="min-w-0 truncate">{view.label}</span></span>} detail={status?.(view.agent)} data-project-agent-account={view.agent}>
            <Select value={chosen ?? FOLLOW} disabled={disabled} onValueChange={(next) => onChange?.(view.agent, next === FOLLOW ? null : next)}>
              <SelectTrigger aria-label={t("agentProfiles.project.title")} data-project-agent-account-value={chosen ?? "follow"}><SelectValue /></SelectTrigger>
              <SelectContent>
                <SelectItem value={FOLLOW}>{t("agentProfiles.project.follow", { profile: profileName(agentDefault, t) })}</SelectItem>
                <SelectSeparator />
                {view.profiles.map((profile) => <SelectItem key={profile.id} value={profile.id}>{profileName(profile, t)}</SelectItem>)}
              </SelectContent>
            </Select>
          </Row>
        );
      })}
    </Group>
  );
}
