import { ChevronLeftIcon } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type FormEvent, type ReactNode } from "react";
import { Trans } from "react-i18next";
import type { Actions } from "./actions";
import { callAutomations, type SchedulePreview } from "./automationCall";
import { addCall, botDraftFor, datePlus, draftAddCall, draftFormOf, draftOf, draftRegistration, type DraftValues, type Runner, draftSchedule, editCall, emptyField, exampleDraft, ONCE_QUICK_DAYS, refusalField, refusalKey, shownOwnFolder, type AutomationExample, type FormDraft, type ScheduleDraft, type ScheduleKind } from "./automationDraft";
import { onceText, scheduleText, untilText, wallDay, whenText, WEEKDAYS, weekdayText } from "./automationWords";
import { BotRunnerFields } from "./AutomationBotFields";
import { AgentPicker, useStartCatalog } from "./components/agent-picker";
import { BotFace } from "./components/bot-mark";
import { useMinuteClock } from "./components/elapsed";
import { Button } from "./components/ui/button";
import { Checkbox } from "./components/ui/checkbox";
import { DialogBody, DialogFooter, DialogHeader, DialogTitle } from "./components/ui/dialog";
import { Input } from "./components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "./components/ui/select";
import { Textarea } from "./components/ui/textarea";
import { ToggleGroup, ToggleGroupItem } from "./components/ui/toggle-group";
import { effortsWithSaved, selectKind } from "./agentPicker";
import { startItems } from "./agentProfiles";
import { deskOn } from "./desk";
import { botsOf } from "./deskBots";
import { useInterfaceTranslation } from "./i18n/client";
import { requireInterfaceLanguage } from "./i18n/locale";
import { cn } from "./lib/utils";
import { listedWorkspaces, localDeviceId, type Automation, type AutomationOrigin, type AutomationSchedule, type AutomationsSection, type AutomationWeekday, type Workspace } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

// The automation form (PRD automations B4-B8, B26): name, task, the agent
// as an agent start lists it, the folder, the schedule with what it reads as
// and when it runs next. While Hide Bot is on, 실행할 것 picks an agent or a
// bot, whose fields take the agent's and the folder's place (PRD
// bot-automation B1, B2, D-17). The schedule is read by the core as it is typed
// (`preview`); a value the core refuses is one red line under its field and
// [만들기] waits until it reads. A make opens the new automation's detail,
// with its manual run's terminal when it was asked to run now (B8).
// A bot's 개요 opens the same form in a dialog over the bot, its 실행할 것
// that bot, fixed; a make closes the dialog and the bot stays in front
// (mission-132 three-asks 3). `편집` pressed inside the bot's room opens an
// automation of that bot in the same dialog, and a save closes it
// (mission-135 bot-side-automation). A card's `고치기` opens the same dialog with
// 지침 focused, an automation's edit, or a reply's draft as a new automation
// filled with its lines, whose make registers that draft as the card's
// `[등록]` does (round-3 decision 26). A bot automation's form holds its check
// method beside 지침: the line, the steps and the 못 봄 rule its card shows.

const OWN_FOLDER = "__own";
const DEFAULT_EFFORT = "__default";
/** 한 번 first among the choices (mission-104 S-2). */
const KINDS: readonly ScheduleKind[] = ["once", "daily", "weekdays", "weekly", "every_minutes", "every_hours", "cron"];
const KIND_KEY = {
  once: "automationScreen.form.kind.once",
  daily: "automationScreen.form.kind.daily",
  weekdays: "automationScreen.form.kind.weekdays",
  weekly: "automationScreen.form.kind.weekly",
  every_minutes: "automationScreen.form.kind.everyMinutes",
  every_hours: "automationScreen.form.kind.everyHours",
  cron: "automationScreen.form.kind.cron",
} as const satisfies Record<ScheduleKind, string>;
/** The words of each starting point the empty screen offers (B2); the screen's list and the form read the same ones. */
export const EXAMPLE_WORDS = {
  report: { name: "automationScreen.example.report.name", task: "automationScreen.example.report.task" },
  briefing: { name: "automationScreen.example.briefing.name", task: "automationScreen.example.briefing.task" },
  ci: { name: "automationScreen.example.ci.name", task: "automationScreen.example.ci.task" },
} as const satisfies Record<AutomationExample, { name: string; task: string }>;
/**
 * The minutes the form offers, a copy of `EVERY_MINUTES` in
 * `hide-core/src/automations/schedule.rs` (D-06), which neither the preview
 * nor the section names; a value the core stops offering is refused under the
 * schedule (`schedule_minutes_out_of_range`).
 */
const MINUTES = [5, 10, 15, 30];
const HOURS = Array.from({ length: 12 }, (_, index) => index + 1);
/** How long typing waits before the core reads the schedule, so a cron line is read once it is written, not per key. */
const PREVIEW_WAIT_MS = 200;

type Refusal = { field: ReturnType<typeof refusalField>; code: string };
type Preview = { state: "reading" } | { state: "read"; value: SchedulePreview } | { state: "refused"; code: string };

/** This machine's projects a run may work in: listed, not temporary (B5). */
function useFolders(): Workspace[] {
  const workspaces = useShellStore((s) => s.rest?.navigator?.workspaces);
  const local = useShellStore((s) => localDeviceId(s.rest));
  return useMemo(() => listedWorkspaces(workspaces ?? []).filter((workspace) => workspace.device_id === local && !workspace.temporary), [workspaces, local]);
}

/**
 * The form opened in a dialog over a bot's screen: a new automation that writes to `bot`, or one of its own edited, which
 * `close` puts away. `task` opens it with 지침 focused (a card's `고치기`); `draft` is the reply's draft card its `고치기`
 * opened it from, its lines filling the form and its make registering that card.
 */
export type BotAutomationDialog = { bot: string; close: () => void; task?: boolean; draft?: { values: DraftValues; origin: AutomationOrigin } };

export function AutomationForm({ section, automation, example = null, dialog = null, actions }: { section: AutomationsSection; automation: Automation | null; example?: AutomationExample | null; /** A new automation, or an edit, opened inside a bot's room, drawn inside its `DialogContent`. */ dialog?: BotAutomationDialog | null; actions: Actions }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  // A new automation's fields start here; an edit keeps only what was changed here over the automation as it is now.
  const [changed, setChanged] = useState<Partial<FormDraft>>(() => {
    if (automation) return {};
    if (example) return exampleDraft(example, section.last_choice, { name: t(EXAMPLE_WORDS[example].name), task: t(EXAMPLE_WORDS[example].task) });
    if (dialog?.draft) return draftFormOf(dialog.draft.values, section.last_choice);
    return dialog ? botDraftFor(dialog.bot, section.last_choice) : draftOf(null, section.last_choice);
  });
  const draft: FormDraft = { ...draftOf(automation, section.last_choice), ...changed };
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [sending, setSending] = useState(false);
  const [touched, setTouched] = useState({ name: false, task: false });
  // A field left by a press (a pointer down on 봇, 만들기, ...) gets its red line once that press has landed: drawn at the
  // press, the line moves what is below the field, and the press's release lands on something else (PRD bot-automation e2e).
  const pressing = useRef(false);
  useEffect(() => {
    const down = () => {
      pressing.current = true;
    };
    const up = () => {
      pressing.current = false;
    };
    window.addEventListener("pointerdown", down, true);
    window.addEventListener("pointerup", up, true);
    window.addEventListener("pointercancel", up, true);
    return () => {
      window.removeEventListener("pointerdown", down, true);
      window.removeEventListener("pointerup", up, true);
      window.removeEventListener("pointercancel", up, true);
    };
  }, []);
  const leave = (name: "name" | "task") => () => {
    const mark = () => setTouched((now) => (now[name] ? now : { ...now, [name]: true }));
    if (!pressing.current) return mark();
    // The click ends the press; one that never comes (the pointer slid off) leaves the line to the next leave or click.
    window.addEventListener("click", mark, { once: true });
  };
  // An answer that lands after the form closed (cancel, back, another screen) moves nothing (B8).
  const open = useRef(true);
  useEffect(() => {
    open.current = true;
    return () => {
      open.current = false;
    };
  }, []);
  const { preview, ownFolder } = usePreview(draft.schedule, draft.name);
  const desk = useShellStore((s) => s.desk);
  // 봇 is offered only while Hide Bot is on; a bot automation opened while it is off keeps its choice drawn (D-17).
  // In a bot's dialog the bot is fixed, so there is nothing to pick.
  const runners = dialog === null && (deskOn(desk) || draft.runner === "bot");
  const fixedBot = dialog ? botsOf(desk).find((one) => one.id === dialog.bot) ?? null : null;
  const setRunner = (runner: Runner) => {
    if (runner === draft.runner) return;
    const first = botsOf(desk)[0]?.id ?? null;
    change({ runner, bot: runner === "bot" && draft.bot.id === null ? { ...draft.bot, id: first } : draft.bot });
  };
  const folders = useFolders();
  const chosen = draft.folder === null ? null : folders.find((workspace) => workspace.path === draft.folder) ?? null;
  const git = chosen?.is_git === true;
  const empty = emptyField(draft);
  // A done once automation's own date has passed: while an edit keeps that date the core takes the edit, which sends no schedule,
  // so its passing is no refusal; a date the operator changed is read again (S-3).
  const keptPast = automation !== null && automation.schedule.kind === "once" && preview.state === "refused" && preview.code === "schedule_once_past"
    && JSON.stringify(draftSchedule(draft.schedule)) === JSON.stringify(automation.schedule);
  const refused = preview.state === "refused" && !keptPast;
  const blocked = empty !== null || refused || sending;
  const change = (patch: Partial<FormDraft>) => {
    setChanged((current) => ({ ...current, ...patch }));
    setRefusal(null);
  };
  const changeSchedule = (patch: Partial<ScheduleDraft>) => change({ schedule: { ...draft.schedule, ...patch } });
  const close = () => (dialog ? dialog.close() : useUiStore.getState().setAutomations(automation ? { form: null } : { selected: null, run: null, form: null }));

  const submit = async (runNow: boolean) => {
    if (blocked) return;
    setSending(true);
    if (automation) {
      const call = editCall(automation, draft, git);
      const answer = call ? await callAutomations(call) : null;
      if (!open.current) return;
      setSending(false);
      if (answer && !answer.ok) return setRefusal({ field: refusalField(answer.code), code: answer.code });
      if (dialog) return dialog.close();
      useUiStore.getState().setAutomations({ form: null });
      return;
    }
    const answer = await callAutomations(dialog?.draft ? draftAddCall(draftRegistration(dialog.draft.values, draft, runNow), dialog.draft.origin) : addCall(draft, git, runNow, example));
    if (!open.current) return;
    setSending(false);
    if (!answer.ok) return setRefusal({ field: refusalField(answer.code), code: answer.code });
    // From a bot's dialog the bot stays in front, its 개요 listing the new automation from the section.
    if (dialog) return dialog.close();
    // The new automation's detail, with the terminal of the run it started, held until the section has them (B8).
    // A bot's run is its post in the bot's room, opened from its mark; only an agent's run has a run screen (PRD bot-automation D-28).
    const run = draft.runner === "bot" ? null : answer.value.run ?? null;
    useUiStore.getState().setAutomations({ selected: answer.value.id, run, form: null, arriving: true });
  };

  // An empty name or task is one red line under its field once the field was left (B7); [만들기] already waits.
  const missing = (name: "name" | "task") => (touched[name] && !draft[name].trim() ? (name === "name" ? "automation_name_missing" : "automation_task_missing") : null);
  const field = (name: Refusal["field"]) => {
    if (refusal?.field === name) return <RefusalLine code={refusal.code} field={name} />;
    const empty = name === "name" || name === "task" ? missing(name) : null;
    return empty ? <RefusalLine code={empty} field={name} /> : null;
  };
  const scheduleRefusal = refusal?.field === "schedule" ? refusal.code : refused && preview.state === "refused" ? preview.code : null;
  const onSubmit = (event: FormEvent) => {
    event.preventDefault();
    void submit(false);
  };
  const fields = (
    <>
      {/* The screen keeps the fields to a reading width; a dialog is that width already, its fields reaching its buttons' edge. */}
      <div className={cn("grid grid-cols-[max-content_minmax(0,1fr)] items-start gap-x-lg gap-y-md", dialog === null && "max-w-(--size-mission-panel-words)")}>
        <Field label={t("automationScreen.form.name")} htmlFor="automation-name">
          <Input id="automation-name" autoFocus={!dialog?.task} value={draft.name} maxLength={80} placeholder={t("automationScreen.form.namePlaceholder")} onChange={(event) => change({ name: event.target.value })} onBlur={leave("name")} aria-invalid={refusal?.field === "name" || missing("name") !== null || undefined} data-automation-field="name" />
          {field("name")}
        </Field>
        {dialog ? (
          <Field label={t("automationScreen.form.runner")}>
            <span className="flex h-(--size-control) min-w-0 items-center gap-xs text-body text-foreground" data-automation-field="runner" data-automation-runner-fixed={dialog.bot}>
              {fixedBot ? <BotFace bot={fixedBot} size="line" /> : null}
              <span className="truncate">{fixedBot?.name}</span>
            </span>
            {field("bot")}
          </Field>
        ) : runners ? (
          <Field label={t("automationScreen.form.runner")}>
            <ToggleGroup type="single" className="self-start" value={draft.runner} onValueChange={(value) => value && setRunner(value as Runner)} data-automation-field="runner">
              <ToggleGroupItem value="agent" data-automation-runner="agent">{t("automationScreen.form.runnerAgent")}</ToggleGroupItem>
              <ToggleGroupItem value="bot" data-automation-runner="bot">{t("automationScreen.form.runnerBot")}</ToggleGroupItem>
            </ToggleGroup>
          </Field>
        ) : null}
        {draft.runner === "bot" && desk ? (
          <Field label="">
            <BotRunnerFields desk={desk} bot={draft.bot} fixed={dialog !== null} folders={folders} change={(bot) => change({ bot })} field={field} />
          </Field>
        ) : null}
        <Field label={draft.runner === "bot" ? t("automationScreen.form.botTask") : t("automationScreen.form.task")} htmlFor="automation-task">
          <Textarea id="automation-task" rows={4} autoFocus={dialog?.task === true} value={draft.task} placeholder={draft.runner === "bot" ? t("automationScreen.form.botTaskPlaceholder") : t("automationScreen.form.taskPlaceholder")} onChange={(event) => change({ task: event.target.value })} onBlur={leave("task")} aria-invalid={refusal?.field === "task" || missing("task") !== null || undefined} data-automation-field="task" />
          {field("task")}
        </Field>
        {draft.runner === "bot" ? (
          // How a run checks (round-3 decision 26): the line the card's 확인 shows, its steps one to a line, and its 못 봄 rule.
          <Field label={t("automationScreen.form.method")} htmlFor="automation-method">
            <Input id="automation-method" value={draft.method.line} maxLength={200} placeholder={t("automationScreen.form.methodPlaceholder")} onChange={(event) => change({ method: { ...draft.method, line: event.target.value } })} aria-invalid={refusal?.field === "method" || undefined} data-automation-field="method" />
            <Textarea rows={3} value={draft.method.steps} placeholder={t("automationScreen.form.methodStepsPlaceholder")} aria-label={t("automationScreen.form.methodSteps")} onChange={(event) => change({ method: { ...draft.method, steps: event.target.value } })} data-automation-field="method-steps" />
            <Input value={draft.method.miss} maxLength={200} placeholder={t("automationScreen.form.methodMissPlaceholder")} aria-label={t("automationScreen.form.methodMiss")} onChange={(event) => change({ method: { ...draft.method, miss: event.target.value } })} data-automation-field="method-miss" />
            {field("method")}
          </Field>
        ) : null}
        {draft.runner === "agent" ? (<>
        <Field label={t("automationScreen.form.agent")}>
          <AgentFields draft={draft} change={change} actions={actions} />
          <p className="text-caption text-muted-foreground">{t("automationScreen.form.agentHint")}</p>
          {field("agent")}
        </Field>
        <Field label={t("automationScreen.form.folder")}>
          <Select value={draft.folder ?? OWN_FOLDER} onValueChange={(value) => change({ folder: value === OWN_FOLDER ? null : value, worktree: false })}>
            <SelectTrigger aria-label={t("automationScreen.form.folder")} className="w-full min-w-0" data-automation-field="folder"><SelectValue /></SelectTrigger>
            <SelectContent>
              <SelectItem value={OWN_FOLDER}>{t("automationScreen.form.folderNone")}</SelectItem>
              {draft.folder !== null && !chosen ? <SelectItem value={draft.folder}>{draft.folder}</SelectItem> : null}
              {folders.map((workspace) => <SelectItem key={workspace.id} value={workspace.path} description={workspace.path}>{workspace.label}</SelectItem>)}
            </SelectContent>
          </Select>
          {draft.folder === null && ownFolder ? (
            <p className="truncate font-mono text-caption text-muted-foreground" data-automation-own-folder="true">{shownOwnFolder(section.own_folder_root, ownFolder)}</p>
          ) : null}
          {git ? (
            <label className="flex items-center gap-xs text-body text-subtle-foreground">
              <Checkbox checked={draft.worktree} onCheckedChange={(checked) => change({ worktree: checked === true })} data-automation-field="worktree" />
              {t("automationScreen.form.worktree")}
            </label>
          ) : null}
          {field("folder")}
        </Field>
        </>) : null}
        <Field label={t("automationScreen.form.schedule")}>
          <ScheduleFields schedule={draft.schedule} change={changeSchedule} language={language} zone={section.zone} />
          {scheduleRefusal ? <RefusalLine code={scheduleRefusal} field="schedule" /> : keptPast && automation?.schedule.kind === "once" ? <DoneLine schedule={automation.schedule} /> : <PreviewLine preview={preview} />}
        </Field>
      </div>
      {refusal?.field === "form" ? <div className="pt-md"><RefusalLine code={refusal.code} field="form" /></div> : null}
    </>
  );
  const buttons = (
    <>
      <Button type="button" variant="text" size="sm" onClick={close} data-automation-cancel="true">{t("automationScreen.form.cancel")}</Button>
      {automation ? null : (
        <Button type="button" variant="secondary" size="sm" disabled={blocked} onClick={() => void submit(true)} data-automation-create-run="true">{t("automationScreen.form.createRun")}</Button>
      )}
      <Button type="submit" size="sm" disabled={blocked} data-automation-create={automation ? undefined : "true"} data-automation-save={automation ? "true" : undefined}>
        {automation ? t("automationScreen.form.save") : t("automationScreen.form.create")}
      </Button>
    </>
  );
  if (dialog) {
    return (
      <form className="flex min-h-0 flex-1 flex-col" onSubmit={onSubmit} data-automation-form={automation ? "edit" : "new"} data-automation-dialog={dialog.bot}>
        <DialogHeader>
          <DialogTitle className="truncate">{automation ? t("automationScreen.form.editTitle", { name: automation.name }) : fixedBot ? t("automationScreen.form.newBotTitle", { name: fixedBot.name }) : t("automationScreen.form.newTitle")}</DialogTitle>
        </DialogHeader>
        <DialogBody>{fields}</DialogBody>
        <DialogFooter>{buttons}</DialogFooter>
      </form>
    );
  }
  return (
    <>
      <div className="flex shrink-0 items-center gap-sm border-b border-border px-lg py-sm" data-automation-form-head="true">
        <Button variant="text" size="sm" className="-ml-xs gap-xxs px-xs" onClick={close} data-automation-back="true">
          <ChevronLeftIcon aria-hidden="true" />
          <span className="max-w-(--size-mission-table-project) truncate">{automation ? automation.name : t("automationScreen.back")}</span>
        </Button>
        <h1 className="min-w-0 flex-1 truncate text-subhead font-semibold">{automation ? t("automationScreen.form.editTitle", { name: automation.name }) : t("automationScreen.form.newTitle")}</h1>
      </div>
      <form className="min-h-0 flex-1 overflow-y-auto px-lg py-md" onSubmit={onSubmit} data-automation-form={automation ? "edit" : "new"}>
        {fields}
        <div className="flex max-w-(--size-mission-panel-words) flex-wrap justify-end gap-sm pt-lg">{buttons}</div>
      </form>
    </>
  );
}

function Field({ label, htmlFor, children }: { label: string; htmlFor?: string; children: ReactNode }) {
  return (
    <>
      <label htmlFor={htmlFor} className="pt-xs text-caption text-muted-foreground">{label}</label>
      <div className="flex min-w-0 flex-col gap-xs">{children}</div>
    </>
  );
}

function RefusalLine({ code, field }: { code: string; field: string }) {
  const { t } = useInterfaceTranslation();
  return <p role="alert" className="text-caption text-destructive" data-automation-refusal={code} data-automation-refusal-field={field}>{t(refusalKey(code))}</p>;
}

/** `평일 09:00 · 다음: 목 11-20 09:00 · 이 기계 시간대` (B6); a once schedule `12-02(수) 09:00 한 번 · 7일 뒤 · 이 기계 시간대` (S-2). */
/** `11-25(수) 18:56 한 번 · 끝남`: the saved date of a done once automation, which an edit that keeps it sends unchanged (S-3). */
function DoneLine({ schedule }: { schedule: Extract<AutomationSchedule, { kind: "once" }> }) {
  const { t, i18n } = useInterfaceTranslation();
  return <p className="text-caption text-subtle-foreground" data-automation-preview="done">{`${t("automation.schedule.onceAt", { when: onceText(schedule, requireInterfaceLanguage(i18n.language), t) })} · ${t("automation.next.done")}`}</p>;
}

function PreviewLine({ preview }: { preview: Preview }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const now = useMinuteClock();
  if (preview.state !== "read") return <p className="text-caption text-muted-foreground" aria-hidden="true">&nbsp;</p>;
  const { value } = preview;
  if (value.reads_as.kind === "once" && value.next_run_at_unix_ms !== null) {
    const until = untilText(value.reads_as, value.next_run_at_unix_ms, now, value.zone ?? undefined, language, t);
    return <p className="text-caption text-subtle-foreground" data-automation-preview="once"><Trans i18n={i18n} t={t} i18nKey="automationScreen.form.previewOnce" values={{ when: onceText(value.reads_as, language, t), until }} components={{ when: <span className="font-semibold text-foreground" /> }} /></p>;
  }
  const reads = scheduleText(value.reads_as, language, t);
  const text = value.next_run_at_unix_ms === null
    ? t("automationScreen.form.previewNever", { reads })
    : t("automationScreen.form.preview", { reads, next: whenText(value.next_run_at_unix_ms, now, value.zone ?? undefined, language, t) });
  return <p className="text-caption text-subtle-foreground" data-automation-preview="true">{text}</p>;
}

/**
 * The core's reading of the schedule and the name as they are typed (B5-B7);
 * a newer draft's answer replaces an older one. The schedule's reading is
 * kept while only the name moves, so its line, a refusal too, stays as a name
 * is typed; the own folder is the last one the core named, kept while the next
 * is read or the schedule is refused, so the folder line does not come and go
 * with each key.
 */
function usePreview(schedule: ScheduleDraft, name: string): { preview: Preview; ownFolder: string | null } {
  const live = useShellStore((s) => s.connection === "live");
  const scheduleKey = JSON.stringify(draftSchedule(schedule));
  const key = JSON.stringify({ schedule: draftSchedule(schedule), name: name.trim() });
  const [preview, setPreview] = useState<{ scheduleKey: string; value: Preview }>({ scheduleKey: "", value: { state: "reading" } });
  const [ownFolder, setOwnFolder] = useState<string | null>(null);
  const latest = useRef(key);
  latest.current = key;
  useEffect(() => {
    if (!live) return undefined;
    const timer = setTimeout(() => {
      const draft = JSON.parse(key) as { schedule: AutomationSchedule; name: string };
      void callAutomations({ call: "preview", schedule: draft.schedule, name: draft.name }).then((answer) => {
        if (latest.current !== key) return;
        // A call the socket dropped says nothing about the schedule; the next connection reads it again.
        if (!answer.ok && answer.code === "socket_closed") return;
        setPreview({ scheduleKey: JSON.stringify(draft.schedule), value: answer.ok ? { state: "read", value: answer.value } : { state: "refused", code: answer.code } });
        if (answer.ok) setOwnFolder(answer.value.own_folder);
      });
    }, PREVIEW_WAIT_MS);
    return () => clearTimeout(timer);
  }, [key, live]);
  return { preview: preview.scheduleKey === scheduleKey ? preview.value : { state: "reading" }, ownFolder };
}

/** The agent with its profile and model as an agent start picks them, and its effort (B4, D-07). */
function AgentFields({ draft, change, actions }: { draft: FormDraft; change: (patch: Partial<FormDraft>) => void; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const rest = useShellStore((s) => s.rest);
  const usage = useShellStore((s) => s.usage);
  const menu = useMemo(() => startItems(rest, localDeviceId(rest), usage), [rest, usage]);
  // An automation runs on this machine in the item it names, so no project's choice stands in for it.
  const catalog = useStartCatalog(draft.agent.kind, { device_id: localDeviceId(rest), id: "" }, draft.agent.profile);
  const efforts = effortsWithSaved(draft.agent, catalog);
  const start = () => useShellStore.getState().rest?.ui_state?.agent_start;
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-xs" data-automation-field="agent" data-automation-agent={draft.agent.kind}>
      <AgentPicker
        actions={actions}
        value={{ kind: draft.agent.kind, model: draft.agent.model, effort: null }}
        catalog={catalog}
        withEffort={false}
        onChange={(next) => {
          if (next.kind === "terminal") return;
          const same = next.kind === draft.agent.kind;
          change({ agent: { kind: next.kind, profile: same ? draft.agent.profile : "default", model: next.model, effort: same ? draft.agent.effort : null } });
        }}
        items={{
          list: menu.items,
          profile: draft.agent.profile,
          showLeft: menu.showLeft,
          onItem: (item) => change({ agent: { kind: item.kind, profile: item.profile, model: item.kind === draft.agent.kind ? draft.agent.model : selectKind(item.kind, start()).model, effort: item.kind === draft.agent.kind ? draft.agent.effort : null } }),
        }}
      />
      {efforts.length > 0 ? (
        <Select value={draft.agent.effort ?? DEFAULT_EFFORT} onValueChange={(value) => change({ agent: { ...draft.agent, effort: value === DEFAULT_EFFORT ? null : value } })}>
          <SelectTrigger aria-label={t("automationScreen.form.effort")} className="w-auto shrink-0" data-automation-field="effort"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem value={DEFAULT_EFFORT}>{`${t("automationScreen.form.effort")} · ${t("automationScreen.form.effortDefault")}`}</SelectItem>
            {efforts.map((effort) => <SelectItem key={effort} value={effort}>{effort}</SelectItem>)}
          </SelectContent>
        </Select>
      ) : null}
    </div>
  );
}

/**
 * 한 번 with its date, its time and the quick picks 내일, 3일 뒤, 1주일 뒤 / 매일 / 평일 / 매주 with its days / N시간마다 with its
 * interval, each with its time; N분마다 from each hour's start; or a cron line (B6, S-2). The choices are all in view, 한 번 first.
 */
function ScheduleFields({ schedule, change, language, zone }: { schedule: ScheduleDraft; change: (patch: Partial<ScheduleDraft>) => void; language: ReturnType<typeof requireInterfaceLanguage>; zone: string | undefined }) {
  const { t } = useInterfaceTranslation();
  // Today on the machine that runs it, which the quick picks count from and a first pick of 한 번 starts the day after.
  const today = wallDay(useMinuteClock(), zone);
  return (
    <div className="flex min-w-0 flex-col gap-sm">
      <ToggleGroup
        type="single"
        variant="pill"
        value={schedule.kind}
        onValueChange={(value) => {
          if (!value) return;
          const kind = value as ScheduleKind;
          change(kind === "once" && !schedule.date ? { kind, date: datePlus(today, 1) } : { kind });
        }}
        aria-label={t("automationScreen.form.schedule")}
        data-automation-field="schedule-kind"
      >
        {KINDS.map((kind) => <ToggleGroupItem key={kind} variant="pill" value={kind} data-automation-schedule-kind={kind}>{t(KIND_KEY[kind])}</ToggleGroupItem>)}
      </ToggleGroup>
      {schedule.kind === "once" ? (
        <div className="flex min-w-0 flex-wrap items-center gap-sm" data-automation-once-fields="true">
          <Input type="date" className="w-auto shrink-0" value={schedule.date} min={today} aria-label={t("automationScreen.form.date")} onChange={(event) => change({ date: event.target.value })} data-automation-field="date" />
          <Input type="time" step={60} className="w-auto shrink-0" value={schedule.time} aria-label={t("automationScreen.form.time")} onChange={(event) => change({ time: event.target.value })} data-automation-field="time" />
          {/* The quick picks wrap as one group, never one of them alone. */}
          <div className="flex shrink-0 items-center gap-xs">
          {ONCE_QUICK_DAYS.map((days) => {
            const date = datePlus(today, days);
            return (
              <Button key={days} type="button" variant="outline" size="sm" className="h-(--size-control)" aria-pressed={schedule.date === date} onClick={() => change({ date })} data-automation-once-quick={days}>
                {t(days === 1 ? "automationScreen.form.quick.tomorrow" : days === 3 ? "automationScreen.form.quick.threeDays" : "automationScreen.form.quick.week")}
              </Button>
            );
          })}
          </div>
        </div>
      ) : (
      <div className="flex min-w-0 flex-wrap items-center gap-sm">
        {schedule.kind === "every_minutes" ? (
          <Select value={String(schedule.minutes)} onValueChange={(value) => change({ minutes: Number(value) })}>
            <SelectTrigger aria-label={t("automationScreen.form.interval")} className="w-auto shrink-0" data-automation-field="minutes"><SelectValue /></SelectTrigger>
            <SelectContent>
              {MINUTES.map((minutes) => <SelectItem key={minutes} value={String(minutes)} data-automation-minutes={minutes}>{t("automationScreen.form.minutesValue", { minutes })}</SelectItem>)}
            </SelectContent>
          </Select>
        ) : null}
        {schedule.kind === "every_hours" ? (
          <Select value={String(schedule.hours)} onValueChange={(value) => change({ hours: Number(value) })}>
            <SelectTrigger aria-label={t("automationScreen.form.interval")} className="w-auto shrink-0" data-automation-field="hours"><SelectValue /></SelectTrigger>
            <SelectContent>
              {HOURS.map((hours) => <SelectItem key={hours} value={String(hours)}>{t("automationScreen.form.hoursValue", { count: hours })}</SelectItem>)}
            </SelectContent>
          </Select>
        ) : null}
        {schedule.kind === "every_minutes" ? null : schedule.kind === "cron" ? (
          <Input mono className="min-w-0 flex-1" value={schedule.expr} placeholder={t("automationScreen.form.cronPlaceholder")} aria-label={t("automationScreen.form.kind.cron")} onChange={(event) => change({ expr: event.target.value })} data-automation-field="cron" />
        ) : (
          <Input type="time" step={60} className="w-auto shrink-0" value={schedule.time} aria-label={t("automationScreen.form.time")} onChange={(event) => change({ time: event.target.value })} data-automation-field="time" />
        )}
      </div>
      )}
      {schedule.kind === "weekly" ? (
        <ToggleGroup type="multiple" variant="pill" value={schedule.days} onValueChange={(days) => change({ days: days as AutomationWeekday[] })} aria-label={t("automationScreen.form.days")} data-automation-field="days">
          {WEEKDAYS.map((day) => <ToggleGroupItem key={day} variant="pill" value={day} data-automation-day={day}>{weekdayText(language, day)}</ToggleGroupItem>)}
        </ToggleGroup>
      ) : null}
    </div>
  );
}
