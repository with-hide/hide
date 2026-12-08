// The two ways of working as the first run's last step shows them (Doop page
// gXHqHAqJfg, frame ① TjPqkXkPHQ, operator 2026-12-09): each way's card plays
// the same work on its own screen, on one shared clock (`firstRunWays.ts`), so
// the two can be compared moment by moment. The terminal way: Claude is asked
// in its terminal, the keyboard moves to Codex's terminal for the review, and
// Codex asks back. The bot way: the post goes into Hide's room, its thread
// opens beside it, the bot hands the fix to Claude and the review to Codex,
// and the bot asks. A narrow rail of logos stands for the sidebar, so the
// work keeps the room. The pictures are drawn from the app's own marks
// (`AgentLogo`, `HideBotFace`, `MyFace`, `StatusMark`) and words, at the
// card's size; the agents, the project and the work are examples, never the
// operator's, so they read the same whether or not Claude or Codex is set up.
// Decorative: each card's title and steps say what it shows.

import { XIcon } from "lucide-react";
import type { ReactNode } from "react";
import { ANSWERED, ASKED, FADED, REVIEW_FROM, REVIEW_TO, REVIEWED, SENT, SWITCHED, TYPE_FROM, TYPE_TO, typed, wayStep, type FirstRunWay } from "../firstRunWays";
import { useInterfaceTranslation } from "../i18n/client";
import type { MessageKey } from "../i18n/catalogs";
import { cn } from "../lib/utils";
import { AgentLogo } from "./agent-logo";
import { HideBotFace, MyFace } from "./bot-mark";
import { StatusMark } from "./status-mark";

/** The two agents of the example, with the first line each one's terminal shows: product names, the same in every language. */
const CLAUDE = { id: "claude-code", label: "Claude Code", banner: "✻ Claude Code" };
const CODEX = { id: "codex", label: "Codex", banner: ">_ Codex" };
/** The example project and branch both terminals stand in. */
const PLACE = "~/my-app · main";

/**
 * The pictures' own motion: a line rising in as it arrives, the thread
 * sliding in beside the room while the room makes way, the work fading before
 * the loop starts again, a step under a card lighting, and, as the step comes
 * in, the owl, then each card. Reduced motion draws each in place.
 */
export const WAYS_CSS = `
@keyframes frw-rise { from { opacity: 0; transform: translateY(0.6em); } }
.frw-in { animation: frw-rise 0.4s cubic-bezier(0.2, 1, 0.3, 1) both; }
.frw-card { animation: frw-rise 0.45s cubic-bezier(0.2, 0.8, 0.2, 1) both; }
@keyframes frw-pop { from { opacity: 0; transform: scale(0.6); } }
.frw-owl { animation: frw-pop 0.45s cubic-bezier(0.3, 1.6, 0.5, 1) both; }
.frw-work { transition: opacity 0.4s ease-out; }
.frw-work[data-faded="true"] { opacity: 0; }
.frw-room { transition: margin-right 0.5s cubic-bezier(0.2, 0.8, 0.2, 1); }
.frw-room[data-thread="true"] { margin-right: 50%; }
.frw-thread { transform: translateX(100%); transition: transform 0.5s cubic-bezier(0.2, 0.8, 0.2, 1); }
.frw-thread[data-open="true"] { transform: none; }
.frw-step { transition: color 0.3s, background-color 0.3s; }
@media (prefers-reduced-motion: reduce) {
  .frw-in, .frw-card, .frw-owl { animation: none; }
  .frw-work, .frw-room, .frw-thread, .frw-step { transition: none; }
}
`;

/** A way's moving picture at the moment `at` of the shared loop. */
export function WayPicture({ way, at }: { way: FirstRunWay; at: number }) {
  return (
    <span className="flex h-(--size-onboarding-way-shot-h) w-full min-w-0 overflow-hidden rounded-md border border-border bg-background text-left text-micro text-foreground" aria-hidden="true" data-first-run-way-picture={way}>
      {way === "terminal" ? <Terminals at={at} /> : <BotRoom at={at} />}
    </span>
  );
}

const STEPS: Record<FirstRunWay, readonly [MessageKey, MessageKey, MessageKey]> = {
  terminal: ["firstRun.ways.terminalStep1", "firstRun.ways.terminalStep2", "firstRun.ways.terminalStep3"],
  bot: ["firstRun.ways.botStep1", "firstRun.ways.botStep2", "firstRun.ways.botStep3"],
};

/** The three steps under a card, the one its picture is on lit: the last, a question for the operator, in the turn's colour. */
export function WaySteps({ way, at }: { way: FirstRunWay; at: number }) {
  const { t } = useInterfaceTranslation();
  const lit = wayStep(at);
  return (
    <span className="grid grid-cols-3 gap-xs" data-first-run-way-steps={way} data-step={lit}>
      {STEPS[way].map((key, index) => (
        <span key={key} className={cn("frw-step flex min-w-0 flex-col gap-xs text-micro", index === lit ? "text-foreground" : "text-muted-foreground")}>
          <span className={cn("frw-step h-(--spacing-xxs) rounded-full", index !== lit ? "bg-border" : index === 2 ? "bg-warning" : "bg-primary")} />
          <span className="break-keep">{t(key)}</span>
        </span>
      ))}
    </span>
  );
}

/** The narrow rail standing for the sidebar: one mark per agent or bot, the one in front lit, the operator's turn as its dot. */
function Rail({ children }: { children: ReactNode }) {
  return <span className="flex w-(--spacing-xxxl) shrink-0 flex-col items-center gap-sm border-r border-border bg-sidebar py-sm">{children}</span>;
}

function RailMark({ front, turn, children }: { front: boolean; turn: boolean; children: ReactNode }) {
  return (
    <span className={cn("relative flex size-(--size-control) items-center justify-center rounded-sm", front && "bg-accent")}>
      {children}
      {turn ? <StatusMark mark="turn" className="frw-in absolute -top-xxs -right-xxs" /> : null}
    </span>
  );
}

/** A terminal pane: its head with the agent's logo and task, a primary line under the head of the one with the keyboard. */
function Pane({ agent, title, focused, children, className }: { agent: { id: string; label: string }; title: string; focused: boolean; children: ReactNode; className?: string }) {
  return (
    <span className={cn("flex min-w-0 flex-1 flex-col", className)}>
      <span className="relative flex h-(--size-pane-header) shrink-0 items-center gap-xs border-b border-border px-sm text-caption">
        <AgentLogo agent={agent.id} label={agent.label} size="sm" />
        <span className="truncate">{title}</span>
        <span className={cn("frw-step absolute inset-x-0 -bottom-px h-(--spacing-xxs)", focused ? "bg-primary" : "bg-transparent")} />
      </span>
      <span className="flex min-w-0 flex-col gap-xxs p-sm font-mono">{children}</span>
    </span>
  );
}

/** The words typed so far, with the caret while the prompt has the keyboard. */
function Prompt({ mark, words, caret }: { mark?: string; words: string; caret: boolean }) {
  return (
    <span className="flex min-w-0 gap-xs">
      {mark ? <span className="text-muted-foreground">{mark}</span> : null}
      <span className="min-w-0 break-keep">
        {words}
        {caret ? <span className="ml-px inline-block h-lh w-(--spacing-xs) bg-foreground align-bottom opacity-(--opacity-dimmed)" /> : null}
      </span>
    </span>
  );
}

function Terminals({ at }: { at: number }) {
  const { t } = useInterfaceTranslation();
  const onCodex = at >= SWITCHED;
  return (
    <>
      <Rail>
        <RailMark front={!onCodex} turn={false}>
          <AgentLogo agent={CLAUDE.id} label={CLAUDE.label} size="sm" />
        </RailMark>
        <RailMark front={onCodex} turn={at >= ASKED && at < FADED}>
          <AgentLogo agent={CODEX.id} label={CODEX.label} size="sm" />
        </RailMark>
      </Rail>
      <span className="frw-work flex min-w-0 flex-1" data-faded={at >= FADED}>
        <Pane agent={CLAUDE} title={t("firstRun.ways.example.task")} focused={!onCodex} className="border-r border-border">
          <span className="font-semibold text-(--terminal-yellow)">{CLAUDE.banner}</span>
          <span className="truncate text-muted-foreground">{PLACE}</span>
          <Prompt mark=">" words={typed(t("firstRun.ways.example.fix"), at, TYPE_FROM, TYPE_TO)} caret={!onCodex && at < ANSWERED} />
          {at >= ANSWERED ? (
            <>
              <span className="frw-in break-keep">● {t("firstRun.ways.example.found")}</span>
              <span className="frw-in break-keep">● {t("firstRun.ways.example.fixed")}</span>
            </>
          ) : null}
        </Pane>
        <Pane agent={CODEX} title={t("firstRun.ways.example.review")} focused={onCodex}>
          <span className="font-semibold">{CODEX.banner}</span>
          <span className="truncate text-muted-foreground">{PLACE}</span>
          <Prompt mark="›" words={typed(t("firstRun.ways.example.askReview"), at, REVIEW_FROM, REVIEW_TO)} caret={onCodex && at < REVIEWED} />
          {at >= REVIEWED ? (
            <>
              <span className="frw-in break-keep">• {t("firstRun.ways.example.checked")}</span>
              <span className="frw-in break-keep">• {t("firstRun.ways.example.fine")}</span>
            </>
          ) : null}
          {at >= ASKED ? (
            <span className="frw-in flex flex-col text-warning">
              <span className="break-keep">{t("firstRun.ways.example.question")}</span>
              <span>› 1. {t("firstRun.ways.example.yes")}</span>
              <span className="pl-sm">2. {t("firstRun.ways.example.no")}</span>
            </span>
          ) : null}
        </Pane>
      </span>
    </>
  );
}

/** A session the bot started, as a reply names it: its agent's mark and task in the session colour. */
function SessionChip({ agent, title }: { agent: { id: string; label: string }; title: string }) {
  return (
    <span className="mt-xxs inline-flex max-w-full items-center gap-xs text-(--mention-session)">
      <AgentLogo agent={agent.id} label={agent.label} size="sm" />
      <span className="truncate">{title}</span>
    </span>
  );
}

function Reply({ children }: { children: ReactNode }) {
  return (
    <span className="frw-in flex min-w-0 gap-xs">
      <HideBotFace className="size-(--size-control) rounded-md" />
      <span className="flex min-w-0 flex-col break-keep">{children}</span>
    </span>
  );
}

function BotRoom({ at }: { at: number }) {
  const { t } = useInterfaceTranslation();
  const sent = at >= SENT;
  const asked = at >= ASKED && at < FADED;
  const replies = (at >= ANSWERED ? 1 : 0) + (at >= REVIEWED ? 1 : 0);
  return (
    <>
      <Rail>
        <RailMark front turn={asked}>
          <HideBotFace className="size-(--size-icon-lg) rounded-sm" />
        </RailMark>
      </Rail>
      <span className="frw-work relative flex min-w-0 flex-1 overflow-hidden" data-faded={at >= FADED}>
        <span className="frw-room flex min-w-0 flex-1 flex-col" data-thread={sent && at < FADED}>
          <span className="flex h-(--size-pane-header) shrink-0 items-center gap-xs border-b border-border px-sm text-caption font-semibold">
            <HideBotFace />
            Hide
          </span>
          {sent ? (
            <span className="frw-in flex min-w-0 gap-xs p-sm">
              <MyFace />
              <span className="flex min-w-0 flex-col gap-xxs">
                <span className="font-semibold">{t("desk.list.me")}</span>
                <span className="break-keep">{t("firstRun.ways.example.post")}</span>
                <span className="flex items-center gap-xs text-muted-foreground">
                  <StatusMark mark={asked ? "turn" : "going"} />
                  <HideBotFace />
                  {t("desk.list.replies", { count: replies })}
                </span>
              </span>
            </span>
          ) : null}
          <span className="mx-sm mt-auto mb-sm flex h-(--size-control) shrink-0 items-center overflow-hidden rounded-md border border-border px-sm whitespace-nowrap">
            {sent ? <span className="truncate text-muted-foreground">{t("desk.composer.placeholderOf", { name: "Hide" })}</span> : <Prompt words={typed(t("firstRun.ways.example.post"), at, TYPE_FROM, TYPE_TO)} caret />}
          </span>
        </span>
        <span className="frw-thread absolute inset-y-0 right-0 flex w-1/2 flex-col border-l border-border bg-background" data-open={sent && at < FADED}>
          <span className="flex h-(--size-pane-header) shrink-0 items-center gap-xs border-b border-border px-sm text-caption font-semibold">
            <span className="flex-1 truncate">{t("desk.panel.title")}</span>
            <XIcon className="size-(--size-icon-sm) text-muted-foreground" />
          </span>
          <span className="flex min-w-0 flex-col gap-sm p-sm">
            {at >= ANSWERED ? (
              <Reply>
                {t("firstRun.ways.example.handed")}
                <SessionChip agent={CLAUDE} title={t("firstRun.ways.example.task")} />
              </Reply>
            ) : null}
            {at >= REVIEWED ? (
              <Reply>
                {t("firstRun.ways.example.reviewing")}
                <SessionChip agent={CODEX} title={t("firstRun.ways.example.review")} />
              </Reply>
            ) : null}
            {at >= ASKED ? (
              <span className="frw-in flex flex-col gap-xxs rounded-md border border-warning px-sm py-xs">
                <span className="font-semibold text-warning">{t("desk.botAsk.title")}</span>
                <span className="break-keep">{t("firstRun.ways.example.question")}</span>
                <span className="mt-xxs flex gap-xs">
                  <span className="rounded-xs bg-primary px-sm text-primary-foreground">{t("firstRun.ways.example.yes")}</span>
                  <span className="rounded-xs border border-border px-sm">{t("firstRun.ways.example.no")}</span>
                </span>
              </span>
            ) : null}
          </span>
          <span className="mx-sm mt-auto mb-sm flex h-(--size-control) shrink-0 items-center overflow-hidden rounded-md border border-border px-sm whitespace-nowrap text-muted-foreground">
            <span className="truncate">{t("desk.panel.reply")}</span>
          </span>
        </span>
      </span>
    </>
  );
}
