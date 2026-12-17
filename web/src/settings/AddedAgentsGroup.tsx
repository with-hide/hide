import { EllipsisIcon, InfoIcon, PlusIcon } from "lucide-react";
import { useEffect, useId, useState } from "react";
import type { Actions } from "../actions";
import { AgentLogo } from "../components/agent-logo";
import { EntryDropdown, type MenuEntry } from "../components/entry-menu";
import { Disclosure, Group, Note, Row, Status } from "../components/settings-rows";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "../components/ui/popover";
import { Switch } from "../components/ui/switch";
import { Toast } from "../components/ui/toast";
import { Hint } from "../components/ui/tooltip";
import { coreErrorText } from "../coreError";
import { useErrorSince } from "../errorSince";
import { useInterfaceTranslation } from "../i18n/client";
import type { AgentDefinitions, Device } from "../snapshot";
import { useShellStore } from "../store";
import { AddAgentDialog } from "./AddAgentDialog";
import { addedRows, type AddedRow } from "../addedAgents";

/**
 * Settings › Agents' 직접 추가 (mission-164), on the core's machine: each agent a definition file adds, with its picture
 * or the neutral mark, its 대화 badge once its test passed, its ⋯ (파일 열기, 다시 시험, 빼기) and its switch; a test that
 * failed says so under the row with 다시 시험, as a broken built-in agent says it with Reinstall; a file Hide left out
 * is a row of the same shape with 불러오지 않음 and why. The title's ⓘ says what an added agent does beside a built-in
 * one, and `＋ 에이전트 추가` asks Hide Bot to add one. With none, one dimmed line says how to add one. The core reads the
 * folder again as the page opens.
 */
export function AddedAgentsGroup({ device, actions }: { device: Device; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const definitions = useShellStore((s) => s.rest?.status?.agent_definitions);
  const [adding, setAdding] = useState(false);
  // The removal whose notice the operator closed or that timed out; a later 빼기 shows its own.
  const [shownRemoval, setShownRemoval] = useState<string | null>(null);
  const [actedAt, setActedAt] = useState<number | null>(null);
  // A refused 빼기, 되돌리기, 다시 시험 or switch: the core's error after the press.
  const failure = useErrorSince(actedAt, ["agent_definitions.", "kit."]);
  const act = () => setActedAt(Date.now());
  // The core publishes the field from its start; the page asks for a fresh read once as it opens, and asks a core
  // that publishes none for nothing.
  const enabled = definitions != null;
  useEffect(() => {
    if (enabled) actions.readAgentDefinitions();
  }, [actions, enabled]);
  const removed = definitions?.removed ?? null;
  // Put back, the file may be moved aside again under the same kept name, which then shows its notice again.
  useEffect(() => {
    if (removed === null) setShownRemoval(null);
  }, [removed]);
  if (!definitions) return null;
  const rows = addedRows(definitions, t);
  const setAside = definitions.set_aside ?? [];
  return (
    <>
      <Group
        title={t("agents.added.title", { count: rows.length })}
        info={<AddedInfo />}
        action={
          <Button variant="ghost" size="sm" onClick={() => setAdding(true)} data-agents-add="true">
            <PlusIcon aria-hidden="true" />
            {t("agents.added.add")}
          </Button>
        }
        empty={rows.length === 0 && setAside.length === 0 && definitions.unreadable === null ? (
          <div className="rounded-md border border-border bg-card px-md py-sm">
            <Note data-agents-added-empty="true">{t("agents.added.empty")}</Note>
          </div>
        ) : undefined}
        note={failure ? <Note tone="error" data-agents-added-error={failure.kind}>{coreErrorText(failure, t, "coreError.kit.unavailable")}</Note> : undefined}
        data-agents-added="true"
      >
        {definitions.unreadable !== null ? (
          <Row label={<Note data-agents-definitions-unreadable="true">{t("agents.added.unreadable", { reason: definitions.unreadable })}</Note>} />
        ) : null}
        {rows.map((row) => <AddedAgentRow key={row.kind === "agent" ? `agent:${row.agent.id}` : `file:${row.file}`} row={row} device={device} actions={actions} onAct={act} />)}
        {setAside.length > 0 ? (
          <Disclosure title={t("agents.added.setAside", { count: setAside.length })} data-agents-set-aside="true">
            {setAside.map((one) => (
              <Row key={one.kept} label={<span className="font-mono">{one.file}</span>} data-agents-set-aside-row={one.kept}>
                <Button variant="secondary" size="sm" onClick={() => { act(); actions.restoreAgentDefinition(one.kept); }} data-agents-restore={one.kept}>
                  {t("agents.added.restore")}
                </Button>
              </Row>
            ))}
          </Disclosure>
        ) : null}
      </Group>
      {removed && shownRemoval !== removed.kept ? <RemovedToast removed={removed} onUndo={() => { act(); actions.restoreAgentDefinition(removed.kept); }} onDone={() => setShownRemoval(removed.kept)} /> : null}
      {adding ? <AddAgentDialog actions={actions} onClose={() => setAdding(false)} /> : null}
    </>
  );
}

/**
 * The notice 빼기 leaves on the page, with 되돌리기 while it stands: the same notice Settings › Skills leaves for a
 * deleted item (`UndoToast` in `SkillsTab.tsx`), at the page's foot, leaving on its own after a while.
 */
function RemovedToast({ removed, onUndo, onDone }: { removed: NonNullable<AgentDefinitions["removed"]>; onUndo: () => void; onDone: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="pointer-events-none sticky bottom-md z-10 mt-md flex justify-end">
      <Toast
        level="info"
        timeout={10_000}
        onDismiss={onDone}
        dismissLabel={t("common.close")}
        className="w-(--size-toast-w) max-w-full"
        data-agents-removed={removed.file}
        actions={
          <Button variant="link" size="inline" onClick={onUndo} data-agents-undo={removed.kept}>
            {t("agents.added.restore")}
          </Button>
        }
      >
        {t("agents.added.removed", { name: removed.name })}
      </Toast>
    </div>
  );
}

type RowAction = "open" | "retest" | "remove";

/** One row of 직접 추가: an added agent or a file left out, its ⋯ and, for an agent Hide Bot talks to, its switch. */
function AddedAgentRow({ row, device, actions, onAct }: { row: AddedRow; device: Device; actions: Actions; onAct: () => void }) {
  const { t } = useInterfaceTranslation();
  const agent = row.kind === "agent" ? row.agent : null;
  const name = agent ? agent.name : row.kind === "left_out" ? row.file : "";
  const path = agent ? agent.path : row.kind === "left_out" ? row.path : null;
  const file = agent ? agent.file : row.kind === "left_out" ? row.file : null;
  const state = row.kind === "agent" ? row.state : null;
  // An agent Hide Bot talks to can be tested again; a file Hide could not read has nothing to test.
  const items: MenuEntry<RowAction>[] = [
    ...(path ? [{ id: "open" as const, label: t("agents.added.openFile"), unavailable: null }] : []),
    ...(agent?.talk ? [{ id: "retest" as const, label: t("agents.added.retest"), unavailable: agent.talk.cause === "bot_off" ? t("agents.added.cause.bot_off") : null }] : []),
    ...(file ? [{ id: "remove" as const, label: t("agents.added.remove"), unavailable: null, destructive: true, separated: true }] : []),
  ];
  const select = (id: RowAction) => {
    if (id === "open" && path) return actions.openAgentFile(path);
    onAct();
    if (id === "retest" && agent) return actions.testAddedAgent(agent.id);
    if (id === "remove" && file) return actions.removeAgentDefinition(file);
  };
  const key = agent ? `agent:${agent.id}` : `file:${file}`;
  return (
    <Row
      controlsEnd
      label={
        <span className="flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xs">
          <span className="flex min-w-0 items-center gap-sm">
            {agent ? <AgentLogo agent={agent.id} label={agent.name} /> : <AgentLogo agent={`file:${name}`} label={name} />}
            <span className={agent ? "min-w-0 truncate font-semibold" : "min-w-0 truncate font-mono"}>{name}</span>
          </span>
          {state?.kind === "talk" ? (
            <Hint label={t("agents.added.talkHint")}>
              <Badge variant="outline" tabIndex={0} data-agent-added-talk={agent!.id}>{t("agents.added.talk")}</Badge>
            </Hint>
          ) : null}
          {state?.kind === "testing" ? <span className="text-body text-muted-foreground" data-agent-added-testing={agent!.id}>{t("agents.added.testing")}</span> : null}
        </span>
      }
      detail={
        state?.kind === "failed" ? (
          <div className="flex flex-col gap-xs">
            <div className="flex flex-wrap items-center gap-x-sm gap-y-xs">
              <Status tone="warn" data-agent-added-failed={agent!.id}>{t("agents.added.failed")}</Status>
              {state.retest ? (
                <Button variant="secondary" size="sm" onClick={() => select("retest")} data-agent-added-retest={agent!.id}>
                  {t("agents.added.retest")}
                </Button>
              ) : null}
            </div>
            {state.reason ? <Note>{state.reason}</Note> : null}
          </div>
        ) : row.kind === "left_out" ? (
          <div className="flex flex-col gap-xs">
            <Status tone="muted">{t("agents.added.leftOut")}</Status>
            <Note>{row.reason}</Note>
          </div>
        ) : null
      }
      data-agent-added-row={`${key}:${state?.kind ?? "left_out"}`}
    >
      {items.length > 0 ? (
        <EntryDropdown
          label={t("agents.added.menuAria", { agent: name })}
          hint={t("agents.added.menuAria", { agent: name })}
          items={items}
          onSelect={select}
          trigger={
            <Button variant="ghost" size="icon-sm" data-agent-added-more={key}>
              <EllipsisIcon aria-hidden="true" />
            </Button>
          }
          data-agent-added-menu={key}
        />
      ) : null}
      {agent?.talk ? (
        <Switch
          checked={agent.on}
          disabled={device.kit?.busy === true}
          onCheckedChange={(checked) => {
            onAct();
            actions.setKitAgent(device.id, agent.id, checked);
          }}
          aria-label={agent.name}
          data-agent-added-switch={`${agent.id}:${agent.on ? "on" : "off"}`}
        />
      ) : <span className="w-(--size-control)" aria-hidden="true" />}
    </Row>
  );
}

/** The comparison the ⓘ opens, one section each, every line a mark and its words (✓ in the success colour, – muted). */
type InfoLine = "botTalk" | "worker" | "guidance" | "letters" | "conductor" | "phone" | "subagents";
const INFO: { id: "work" | "hide" | "more"; lines: { id: InfoLine; added: boolean }[] }[] = [
  { id: "work", lines: [{ id: "botTalk", added: true }, { id: "worker", added: false }] },
  { id: "hide", lines: [{ id: "guidance", added: false }, { id: "letters", added: false }] },
  { id: "more", lines: [{ id: "conductor", added: false }, { id: "phone", added: false }, { id: "subagents", added: false }] },
];

function Mark({ yes }: { yes: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <span className={`text-center font-mono ${yes ? "text-success" : "text-muted-foreground"}`}>
      <span aria-hidden="true">{yes ? "✓" : "–"}</span>
      <span className="sr-only">{t(yes ? "agents.feature.supported" : "agents.feature.unsupported")}</span>
    </span>
  );
}

/**
 * The ⓘ beside 직접 추가: a popover built as the 일부 기능 chip's (`PartialChip`), what a built-in agent and an added one
 * each do, in three sections with the two columns 기본 and 직접 추가. Radix owns the keyboard: Escape closes it and
 * focus returns to the button.
 */
function AddedInfo() {
  const { t } = useInterfaceTranslation();
  const headingId = useId();
  return (
    <Popover>
      <Hint label={t("agents.added.info.aria")}>
        <PopoverTrigger asChild>
          <Button variant="ghost" size="icon-xs" aria-label={t("agents.added.info.aria")} data-agents-added-info="true">
            <InfoIcon aria-hidden="true" />
          </Button>
        </PopoverTrigger>
      </Hint>
      <PopoverContent align="start" data-agents-added-info-popover="true">
        <p className="font-semibold text-foreground">{t("agents.added.info.title")}</p>
        <p className="mt-xxs break-keep text-muted-foreground">{t("agents.added.info.lead")}</p>
        {/* One grid for every section, so the two columns of marks line up from the first section to the last. */}
        <div className="mt-sm grid grid-cols-[minmax(0,1fr)_auto_auto] items-baseline gap-x-lg gap-y-xs">
          {INFO.map((section, index) => (
            <section key={section.id} aria-labelledby={`${headingId}-${section.id}`} className="contents" data-agents-info-section={section.id}>
              <h3 id={`${headingId}-${section.id}`} className={`text-caption font-semibold text-foreground ${index > 0 ? "pt-sm" : ""}`}>{t(`agents.added.info.${section.id}`)}</h3>
              {index === 0 ? (
                <>
                  <span className="text-center text-caption text-muted-foreground">{t("agents.added.info.builtin")}</span>
                  <span className="text-center text-caption text-muted-foreground">{t("agents.added.info.added")}</span>
                </>
              ) : <><span /><span /></>}
              {section.lines.map((line) => (
                <div key={line.id} className="contents" data-agents-info-line={`${line.id}:${line.added ? "yes" : "no"}`}>
                  <span className="min-w-0 break-keep text-foreground">{t(`agents.added.info.${line.id}`)}</span>
                  <Mark yes />
                  <Mark yes={line.added} />
                </div>
              ))}
            </section>
          ))}
        </div>
        <p className="mt-sm break-keep text-caption text-muted-foreground">{t("agents.added.info.foot")}</p>
      </PopoverContent>
    </Popover>
  );
}
