import { useMemo, type ReactNode } from "react";
import type { BotFields } from "./automationDraft";
import { BotFace } from "./components/bot-mark";
import { DeskAgentBar } from "./components/desk/desk-composer";
import { Badge } from "./components/ui/badge";
import { Button } from "./components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "./components/ui/select";
import { deskChoiceLabel } from "./threadChoice";
import { botsOf } from "./deskBots";
import { keptProfile, type DeskSelection } from "./desk";
import { useShellStore } from "./store";
import { useInterfaceTranslation } from "./i18n/client";
import { cn } from "./lib/utils";
import type { DeskAgent, DeskBot, DeskSection, Workspace } from "./snapshot";

// A bot automation's fields (PRD bot-automation B1, B2, D-04, D-15): the bot
// whose room each time writes to, the agent, model and effort its posts take
// (the bot's own unless changed here, with the bot's setting named beside
// it and `봇 설정대로` to go back to it), and the project its posts go to
// (the bot's default project unless one is picked). A value taken from the
// bot is drawn muted. The core checks them again when the form is sent
// (`checked_bot`).

const BOT_PROJECT = "__bot";

/** `Claude · Opus 5.5`: an agent and its model as Hide Bot's lists name them; the model left out while it is the agent's default. */
export function deskAgentText(agents: readonly DeskAgent[], agent: string | null, model: string | null, profile: string | null): string | null {
  const found = agents.find((one) => one.id === agent);
  if (!found) return null;
  const chosen = deskChoiceLabel([found], "models", model, profile);
  return chosen ? `${found.label} · ${chosen}` : found.label;
}

/** The agent a bot's posts take of its own: its own pick, else the room's. */
function ownPick(desk: DeskSection, bot: DeskBot): DeskSelection {
  return bot.agent ? { agent: bot.agent, model: bot.model, effort: bot.effort, profile: bot.profile ?? null } : desk.selection;
}

export function BotRunnerFields({ desk, bot, fixed = false, folders, change, field, onLoadModels }: {
  desk: DeskSection;
  onLoadModels?: Parameters<typeof DeskAgentBar>[0]["onLoadModels"];
  bot: BotFields;
  /** The bot is fixed (a bot's own new-automation dialog), drawn by the form as 실행할 것, so no bot is picked here. */
  fixed?: boolean;
  /** This machine's projects a post may go to. */
  folders: readonly Workspace[];
  change: (bot: BotFields) => void;
  /** A refusal's line under its field. */
  field: (name: "bot" | "agent" | "project") => ReactNode;
}) {
  const { t } = useInterfaceTranslation();
  const bots = botsOf(desk);
  const chosen = bots.find((one) => one.id === bot.id) ?? null;
  const own = chosen ? ownPick(desk, chosen) : desk.selection;
  const selection = bot.pick ?? own;
  const ownText = deskAgentText(desk.agents, own.agent, own.model, own.profile ?? null);
  const usage = useShellStore((s) => s.usage);
  const project = useMemo(() => (bot.project === null ? null : folders.find((one) => one.path === bot.project) ?? null), [bot.project, folders]);
  return (
    <>
      <div className={cn("grid min-w-0 items-start gap-sm", fixed ? "grid-cols-[max-content]" : "grid-cols-[minmax(0,1fr)_max-content]")}>
        {fixed ? null : <div className="flex min-w-0 flex-col gap-xs">
          <span className="text-caption text-muted-foreground">{t("automationScreen.form.bot")}</span>
          <Select value={bot.id ?? ""} onValueChange={(id) => change({ id, pick: null, project: null })}>
            <SelectTrigger aria-label={t("automationScreen.form.bot")} className="w-full min-w-0" data-automation-field="bot">
              <SelectValue placeholder={t("automationScreen.form.botPick")} />
            </SelectTrigger>
            <SelectContent>
              {bots.map((one) => (
                <SelectItem key={one.id} value={one.id}>
                  <span className="flex min-w-0 items-center gap-xs"><BotFace bot={one} size="line" /><span className="truncate">{one.name}</span></span>
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          {field("bot")}
        </div>}
        <div className="flex min-w-0 flex-col gap-xs">
          <span className="flex items-center gap-xs text-caption text-muted-foreground">
            {t("automationScreen.form.botAgent")}
            <Badge variant="secondary">{t("automationScreen.form.botAgentFree")}</Badge>
          </span>
          <div className="flex h-(--size-control) min-w-0 items-center rounded-sm border border-input bg-background px-xxs [&>[data-desk-agent-bar]]:w-full [&>[data-desk-agent-bar]]:justify-start data-[automation-bot-own=true]:[&_button]:text-muted-foreground" data-automation-field="bot-agent" data-automation-bot-own={bot.pick ? undefined : "true"}>
            {chosen ? (
              <DeskAgentBar
                agents={desk.agents}
                onLoadModels={onLoadModels}
                selection={selection}
                usage={usage}
                onAgent={(agent, profile) => change({ ...bot, pick: agent === selection.agent ? { agent, model: selection.model, effort: selection.effort, profile: keptProfile(profile) } : { agent, model: null, effort: null, profile: keptProfile(profile) } })}
                onModel={(model) => selection.agent && change({ ...bot, pick: { agent: selection.agent, model, effort: selection.effort, profile: selection.profile ?? null } })}
                onEffort={(effort) => selection.agent && change({ ...bot, pick: { agent: selection.agent, model: selection.model, effort, profile: selection.profile ?? null } })}
              />
            ) : null}
          </div>
          {field("agent")}
        </div>
      </div>
      {chosen && ownText ? (
        <p className="text-caption text-muted-foreground" data-automation-bot-note="true">
          {bot.pick ? (
            <>
              {t("automationScreen.form.botOwnIs", { agent: ownText })}{" "}
              <Button type="button" variant="link" size="inline" className="text-caption" onClick={() => change({ ...bot, pick: null })} data-automation-bot-own-back="true">
                {t("automationScreen.form.botOwnBack")}
              </Button>
              {" · "}
              {t("automationScreen.form.botOwnNote")}
            </>
          ) : (
            t("automationScreen.form.botAgentOwn", { agent: ownText })
          )}
        </p>
      ) : null}
      <div className="flex min-w-0 flex-col gap-xs">
        <span className="text-caption text-muted-foreground">{t("automationScreen.form.project")}</span>
        <Select value={bot.project ?? BOT_PROJECT} onValueChange={(value) => change({ ...bot, project: value === BOT_PROJECT ? null : value })}>
          <SelectTrigger aria-label={t("automationScreen.form.project")} className={cn("w-full min-w-0", bot.project === null && "text-muted-foreground")} data-automation-field="project"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem value={BOT_PROJECT}>
              {chosen?.project && !chosen.project.gone ? t("automationScreen.form.projectBot", { name: chosen.project.name }) : t("automationScreen.form.projectNone")}
            </SelectItem>
            {bot.project !== null && !project ? <SelectItem value={bot.project}>{bot.project}</SelectItem> : null}
            {folders.map((workspace) => <SelectItem key={workspace.id} value={workspace.path} description={workspace.path}>{workspace.label}</SelectItem>)}
          </SelectContent>
        </Select>
        {field("project")}
      </div>
    </>
  );
}
