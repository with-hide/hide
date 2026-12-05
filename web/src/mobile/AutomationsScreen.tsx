// The phone's automations screen (PRD automations B34, B35, D-20), opened from
// the first line of the 에이전트 tab (mission-131), whose back returns there: every
// automation this computer's core runs, each a two-line row (Doop 15) with its
// unseen dot and name, then its schedule and next run; only a row that stopped
// for a person carries [다시 켜기], and a row opens its page, where running,
// pausing and the runs are. Making, editing and
// removing stay with an agent, so the tab has no button for them. An
// automation that stopped for a person is also its own line of the agent
// list's 내 차례 (D-12, B23), drawn here too, and so is a once automation whose
// run ended (mission-104 S-5). A once automation reads its date with the clock
// mark, and the done ones come after the rest. How a schedule and a next run
// read is `automationWords.ts`, shared with the desktop.

import { ClockIcon, Loader2Icon } from "lucide-react";
import { doneLast } from "../automationGroups";
import { LookLine } from "../automationMarks";
import { isOnce, nextRun, nextRunText, pauseReasonText, scheduleText, scheduleWithDate } from "../automationWords";
import { AutomationMark } from "../components/automation-mark";
import { SessionRowBody } from "../components/session-row";
import { StatusMark } from "../components/status-mark";
import { Button } from "../components/ui/button";
import { RowOverlayButton } from "../components/ui/row-button";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { goBack, pressAutomation, seeAutomationLook } from "./connection";
import { ConnectionLine } from "./OfflineText";
import { BotFace } from "./BotFace";
import { DeviceTag } from "./parts";
import { noticeText, ownMark, type GroupId, type PhoneAutomation } from "./protocol";
import { PageHead, TwoLineRow } from "./layout";
import { automationOf, openAutomation, setTab, usePhone } from "./store";

export function AutomationsScreen() {
  const { t } = useInterfaceTranslation();
  const automations = usePhone((s) => s.automations);
  const omitted = usePhone((s) => s.automationsOmitted);
  const connected = usePhone((s) => s.connected);
  const unreachable = usePhone((s) => s.unreachable);
  const unreadable = usePhone((s) => s.automationsUnreadable);
  const macName = usePhone((s) => s.macName);
  // The last list stays, dimmed, under the unreachable line, as on the other tabs (B35).
  const dim = unreachable && !connected;
  return (
    <main className="flex min-h-full flex-col" data-phone-automations="true">
      <PageHead back={{ label: t("mobile.tab.agents"), onClick: () => goBack(() => setTab("agents")), tag: "agents" }} title={t("mobile.automations.title")} line={automations && automations.length > 0 ? t("mobile.automations.summary", { name: macName || t("mobile.mac"), count: automations.length }) : null} />
      <ConnectionLine dim={dim} waiting={automations === null && !unreadable} />
      <div className={cn("flex-1", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim}>
        {unreadable ? <p role="status" className="break-keep px-xl py-sm text-body text-warning wrap-anywhere" data-phone-automations-unreadable="true">{t("mobile.automations.unreadable")}</p> : null}
        {automations && automations.length === 0 ? (
          <div className="flex flex-col gap-xs px-xl py-xxl text-center" data-phone-automations-state="empty">
            <p className="text-title text-muted-foreground">{t("mobile.automations.empty")}</p>
            <p className="text-body text-subtle-foreground">{t("mobile.automations.byAgent")}</p>
          </div>
        ) : automations ? (
          <ul className="mx-xl">
            {doneLast(automations).map((automation) => (
              <li key={automation.id}>
                <Row automation={automation} connected={connected} />
              </li>
            ))}
          </ul>
        ) : null}
        {omitted > 0 ? (
          <p className="px-xl py-md text-body text-muted-foreground" data-phone-automations-omitted={omitted}>{t("mobile.automations.omitted", { count: omitted })}</p>
        ) : null}
      </div>
    </main>
  );
}

/**
 * One automation (B34, Doop 15): its unseen dot ahead of the name, then its schedule and what comes next in the state's colour; a
 * paused one is dimmed, and only one that stopped for a person to fix carries [다시 켜기]. Running it now and pausing it are on its
 * page.
 */
function Row({ automation, connected }: { automation: PhoneAutomation; connected: boolean }) {
  const { t } = useInterfaceTranslation();
  const asks = automation.paused !== null && automation.paused !== undefined && automation.paused.reason !== "operator";
  return (
    <div className="relative" data-phone-automation={automation.id} data-phone-automation-state={automation.running ? "running" : automation.paused ? "paused" : automation.done ? "done" : "on"}>
      <RowOverlayButton aria-label={t("mobile.automations.open", { name: automation.name })} hover={false} className="active:bg-accent" onClick={() => openAutomation(automation.id)} />
      <div className="pointer-events-none relative flex min-h-(--size-touch-target) items-center gap-sm py-md">
        <span className={cn("flex min-w-0 flex-1", automation.paused && !asks && "opacity-(--opacity-dimmed)")}>
          <TwoLineRow
            lead={automation.unseen > 0 ? <span role="img" aria-label={t("mobile.automations.unseen")} className="size-(--size-status-mark) shrink-0 rounded-full bg-primary" data-phone-automation-unseen={automation.unseen} /> : null}
            head={<span className="min-w-0 break-keep text-title font-medium text-foreground wrap-anywhere">{automation.name}</span>}
            line={<ScheduleLine automation={automation} />}
          />
        </span>
        {asks ? <ResumeButton automation={automation} connected={connected} /> : null}
      </div>
      <RowNotice id={automation.id} />
    </div>
  );
}

/** The schedule line's colour by what it says: a run going, a stop a person must fix, or the plain schedule. */
const LINE_TONE = { working: "text-status-working", warning: "text-warning", quiet: "text-muted-foreground" } as const;

/**
 * The schedule as it reads and what comes next, the whole line in the state's colour (B3, B25, Doop 15): `· 도는 중` while a run
 * goes, `· <why> · 고치고` for what a person fixes, `· 멈춤` for the operator's own pause, else when it runs next in the
 * computer's zone, which the page says as `다음 <when>` (`page`). A once automation leads with the clock and its own date,
 * `◷ 12-02(수) 09:00 · 한 번`, which already says when it runs; once done it says `· 끝남` (mission-104 S-5).
 */
export function ScheduleLine({ automation, page = false, className }: { automation: PhoneAutomation; page?: boolean; className?: string }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const zone = usePhone((s) => s.automationsZone);
  const next = nextRun(automation);
  const paused = automation.paused;
  const when = nextRunText(automation, Date.now(), zone, language, t);
  const once = automation.schedule.kind === "once";
  const after = next.kind === "running" ? when
    : paused ? (paused.reason === "operator" ? pauseReasonText(paused.reason, t) : t("mobile.automations.ask", { reason: pauseReasonText(paused.reason, t) }))
      : once && next.kind === "at" ? null
        : page && next.kind === "at" ? t("mobile.automations.nextAt", { when }) : when;
  const tone = next.kind === "running" ? "working" : paused && paused.reason !== "operator" ? "warning" : "quiet";
  return (
    <span className={cn("break-keep text-body wrap-anywhere", (once || automation.bot !== undefined) && "inline-flex flex-wrap items-center gap-xxs", LINE_TONE[tone], className)} data-phone-automation-next={next.kind} data-phone-automation-paused={paused?.reason} data-phone-automation-tone={tone} data-phone-automation-once={once ? "true" : undefined}>
      {automation.bot !== undefined ? <AutomationBot bot={automation.bot} /> : null}
      {once ? <ClockIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-automation-once" /> : null}
      <span>
        {once ? scheduleWithDate(automation.schedule, language, t) : scheduleText(automation.schedule, language, t)}
        {after === null ? null : <>{" · "}{after}</>}
      </span>
    </span>
  );
}

/**
 * The bot a bot automation writes to, leading its schedule line (PRD bot-automation B20): the bot's face and name as the
 * phone's bot tab draws it; while the phone lists no bot of that id (a bot deleted, or its list not come yet), none.
 */
function AutomationBot({ bot }: { bot: string }) {
  const listed = usePhone((s) => s.bots?.bots.find((one) => one.id === bot) ?? null);
  if (!listed) return null;
  return (
    <span className="inline-flex min-w-0 items-center gap-xxs text-foreground" data-phone-automation-bot={bot}>
      <BotFace bot={listed} size="line" />
      <span className="min-w-0 truncate">{listed.name}</span>
      <span aria-hidden="true" className="text-muted-foreground">·</span>
    </span>
  );
}

/** Why a press on this row did not reach the computer, one line under it. */
function RowNotice({ id }: { id: string }) {
  const { t } = useInterfaceTranslation();
  const notice = usePhone((s) => (s.automationNotice?.id === id ? s.automationNotice.notice : null));
  if (!notice) return null;
  return <p role="alert" className="relative pb-md text-body text-warning" data-phone-automation-notice="true">{noticeText(t, notice)}</p>;
}

/** The automations the core counts as the operator's turn, oldest pause first, each one line of 내 차례: its name, `<why> · 고치고` and [다시 켜기], the press the tab's row sends (D-12, B23); the line opens its page. */
/** `computer` is the gathered view's: the name of the computer these automations run on, drawn under each one's line. */
export function AutomationAskRows({ computer }: { computer?: string } = {}) {
  const { t } = useInterfaceTranslation();
  const automations = usePhone((s) => s.automations);
  const asks = usePhone((s) => s.automationAsks);
  const connected = usePhone((s) => s.connected);
  const asking = asks.flatMap((id) => {
    const automation = automationOf(automations, id);
    return automation?.paused ? [{ automation, paused: automation.paused }] : [];
  });
  if (asking.length === 0) return null;
  return (
    <ul data-phone-automation-asks={asking.length}>
      {asking.map(({ automation, paused }) => (
        <li key={automation.id} className="relative" data-phone-automation-ask={automation.id}>
          <RowOverlayButton aria-label={t("mobile.automations.open", { name: automation.name })} hover={false} className="active:bg-accent" onClick={() => openAutomation(automation.id)} />
          {/* One line of 내 차례 on the desktop's row (`SidebarAutomationAskRow`): the turn mark and the automation's mark, the name,
              then `자동화 <why> · 고치고`, the computer's letters, and [다시 켜기] at the right. */}
          <div className="pointer-events-none relative flex items-start gap-sm">
            <AutomationAskBody name={automation.name} once={isOnce(automation)} reason={paused.reason} computer={computer} />
            <span className="my-xxs flex shrink-0"><ResumeButton automation={automation} connected={connected} /></span>
          </div>
          <RowNotice id={automation.id} />
        </li>
      ))}
    </ul>
  );
}

/** The once automations whose run ended, the one that ended first first, each one line of 읽을 것 (mission-104 S-4, operator decision 2026-12-03): the finished mark, its name and how the run ended; the line looks at the run and opens its page. */
/** `computer` is the gathered view's: the name of the computer these automations run on, drawn under each one's line. */
export function AutomationLookRows({ computer, group = "done" }: { computer?: string; /** The group the core puts the results in, whose mark they wear. */ group?: GroupId } = {}) {
  const { t } = useInterfaceTranslation();
  const automations = usePhone((s) => s.automations);
  const looks = usePhone((s) => s.automationLooks);
  const looking = looks.flatMap((id) => {
    const automation = automationOf(automations, id);
    return automation ? [automation] : [];
  });
  if (looking.length === 0) return null;
  return (
    <ul data-phone-automation-looks={looking.length}>
      {looking.map((automation) => (
        <li key={automation.id} className="relative" data-phone-automation-look={automation.id}>
          <RowOverlayButton aria-label={t("mobile.automations.open", { name: automation.name })} hover={false} className="active:bg-accent" onClick={() => { if (automation.look_run !== undefined) seeAutomationLook(automation.id, automation.look_run); openAutomation(automation.id); }} />
          <div className="pointer-events-none relative flex">
            <AutomationLookBody name={automation.name} group={group} automation={automation} computer={computer} />
          </div>
        </li>
      ))}
    </ul>
  );
}

/** A once automation's line as the phone draws it: the shared `LookLine` of the run that waits to be opened (S-5). */
export function PhoneLookLine({ automation }: { automation: Pick<PhoneAutomation, "look_run" | "records"> }) {
  const run = automation.records.find((record) => record.kind === "run" && record.number === automation.look_run);
  return <LookLine run={run?.kind === "run" ? run : null} size="body" className="inline-flex" />;
}

/**
 * An automation that stopped for a person, on the desktop's row part (`SessionRowBody`, as `SidebarAutomationAskRow`): the turn
 * mark and the automation's mark, its name, `자동화 <why> · 고치고` on line two, and the computer's letters on line three while the
 * list mixes computers; the gathered view draws other computers' with it.
 */
export function AutomationAskBody({ name, once, reason, computer }: { name: string; once: boolean; reason: NonNullable<PhoneAutomation["paused"]>["reason"]; computer?: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <SessionRowBody
      size="phone"
      mark={<><StatusMark mark="turn" /><AutomationMark kind={once ? "once" : "repeat"} /></>}
      head={<span className="min-w-0 flex-1 truncate text-title font-medium text-foreground">{name}</span>}
      detail={
        <span className="min-w-0 break-keep wrap-anywhere">
          <span className="text-muted-foreground">{t("mobile.tab.automations")} </span>
          {/* `<why> · 고치고` wraps as one piece, so 고치고 never stands alone on a line. */}
          <span className="inline-block text-warning" data-phone-automation-ask-line={reason}>{t("mobile.automations.ask", { reason: pauseReasonText(reason, t) })}</span>
        </span>
      }
      foot={computer ? <DeviceTag label={computer} computer /> : null}
    />
  );
}

/**
 * A once automation whose run ended, on the desktop's row part (as `SidebarAutomationLookRow`): the group's mark and the clock,
 * its name, and how the run ended where a session's project stands, after the computer's letters.
 */
export function AutomationLookBody({ name, group, automation, computer }: { name: string; group: GroupId; automation: Pick<PhoneAutomation, "look_run" | "records">; computer?: string }) {
  return (
    <SessionRowBody
      size="phone"
      mark={<><StatusMark mark={ownMark(group)} /><AutomationMark kind="once" /></>}
      head={<span className="min-w-0 flex-1 truncate text-title font-medium text-foreground">{name}</span>}
      foot={<>
        {computer ? <DeviceTag label={computer} computer /> : null}
        <span className="flex min-w-0 shrink"><PhoneLookLine automation={automation} /></span>
      </>}
    />
  );
}

/** [▶ 다시 켜기] in words, as the desktop's screen draws it, so it is not read as [지금 실행] (B25). */
function ResumeButton({ automation, connected }: { automation: PhoneAutomation; connected: boolean }) {
  const { t } = useInterfaceTranslation();
  const pending = usePhone((s) => s.automationPending);
  const waiting = pending?.id === automation.id && pending.action === "resume";
  return (
    <Button
      variant="secondary"
      className="pointer-events-auto min-h-(--size-touch-target) shrink-0 text-body"
      disabled={!connected || pending !== null}
      data-phone-automation-press="resume"
      onClick={() => pressAutomation(automation.id, "resume")}
    >
      {waiting ? <Loader2Icon aria-hidden="true" className="size-(--size-icon) animate-spin" /> : null}
      {t("mobile.automations.resume")}
    </Button>
  );
}
