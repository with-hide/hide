// The phone's automation lines (PRD automations B34, D-12, B23): an automation
// that stopped for a person is its own line of 내 차례 with [다시 켜기], and a
// once automation whose run ended one of 읽을 것 (mission-104 S-5); each opens
// the automation's page (`AutomationDetail.tsx`), as does the automation mark
// in a bot thread and a notification. The phone lists no automations of its
// own (mission-131, operator decision 2026-12-06): making, editing and
// removing stay with an agent. How a schedule and a next run read is
// `automationWords.ts`, shared with the desktop.

import { quietPause } from "../autoCard";
import { ClockIcon, Loader2Icon } from "lucide-react";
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
import { pressAutomation, seeAutomationLook } from "./connection";
import { BotFace } from "./BotFace";
import { asksOf, looksOf } from "./gather";
import { DeviceTag } from "./parts";
import { noticeText, ownMark, type GroupId, type PhoneAutomation } from "./protocol";
import { automationOf, openAutomation, usePhone } from "./store";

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
    : paused ? (quietPause(paused.reason) ? pauseReasonText(paused.reason, t) : t("mobile.automations.ask", { reason: pauseReasonText(paused.reason, t) }))
      : once && next.kind === "at" ? null
        : page && next.kind === "at" ? t("mobile.automations.nextAt", { when }) : when;
  const tone = next.kind === "running" ? "working" : paused && !quietPause(paused.reason) ? "warning" : "quiet";
  return (
    <span className={cn("break-keep text-body", (once || automation.bot !== undefined) && "inline-flex flex-wrap items-center gap-xxs", LINE_TONE[tone], className)} data-phone-automation-next={next.kind} data-phone-automation-paused={paused?.reason} data-phone-automation-tone={tone} data-phone-automation-once={once ? "true" : undefined}>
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

/**
 * The automations the notice list stands in 내 차례 (`ids`, oldest pause first), each one line: its name, `<why> · 고치고` and
 * [다시 켜기], the press the tab's row sends (D-12, B23); the line opens its page. `computer` is the gathered view's: the name of the
 * computer these automations run on, drawn under each one's line.
 */
export function AutomationAskRows({ ids, computer }: { ids: readonly string[]; computer?: string }) {
  const { t } = useInterfaceTranslation();
  const automations = usePhone((s) => s.automations);
  const connected = usePhone((s) => s.connected);
  const asking = asksOf(automations ?? [], ids).flatMap((ask) => {
    const automation = automationOf(automations, ask.id);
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

/**
 * The once automations whose run ended that the notice list stands in `group` (`ids`, the one that ended first first), each one line
 * (mission-104 S-4, operator decision 2026-12-03): the finished mark, its name and how the run ended; the line looks at the run and
 * opens its page. `computer` is the gathered view's: the name of the computer these automations run on, drawn under each one's line.
 */
export function AutomationLookRows({ ids, computer, group }: { ids: readonly string[]; computer?: string; /** The group the core puts the results in, whose mark they wear. */ group: GroupId }) {
  const { t } = useInterfaceTranslation();
  const automations = usePhone((s) => s.automations);
  const looking = looksOf(automations ?? [], ids).flatMap((look) => {
    const automation = automationOf(automations, look.id);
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
        <span className="min-w-0 break-keep">
          <span className="text-muted-foreground">{t("mobile.automations.title")} </span>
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
