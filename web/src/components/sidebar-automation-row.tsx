import { useMemo } from "react";
import type { Actions } from "../actions";
import { deviceScope } from "../agentScope";
import { LookLine } from "../automationMarks";
import { isOnce, pauseReasonText } from "../automationWords";
import { AgentRowMark } from "../AgentRowMark";
import { useShallow } from "zustand/react/shallow";
import { frontDeviceId, tileDevices } from "../devices";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import { AutomationMark } from "./automation-mark";
import { automationAsks, frontLooks, pressOwnAsk, type AutomationAsk, type AutomationLook } from "../ownAsks";
import type { Digit } from "../shortcuts";
import { Keycap } from "./ui/keycap";
import { machineName } from "../screenMachine";
import type { SnapshotRest } from "../snapshot";
import { useShellStore } from "../store";
import { DeviceChip } from "./device-chip";
import { Elapsed } from "./elapsed";
import { FoldLane } from "./sidebar-agent-row";
import { SessionRowBody } from "./session-row";
import { StatusMark } from "./status-mark";
import { Button } from "./ui/button";
import { Hint } from "./ui/tooltip";

/** The automations `deviceId`'s scope names as its own Needs You items (PRD automations D-12, B23). */
export function useAutomationAsks(deviceId: string | null | undefined): AutomationAsk[] {
  const ids = useShellStore((s) => (deviceId ? deviceScope(s.rest, deviceId)?.automation_asks : undefined));
  const section = useShellStore((s) => s.automations);
  return useMemo(() => (deviceId && ids ? automationAsks(section, ids, deviceId) : []), [section, ids, deviceId]);
}

/** The automations the front device's tile counts (`tileDevices`), its own first, which the sidebar's Needs You lists. */
export function useFrontAutomationAsks(frontId: string): AutomationAsk[] {
  const devices = useShellStore(useShallow((s) => tileDevices(s.rest, frontId)));
  const section = useShellStore((s) => s.automations);
  return useMemo(() => devices.flatMap((device) => automationAsks(section, device.agent_scope.automation_asks ?? [], device.id)), [devices, section]);
}

/** The once automations' results to read the front device's tile counts (mission-104 S-4), as `useFrontAutomationAsks` lists the asks. */
export function useFrontAutomationLooks(frontId: string): AutomationLook[] {
  const rest = useShellStore((s) => s.rest);
  const section = useShellStore((s) => s.automations);
  return useMemo(() => frontLooks(rest, section, frontId), [rest, section, frontId]);
}

/** `useAutomationAsks` read once from a snapshot, for a count drawn outside a render's subscription. */
export function deviceAutomationAsks(rest: SnapshotRest | null, section: Parameters<typeof automationAsks>[0], deviceId: string): AutomationAsk[] {
  return automationAsks(section, deviceScope(rest, deviceId)?.automation_asks ?? [], deviceId);
}

/** `로그인 만료 · 고치고`, which [다시 켜기] follows. */
export function AutomationAskLine({ ask, className }: { ask: AutomationAsk; className?: string }) {
  const { t } = useInterfaceTranslation();
  const line = t("automationScreen.ask.line", { reason: pauseReasonText(ask.reason, t) });
  return <span className={cn("min-w-0 truncate text-caption text-warning", className)} title={line} data-automation-ask-line={ask.reason}>{line}</span>;
}

/** [다시 켜기] (B23): the line goes, and the next scheduled run runs. */
export function AutomationAskChoices({ ask, actions, className }: { ask: AutomationAsk; actions: Actions; className?: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <span className={cn("flex min-w-0 flex-wrap items-center gap-xs", className)} data-automation-ask-choices={ask.automation.id}>
      <Button size="sm" variant="secondary" onClick={() => actions.automation("resume", ask.automation.id)} data-automation-ask-resume={ask.automation.id}>
        {t("automationScreen.resume")}
      </Button>
    </span>
  );
}

/** The run's answer, one quoted muted line under it (S-4); none while the core carries no answer. */
export function AutomationLookAnswer({ look, className }: { look: AutomationLook; className?: string }) {
  const answer = look.run?.answer?.trim();
  if (!answer) return null;
  return <span className={cn("min-w-0 truncate text-caption text-muted-foreground", className)} title={answer} data-automation-look-answer="true">{`"${answer}"`}</span>;
}


/** The name of the machine that runs it while another is in front, for its row's chip. */
function useRowDevice(deviceId: string): string | null {
  const { t } = useInterfaceTranslation();
  return useShellStore((s) => (deviceId === frontDeviceId(s.rest) ? null : machineName(s.rest?.navigator?.devices, deviceId, t)));
}

/**
 * An automation stopped for a person to fix, its own Needs You row (PRD
 * automations D-12, B23): `<이름>` with the Needs You mark, `<이유> ·
 * 고치고` and [다시 켜기] under it; the row opens the automation's detail. It
 * reads as a mission's own row beside it does (`SidebarMissionRow`), the
 * automation's mark in the logo's place. The 프로젝트 list's Needs You and the
 * 태스크 list's 내 차례 both draw it.
 */
/** `motionKey` names the row for a list that slides its rows (`ListMotion`). */
export function SidebarAutomationRow({ ask, inset, actions, motionKey, number = null, ...data }: { ask: AutomationAsk; inset: string; actions: Actions; motionKey?: string; /** The digit an ⌥ hold shows on it (`numbering.ts`). */ number?: Digit | null } & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  const device = useRowDevice(ask.device_id);
  const reason = pauseReasonText(ask.reason, t);
  const name = [ask.automation.name, device, t("automationScreen.title"), reason].filter(Boolean).join(", ");
  return (
    <li data-motion-key={motionKey} data-automation-ask={ask.automation.id} data-automation-ask-reason={ask.reason} className="group/row relative flex items-start gap-xs rounded-sm pr-xs text-body hover:bg-accent" style={{ paddingLeft: inset }}>
      <Hint label={name} reveals>
        <Button
          variant="text"
          size="inline"
          aria-label={name}
          data-automation-ask-open={ask.automation.id}
          {...data}
          className="absolute inset-0 rounded-sm focus-visible:ring-inset"
          onClick={() => pressOwnAsk(actions, { kind: "automation", ask })}
        />
      </Hint>
      <SessionRowBody
        markClassName="pointer-events-none"
        mark={<>
          <StatusMark mark="turn" />
          <AutomationMark kind={isOnce(ask.automation) ? "once" : "repeat"} />
        </>}
        head={<>
          <span aria-hidden="true" className="pointer-events-none min-w-0 flex-1 truncate text-foreground">{ask.automation.name}</span>
          <Elapsed since={ask.since_unix_ms} aria-hidden="true" className="pointer-events-none shrink-0 font-mono text-caption text-muted-foreground" data-automation-ask-elapsed="true" />
          <FoldLane />
        </>}
        detail={<span aria-hidden="true" className="pointer-events-none flex min-w-0 flex-1"><AutomationAskLine ask={ask} /></span>}
        foot={device ? <DeviceChip label={device} className="pointer-events-none max-w-2/5" /> : null}
      >
        <AutomationAskChoices ask={ask} actions={actions} className="relative z-10 mt-xs" />
      </SessionRowBody>
      {number !== null ? <Keycap number={number} /> : null}
    </li>
  );
}

/**
 * A once automation whose run ended, its own row to read (mission-104 S-4,
 * operator decision 2026-12-03): `<이름>` with the finished mark and the clock in
 * the logo's place, the run's answer quoted as its result, and `자동화 · 한 번 · ✓ 끝남 · 4분`
 * where a session's project stands (mission-132 ②); the row opens that run in the automation screen, which puts it away.
 * The 프로젝트 list's Done and the 태스크 list's 읽을 것 both draw it.
 * With `rest` it is an automation's run looked at after it came to 읽을 것,
 * in the 태스크 list's 쉬는 중: the finished mark dimmed as a read row's, the clock or
 * the repeat arrow as the automation runs, its line in a resting row's grey,
 * and its time since the run ended.
 */
export function SidebarAutomationLookRow({ look, rest = false, inset, actions, motionKey, number = null, ...data }: { look: AutomationLook; rest?: boolean; inset: string; actions: Actions; motionKey?: string; /** The digit an ⌥ hold shows on it (`numbering.ts`). */ number?: Digit | null } & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  const device = useRowDevice(look.device_id);
  const once = isOnce(look.automation);
  const kind = t(once ? "automationScreen.look.kind" : "automationScreen.look.kindRepeat");
  const name = [look.automation.name, device, kind].filter(Boolean).join(", ");
  const item = rest ? { "data-automation-rest": look.automation.id } : { "data-automation-look": look.automation.id };
  return (
    <li {...item} data-motion-key={motionKey} data-automation-look-run={look.run?.number} className="group/row relative flex items-start gap-xs rounded-sm pr-xs text-body hover:bg-accent" style={{ paddingLeft: inset }}>
      <Hint label={name} reveals>
        <Button
          variant="text"
          size="inline"
          aria-label={name}
          data-automation-look-open={look.automation.id}
          {...data}
          className="absolute inset-0 rounded-sm focus-visible:ring-inset"
          onClick={() => pressOwnAsk(actions, { kind: rest ? "automation_rest" : "automation_look", ask: look })}
        />
      </Hint>
      <SessionRowBody
        markClassName="pointer-events-none"
        mark={<>
          <StatusMark mark="done" read={rest} />
          <AgentRowMark kind={look.automation.agent.kind} automation={once ? "once" : "repeat"} />
        </>}
        head={<>
          <span aria-hidden="true" className="pointer-events-none min-w-0 flex-1 truncate text-foreground">{look.automation.name}</span>
          {look.since_unix_ms > 0 ? <Elapsed since={look.since_unix_ms} aria-hidden="true" className="pointer-events-none shrink-0 font-mono text-caption text-muted-foreground" data-automation-look-elapsed="true" /> : null}
          <FoldLane />
        </>}
        // The run's answer is its result; what ran and how it ended stand where a session's project does.
        detail={look.run?.answer?.trim() ? <span aria-hidden="true" className="pointer-events-none flex min-w-0 flex-1"><AutomationLookAnswer look={look} /></span> : null}
        foot={<>
          <span aria-hidden="true" className="pointer-events-none flex min-w-0 shrink"><LookLine run={look.run} once={once} quiet={rest} /></span>
          {device ? <DeviceChip label={device} className="pointer-events-none max-w-2/5" /> : null}
        </>}
      />
      {number !== null ? <Keycap number={number} /> : null}
    </li>
  );
}

