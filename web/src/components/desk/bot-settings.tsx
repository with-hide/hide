import { MinusIcon, PlusIcon } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { BOT_ANIMALS, BOT_ANIMAL_SRC, BOT_COLORS, BOT_COLOR_CLASS, botLook, type BotAnimal, type BotColor } from "../../bots";
import { keptProfile, type DeskSelection } from "../../desk";
import { composingKey } from "../../keys";
import { TALK_LIMIT_MAX, type BotDraft } from "../../deskBots";
import { useInterfaceTranslation } from "../../i18n/client";
import { botConnections } from "../../externalTools";
import { useShellStore } from "../../store";
import { cn } from "../../lib/utils";
import type { DeskAgent, DeskAgentId, DeskBot } from "../../snapshot";
import { BotFace } from "../bot-mark";
import { Note } from "../settings-rows";
import { AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "../ui/alert-dialog";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { Select, SelectContent, SelectItem, SelectSeparator, SelectTrigger, SelectValue } from "../ui/select";
import { Switch } from "../ui/switch";
import { Textarea } from "../ui/textarea";
import { ToggleGroup, ToggleGroupItem } from "../ui/toggle-group";
import { DeskAgentBar } from "./desk-composer";
import { GlanceCrumb } from "./glance-panel";

/** A bot's name, in characters (`DESK_BOT_NAME_CHARS`). */
export const BOT_NAME_CHARS = 24;
/** The Select's value for no working project; a project's id is never empty. */
const NO_PROJECT = "none";

/**
 * The bot settings (PRD Hide Bot 2 D-09, B4, B6, B8, B9, B29; drawings ⑤ and ⑪), standing at the room's right where
 * 개요, a thread or a session does, under `‹ 개요`, which goes back (Escape does not): the name with its count, the face
 * (the animal and tile colour picked, a picture, or the ones the name gives), its role (`역할`) and how it answers
 * (`답변 스타일`), the agent and model a new post takes, the project the bot works in (`일하는 프로젝트`: where it starts and
 * what its threads belong to) and the Memory switch, then `봇 지우기…` (dimmed with its reason for the default bot) and
 * the one primary action. A refusal is said under the fields; they stay until the core takes the save. Drawn from
 * props: the caller owns the core calls (`BotSettingsPanel`).
 */
export function BotSettings({ bot, rename = false, draft, agents, projects, busy, error, onLoadModels, onDraft, onPhoto, onSave, onDelete, onBack, back }: {
  /** The bot whose settings these are; null makes a new one. */
  bot: DeskBot | null;
  /** `이름 바꾸기`: the name field takes the keyboard with its words selected. */
  rename?: boolean;
  draft: BotDraft;
  agents: readonly DeskAgent[];
  onLoadModels?: Parameters<typeof DeskAgentBar>[0]["onLoadModels"];
  /** The registered projects of this machine, a bot's working project among them, each with its folder. */
  projects: readonly { id: string; name: string; path: string }[];
  busy: boolean;
  /** The refusal's words, or null. */
  error: string | null;
  /** The fields a press or a key changed. */
  onDraft: (part: Partial<BotDraft>) => void;
  onPhoto: () => void;
  onSave: () => void;
  onDelete: () => void;
  /** `‹`: the panel's tab under the settings stands again, and what was not saved is let go; absent in a window, which has its own title and ✕. */
  onBack?: () => void;
  /** What `‹` goes back to: the panel's tab under the settings (mission-168), 개요 unless said. */
  back?: string;
}) {
  const { t } = useInterfaceTranslation();
  const name = useRef<HTMLInputElement>(null);
  // The count's label, one per open settings, so a new bot's window over a room's settings names its own.
  const talkLabel = useId();
  // A new bot starts from its name, and `이름 바꾸기` with its name selected; `⚙` takes no keyboard of its own.
  useEffect(() => {
    if (bot && !rename) return;
    const frame = requestAnimationFrame(() => (rename ? name.current?.select() : name.current?.focus()));
    return () => cancelAnimationFrame(frame);
  }, [bot === null, rename]);
  const look = draft.look ?? botLook(draft.name.trim() || bot?.name || "");
  const photo = draft.photo.kind === "new" ? { url: draft.photo.url } : draft.photo.kind === "keep" && bot?.photo && draft.look === (bot.look_picked ? bot.look : null) ? { stored: bot.photo } : null;
  const isDefault = bot?.default ?? false;
  const gone = bot?.project?.gone ? bot.project : null;
  // What keeps Memory from working, said while the switch is on: one condition for the note's words and its tone.
  // Off for every project in Settings › Hide AI, a bot's own switch turns nothing on: it is held off and says where.
  const memoryOffForAll = useShellStore((state) => state.rest?.status?.background_ai?.memory === false);
  const memoryProblem = !memoryOffForAll && draft.memory ? (bot?.memory_problem ?? null) : null;
  // Only a folder that is not its own is something else to say: with no room or no reading of the bots' file it could not be set up.
  const memoryNote = memoryProblem === "desk_bot_memory_not_own" ? "desk_bot_memory_not_own" : "desk_bot_memory_failed";
  const chars = [...draft.name].length;
  const selection: DeskSelection = { agent: draft.agent, model: draft.model, effort: draft.effort, profile: draft.profile };
  const usage = useShellStore((s) => s.usage);
  const pickLook = (part: { animal?: BotAnimal; color?: BotColor }) => onDraft({ look: { ...look, ...part }, photo: draft.photo.kind === "keep" && !bot?.photo ? draft.photo : { kind: "none" } });
  const title = bot ? t("deskBots.menu.settings") : t("deskBots.settings.createTitle");
  return (
    <section className={cn("flex min-h-0 min-w-0 flex-1 flex-col text-body", onBack && "bg-background")} aria-label={title} data-bot-settings={bot ? "edit" : "create"}>
      {onBack ? <GlanceCrumb title={title} back={back} onBack={onBack} /> : null}
      <div className="flex min-h-0 flex-1 flex-col gap-md overflow-y-auto px-md py-md">
          <section className="flex flex-col gap-sm" aria-label={t("deskBots.settings.nameFace")}>
            <span className="text-caption font-medium text-subtle-foreground">{t("deskBots.settings.nameFace")}</span>
            <div className="flex items-center gap-sm">
              {isDefault ? <BotFace bot={{ default: true, name: draft.name, look: null, photo: null }} size="large" />
                : photo && "url" in photo ? <img src={photo.url} alt="" aria-hidden="true" data-bot-face="photo" className="size-(--size-bot-face-large) shrink-0 rounded-lg object-cover" />
                : <BotFace bot={{ default: false, name: draft.name, look, photo: photo?.stored ?? null }} size="large" />}
              <Input ref={name} aria-label={t("deskBots.settings.name")} placeholder={t("deskBots.settings.name")} value={draft.name} maxLength={BOT_NAME_CHARS * 2} onChange={(event) => onDraft({ name: event.target.value })}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && !composingKey(event) && !busy) { event.preventDefault(); onSave(); }
                }}
                data-bot-settings-name="true" className="flex-1" />
              <span className={cn("shrink-0 text-caption tabular-nums", chars > BOT_NAME_CHARS ? "text-destructive" : "text-muted-foreground")} data-bot-settings-count={chars}>{t("deskBots.settings.count", { count: chars, max: BOT_NAME_CHARS })}</span>
            </div>
            {isDefault ? null : (
              <>
                <div className="flex flex-wrap items-center justify-between gap-sm">
                  <ToggleGroup type="single" variant="swatch" aria-label={t("deskBots.settings.animal")} value={photo ? "" : look.animal} onValueChange={(value) => (value ? pickLook({ animal: value as BotAnimal }) : undefined)} data-bot-settings-animals="true">
                    {BOT_ANIMALS.map((animal) => (
                      <ToggleGroupItem key={animal} value={animal} variant="swatch" size="swatch" aria-label={t(`deskBots.animal.${animal}`)} data-bot-settings-animal={animal}>
                        <span aria-hidden="true" className={cn("flex size-(--size-control) overflow-hidden rounded-md", BOT_COLOR_CLASS[look.color])}>
                          <img src={BOT_ANIMAL_SRC[animal]} alt="" draggable={false} className="size-full select-none" />
                        </span>
                      </ToggleGroupItem>
                    ))}
                  </ToggleGroup>
                  <span className="flex items-center gap-sm">
                    <Button variant="text" size="inline" className="text-caption" onClick={onPhoto} data-bot-settings-photo="true">{t("deskBots.settings.photo")}</Button>
                    {draft.look !== null || photo ? <Button variant="text" size="inline" className="text-caption" onClick={() => onDraft({ look: null, photo: { kind: "none" } })} data-bot-settings-from-name="true">{t("deskBots.settings.fromName")}</Button> : null}
                  </span>
                </div>
                <ToggleGroup type="single" variant="swatch" aria-label={t("deskBots.settings.color")} value={photo ? "" : look.color} onValueChange={(value) => (value ? pickLook({ color: value as BotColor }) : undefined)} data-bot-settings-colors="true">
                  {BOT_COLORS.map((color) => (
                    <ToggleGroupItem key={color} value={color} variant="swatch" size="swatch" aria-label={t(`deskBots.color.${color}`)} data-bot-settings-color={color} className="rounded-full">
                      <span aria-hidden="true" className={cn("block size-(--size-icon-lg) rounded-full", BOT_COLOR_CLASS[color])} />
                    </ToggleGroupItem>
                  ))}
                </ToggleGroup>
              </>
            )}
          </section>
          {/* 역할 is the words every new thread of it is told, which other bots and the `@` menu read too (PRD bot-to-bot-talk 3). */}
          <section className="flex flex-col gap-xs">
            <span className="text-caption font-medium text-subtle-foreground">{t("botTalk.settings.role")}</span>
            <Textarea aria-label={t("botTalk.settings.role")} placeholder={t("botTalk.settings.rolePlaceholder")} value={draft.words} onChange={(event) => onDraft({ words: event.target.value })} rows={3} data-bot-settings-words="true" />
            <Note>{t("botTalk.settings.roleHint")}</Note>
          </section>
          {draft.answerStyle !== null ? <AnswerStyle value={draft.answerStyle} onChange={(answerStyle) => onDraft({ answerStyle })} /> : null}
          <section className="flex flex-col gap-xs">
            <span className="text-caption font-medium text-subtle-foreground">{t("deskBots.settings.agent")}</span>
            <div className="flex h-(--size-form-control) items-center rounded-sm border border-border px-xs" data-bot-settings-agent="true">
              <DeskAgentBar agents={agents} onLoadModels={onLoadModels} selection={selection} usage={usage}
                onAgent={(agent: DeskAgentId, profile: string) => onDraft(agent === draft.agent ? { profile: keptProfile(profile) } : { agent, profile: keptProfile(profile), model: null, effort: null })}
                onModel={(model) => onDraft({ model })}
                onEffort={(effort) => onDraft({ effort })} />
            </div>
            <Note>{t("deskBots.settings.agentNote")}</Note>
          </section>
          <section className="flex flex-col gap-xs">
            <span className="text-caption font-medium text-subtle-foreground">{t("deskBots.settings.project")}</span>
            <Select value={draft.project ?? NO_PROJECT} onValueChange={(value) => onDraft({ project: value === NO_PROJECT ? null : value })}>
              <SelectTrigger aria-label={t("deskBots.settings.project")} data-bot-settings-project="true" className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value={NO_PROJECT}>{t("deskBots.settings.projectNone")}</SelectItem>
                <SelectSeparator />
                {projects.map((project) => (
                  <SelectItem key={project.id} value={project.id}>
                    <span className="shrink-0">{project.name}</span>
                    <span className="min-w-0 truncate text-caption text-muted-foreground">{project.path}</span>
                  </SelectItem>
                ))}
                {gone && draft.project === gone.id ? <SelectItem value={gone.id} disabled>{gone.name}</SelectItem> : null}
              </SelectContent>
            </Select>
            {gone && draft.project === gone.id ? <Note tone="warn" data-bot-settings-project-gone="true">{t("deskBots.settings.projectGone")}</Note> : <Note>{t("deskBots.settings.projectNote")}</Note>}
          </section>
          {draft.talkLimit !== null ? (
            <section className="flex flex-col gap-xs" data-bot-settings-talk={draft.talkLimit}>
              <span className="text-caption font-medium text-subtle-foreground" id={talkLabel}>{t("botTalk.settings.talk")}</span>
              <span className="flex items-center gap-sm">
                <TalkCount label={talkLabel} value={draft.talkLimit} onChange={(talkLimit) => onDraft({ talkLimit })} />
                <span className="text-body text-foreground">{t("botTalk.settings.talkUnit")}</span>
              </span>
              <Note>{t("botTalk.settings.talkHint")}</Note>
            </section>
          ) : null}
          <section className="flex items-start justify-between gap-md">
            <span className="flex min-w-0 flex-col gap-xxs">
              <span className="text-body text-foreground">{t("deskBots.settings.memory")}</span>
              {memoryProblem ? <Note tone="warn" data-bot-settings-memory-problem={memoryProblem}>{t(`deskBots.settings.memory.${memoryNote}`)}</Note> : <Note>{t(memoryOffForAll ? "hideAi.memoryOff" : "deskBots.settings.memoryNote")}</Note>}
            </span>
            <Switch checked={draft.memory && !memoryOffForAll} disabled={memoryOffForAll} onCheckedChange={(memory) => onDraft({ memory })} aria-label={t("deskBots.settings.memory")} data-bot-settings-memory="true" />
          </section>
          {error ? <Note tone="error" data-bot-settings-error="true">{error}</Note> : null}
      </div>
      <div className={cn("flex shrink-0 items-center gap-sm border-t border-border px-md py-sm", bot ? "justify-between" : "justify-end")}>
          {bot ? (
            isDefault
              ? <span className="text-caption text-muted-foreground opacity-(--opacity-disabled)" data-bot-settings-delete="unavailable">{t("deskBots.menu.defaultKept")}</span>
              : <Button variant="text" size="inline" className="text-destructive" onClick={onDelete} data-bot-settings-delete="true">{t("deskBots.settings.delete")}</Button>
          ) : null}
          <Button disabled={busy} onClick={onSave} data-bot-settings-save="true">{busy ? t("deskBots.settings.saving") : bot ? t("deskBots.settings.save") : t("deskBots.settings.create")}</Button>
      </div>
    </section>
  );
}

/**
 * `답변 스타일` (mission-181 decisions 1, 25): the box holds the operator's own words alone, which are added to the
 * default every bot answers by; the default reads over the box under `기본 스타일 보기`, the same sentences the bot is told
 * (`contracts/bot-answer-style.json`). Other bots never read it.
 */
function AnswerStyle({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  return (
    <section className="flex flex-col gap-xs" data-bot-settings-style="true">
      <span className="flex items-baseline justify-between gap-sm text-caption">
        <span className="font-medium text-subtle-foreground">{t("deskBots.settings.style")}</span>
        <Button variant="text" size="inline" aria-expanded={open} onClick={() => setOpen(!open)} data-bot-settings-style-toggle="true">{t(open ? "deskBots.settings.styleFold" : "deskBots.settings.styleShow")}</Button>
      </span>
      {open ? <p className="border-l-(length:--size-selected-edge) border-border pl-sm text-body whitespace-pre-line break-keep text-muted-foreground" data-bot-settings-style-default="true">{t("deskBots.settings.styleDefault")}</p> : null}
      <Textarea aria-label={t("deskBots.settings.style")} placeholder={t("deskBots.settings.stylePlaceholder")} value={value} onChange={(event) => onChange(event.target.value)} rows={2} data-bot-settings-style-words="true" />
      <Note>{t("deskBots.settings.styleHint")}</Note>
    </section>
  );
}

/** `[− N +]`: how many times bots may call each other, 0 to `TALK_LIMIT_MAX`, a step a press (PRD bot-to-bot-talk 3, frame 6). */
function TalkCount({ label, value, onChange }: { label: string; value: number; onChange: (value: number) => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <span role="group" aria-labelledby={label} className="inline-flex h-(--size-form-control) items-center rounded-sm border border-border">
      <Button variant="ghost" size="icon-sm" aria-label={t("botTalk.settings.less")} disabled={value <= 0} onClick={() => onChange(value - 1)} data-bot-settings-talk-less="true"><MinusIcon /></Button>
      <span className="min-w-(--size-control) text-center text-body font-semibold tabular-nums" aria-live="polite" data-bot-settings-talk-value={value}>{value}</span>
      <Button variant="ghost" size="icon-sm" aria-label={t("botTalk.settings.more")} disabled={value >= TALK_LIMIT_MAX} onClick={() => onChange(value + 1)} data-bot-settings-talk-more="true"><PlusIcon /></Button>
    </span>
  );
}

/**
 * Deleting a bot asks once (B28, drawing ⑤): its threads' count and its memory are gone and that cannot be undone;
 * the sessions it started and that still run keep running as the operator's own, said when there are any.
 */
export function BotDeleteDialog({ bot, busy, error, onConfirm, onClose }: { bot: DeskBot | null; busy: boolean; error: string | null; onConfirm: () => void; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  // The automations that write to it stop, each until another bot is chosen (PRD bot-automation D-14).
  const automations = useShellStore((s) => (bot ? (s.automations?.items ?? []).filter((automation) => automation.bot?.id === bot.id).length : 0));
  // Its outside connections end with it (PRD external-connections B29); the sentence ends as the others do.
  const connections = useShellStore((s) => (bot ? botConnections(s.access, bot.id).connections.length : 0));
  return (
    <AlertDialog open={bot !== null} onOpenChange={(next) => (next ? undefined : onClose())}>
      {bot ? (
        <AlertDialogContent data-bot-delete={bot.id}>
          <AlertDialogHeader>
            <AlertDialogTitle className="flex items-center gap-sm"><BotFace bot={bot} size="tile" />{t("deskBots.delete.title", { name: bot.name })}</AlertDialogTitle>
            <AlertDialogDescription className="break-keep">
              {t("deskBots.delete.body", { count: bot.threads })}
              {bot.running > 0 ? <> {t("deskBots.delete.running", { count: bot.running })}</> : null}
              {automations > 0 ? <> {t("deskBots.delete.automations", { count: automations })}</> : null}
              {connections > 0 ? <> <span data-bot-delete-connections={connections}>{t("externalTools.overview.deleteBot", { count: connections })}</span></> : null}
            </AlertDialogDescription>
          </AlertDialogHeader>
          {error ? <Note tone="error" data-bot-delete-error="true">{error}</Note> : null}
          <AlertDialogFooter>
            <AlertDialogCancel>{t("deskBots.delete.cancel")}</AlertDialogCancel>
            <AlertDialogAction variant="destructive" disabled={busy} onClick={(event) => {
              // The window stays until the core answers, so a refusal is said here.
              event.preventDefault();
              onConfirm();
            }} data-bot-delete-confirm="true">{t("deskBots.delete.confirm")}</AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      ) : null}
    </AlertDialog>
  );
}
