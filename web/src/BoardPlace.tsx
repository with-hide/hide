import { XIcon } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import type { Actions } from "./actions";
import { withActions } from "./actionOverrides";
import { agentProductName } from "./agentAdapters";
import { useEndedAt } from "./components/board-card";
import { useElapsed } from "./components/elapsed";
import { Badge } from "./components/ui/badge";
import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { useEscapeLayer } from "./components/ui/layer";
import { Textarea } from "./components/ui/textarea";
import { ToggleChip } from "./components/ui/toggle-group";
import { Hint } from "./components/ui/tooltip";
import { useInterfaceTranslation } from "./i18n/client";
import { useIssueDetail } from "./issueDetails";
import { issueFailureText } from "./issueFailure";
import { composingKey } from "./keys";
import { cn } from "./lib/utils";
import { allAgents } from "./paneAgents";
import { PaneConversation } from "./PaneConversation";
import { paneGroup } from "./boardModel";
import { checkoutOfPane, catalogWorkspaces, localDeviceId, type TodoCriterion } from "./snapshot";
import { useShellStore } from "./store";
import { criterionOf, criterionText, todoWorkspace, type Todo } from "./todos";
import { editTodo, flushTodoEdits, type TodoParts } from "./todoEdits";
import { useUiStore } from "./ui";
import { pageLooked, subscribeKeyboardOwner } from "./viewFocus";

// The one place at the task board's right (docs/ui-behavior/task-board.md):
// a to-do's parts, edited where they stand and kept as they are typed, or an
// agent's conversation in the parts a pane's own conversation has. × and Esc
// close it; on a board too narrow for both it lies over the columns.

function Place({ over, title, label, children, onClose, ...data }: { /** `쇼핑몰 · 할 일`. */ over: string; title: ReactNode; label: string; children: ReactNode; onClose: () => void } & Record<`data-${string}`, string | undefined>) {
  const { t } = useInterfaceTranslation();
  useEscapeLayer(true, onClose, false, true);
  const box = useRef<HTMLElement>(null);
  // The press that opened it gives it the keyboard, unless a part of it took it already, and gets it back when it closes.
  useEffect(() => {
    const from = document.activeElement;
    if (!box.current?.contains(from)) box.current?.focus({ preventScroll: true });
    return () => {
      const at = document.activeElement;
      if (from instanceof HTMLElement && from.isConnected && (at === null || at === document.body || !at.isConnected)) from.focus({ preventScroll: true });
    };
  }, []);
  return (
    <aside ref={box} tabIndex={-1} className="absolute inset-y-0 right-0 z-30 flex w-(--size-panel-ideal) max-w-full shrink-0 flex-col border-l border-border bg-background shadow-overlay outline-none board-wide:static board-wide:shadow-none" aria-label={label} {...data}>
      <div className="flex shrink-0 flex-col gap-xs px-lg pt-lg pb-md">
        <div className="flex min-w-0 items-center gap-sm">
          <p className="min-w-0 flex-1 truncate text-caption text-muted-foreground" data-board-place-over="true">{over}</p>
          <Hint label={t("taskBoard.close")} shortcut="Esc">
            <Button variant="ghost" size="icon-sm" className="-my-xs" aria-label={t("taskBoard.close")} onClick={onClose} data-board-place-close="true"><XIcon /></Button>
          </Hint>
        </div>
        {title}
      </div>
      {children}
    </aside>
  );
}

const TITLE = "text-headline font-semibold text-foreground";
/** What a part of the place is called, `명세` or `실행`. */
const PILL = "h-(--size-control-sm) rounded-full px-sm";
/** A word in the place that goes somewhere, underlined at rest since nothing else says it is pressed. */
const WORD = "shrink-0 text-caption text-foreground underline underline-offset-4";

/** A to-do's parts as its fields show them: what was typed and waits, over what the core keeps. */
function useParts(todo: Todo, actions: Actions) {
  const project = useMemo(() => ({ id: todoWorkspace(todo), device_id: todo.project?.device_id ?? localDeviceId(useShellStore.getState().rest) }), [todo.project?.id, todo.project?.device_id]);
  const { detail, current } = useIssueDetail(actions, project, todo.task.key, todo.task.updated_at_unix_ms);
  const edit = useUiStore((s) => s.todoEdits[todo.task.key]);
  const ready = detail?.phase === "ready";
  return {
    detail,
    edit: edit ?? null,
    title: edit?.parts.title ?? todo.task.title,
    work: edit?.parts.work ?? (ready ? (detail.work ?? "") : ""),
    body: edit?.parts.body ?? (ready ? (detail.body ?? "") : ""),
    criterion: edit?.parts.criterion ?? (ready ? (detail.criterion ?? null) : null),
    /** The kept words are here as they are now, so typing goes on from them and never over words this window has not read. */
    ready: ready && current,
  };
}

/** A field that keeps what is typed in it until the keyboard leaves, and shows what is kept otherwise. It takes no typing before it is `ready`, but for words already being typed. */
function useTyped(value: string, ready: boolean, onChange: (value: string) => void) {
  const [typed, setTyped] = useState<string | null>(null);
  return {
    value: typed ?? value,
    readOnly: !ready && typed === null,
    onBlur: () => { setTyped(null); flushTodoEdits(); },
    onChange: (event: { target: { value: string } }) => { setTyped(event.target.value); onChange(event.target.value); },
  };
}

/** A text field as tall as its words, from `rows` lines; `title` is the place's name, one line of words that wraps, whose Enter leaves it. */
function GrowingText({ rows, label, field, title = false, ...data }: { rows: number; label: string; field: ReturnType<typeof useTyped>; title?: boolean } & Record<`data-${string}`, string>) {
  const box = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    const text = box.current;
    if (!text) return;
    text.style.height = "auto";
    text.style.height = `${text.scrollHeight + text.offsetHeight - text.clientHeight}px`;
  }, [field.value]);
  const leave = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== "Enter" || composingKey(event)) return;
    event.preventDefault();
    event.currentTarget.blur();
  };
  return <Textarea ref={box} rows={rows} aria-label={label} className={cn("overflow-hidden", title ? cn(TITLE, "-mx-xs w-[calc(100%+var(--spacing-sm))] break-keep border-transparent bg-transparent px-xs py-xxs") : "rounded-md px-md py-sm")} {...(title ? { maxLength: 256, onKeyDown: leave } : {})} {...field} {...data} />;
}

/** A to-do, open or ended (T3, T4, T5). */
export function TodoPlace({ todo, actions, onClose }: { todo: Todo; actions: Actions; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const parts = useParts(todo, actions);
  const workspace = todoWorkspace(todo);
  const { key } = todo.task;
  const ended = todo.column !== "todo";
  const at = useEndedAt(todo);
  // What ended is read, and opened to edit by 고치기.
  const [editing, setEditing] = useState(false);
  const write = (change: TodoParts) => editTodo(workspace, key, change);
  const column = t(todo.column === "todo" ? "taskBoard.column.todo" : todo.column === "ended_today" ? "taskBoard.column.ended" : "taskBoard.past");
  const title = useTyped(parts.title, true, (next) => write({ title: next.replace(/[\r\n]+/g, " ") }));
  const live = useShellStore((s) => s.connection === "live");
  const refused = parts.edit?.failure ? (issueFailureText(parts.edit.failure, t) ?? t("taskBoard.notSaved")) : parts.edit && !live ? t("taskBoard.notSaved") : null;
  const setOpen = (open: boolean) => {
    flushTodoEdits();
    actions.setIssueOpen(workspace, key, open);
  };
  return (
    <Place
      over={[todo.project?.label ?? t("taskBoard.own"), ended && at ? `${column} ${at}` : column].join(" · ")}
      label={todo.task.title}
      onClose={onClose}
      data-board-place="todo"
      data-board-place-todo={key}
      title={ended && !editing ? <h2 className={cn(TITLE, "break-keep")}>{parts.title}</h2> : <GrowingText title rows={1} label={t("taskBoard.name")} field={title} data-board-part="title" />}
    >
      <div className="flex min-h-0 flex-1 flex-col gap-md overflow-y-auto px-lg pb-lg">
        {ended ? (
          <section className="flex flex-col items-start gap-sm rounded-lg bg-success/10 p-lg" data-board-ended="true">
            <p className="text-caption font-semibold text-success">{t("taskBoard.endedByMe")}</p>
            <Button variant="secondary" size="sm" onClick={() => setOpen(true)} data-board-reopen="true">{t("taskBoard.reopen")}</Button>
          </section>
        ) : null}
        {parts.detail?.phase === "failed" ? <p role="status" className="text-caption text-warning" data-board-parts-failed="true">{issueFailureText({ code: parts.detail.failure ?? "" }, t) ?? t("taskBoard.unread")}</p>
          : ended && !editing ? <SpecRead parts={parts} onEdit={() => setEditing(true)} />
          : <SpecFields parts={parts} write={write} />}
        {refused ? <p role="alert" className="text-caption text-destructive" data-board-refused={parts.edit?.failure?.code ?? "offline"}>{refused}</p> : null}
      </div>
      {ended ? null : (
        <footer className="flex shrink-0 items-center justify-end gap-sm px-lg py-lg">
          <Button variant="ghost" onClick={() => setOpen(false)} data-board-end="true">{t("taskBoard.end")}</Button>
        </footer>
      )}
    </Place>
  );
}

type Parts = ReturnType<typeof useParts>;

function useCriterionWords() {
  const { t } = useInterfaceTranslation();
  return { confirm: t("taskBoard.criterion.confirm"), merge: t("taskBoard.criterion.merge") };
}

/** 할 것, 메모 and 완료 기준, each edited in its place. */
function SpecFields({ parts, write }: { parts: Parts; write: (change: TodoParts) => void }) {
  const { t } = useInterfaceTranslation();
  const words = useCriterionWords();
  const work = useTyped(parts.work, parts.ready, (next) => write({ work: next }));
  const body = useTyped(parts.body, parts.ready, (next) => write({ body: next }));
  const criterion = useTyped(criterionText(parts.criterion, words), parts.ready, (next) => write({ criterion: criterionOf(next, words) }));
  const pick = (kind: "confirm" | "merge") => (pressed: boolean) => write({ criterion: pressed ? { kind } : { kind: "said", text: "" } });
  return (
    <>
      <section className="flex flex-col gap-md rounded-lg bg-card p-lg" aria-busy={!parts.ready} data-board-spec="fields">
        <Badge className={PILL}>{t("taskBoard.spec")}</Badge>
        <Part label={t("taskBoard.work")}><GrowingText rows={2} label={t("taskBoard.work")} field={work} data-board-part="work" /></Part>
        <Part label={t("taskBoard.memo")}><GrowingText rows={2} label={t("taskBoard.memo")} field={body} data-board-part="memo" /></Part>
        <Part label={t("taskBoard.criterion")}><Input aria-label={t("taskBoard.criterion")} maxLength={256} className="h-xxxl rounded-md px-md" {...criterion} data-board-part="criterion" /></Part>
      </section>
      <div className="flex flex-wrap gap-xs" role="group" aria-label={t("taskBoard.criterion")}>
        {(["merge", "confirm"] as const).map((kind) => <ToggleChip key={kind} variant="tint" size="default" className="font-normal" disabled={!parts.ready} pressed={parts.criterion?.kind === kind} onPressedChange={pick(kind)} data-board-criterion={kind}>{words[kind]}</ToggleChip>)}
      </div>
    </>
  );
}

function Part({ label, children }: { label: string; children: ReactNode }) {
  return <div className="flex flex-col gap-xs"><span aria-hidden="true" className="text-caption font-semibold text-foreground">{label}</span>{children}</div>;
}

/** The spec to read, `고치기` opening it to edit. */
function SpecRead({ parts, onEdit }: { parts: Pick<Parts, "work" | "body" | "ready"> & { criterion: TodoCriterion | null }; onEdit: () => void }) {
  const { t } = useInterfaceTranslation();
  const words = useCriterionWords();
  const rows = [[t("taskBoard.work"), parts.work], [t("taskBoard.memo"), parts.body], [t("taskBoard.criterion"), criterionText(parts.criterion, words)]] as const;
  return (
    <section className="flex flex-col gap-sm rounded-lg bg-card p-lg" aria-busy={!parts.ready} data-board-spec="read">
      <div className="flex items-center justify-between"><Badge className={PILL}>{t("taskBoard.spec")}</Badge><Button variant="text" size="inline" className={WORD} onClick={onEdit} data-board-edit="true">{t("taskBoard.edit")}</Button></div>
      <dl className="grid grid-cols-[max-content_minmax(0,1fr)] gap-x-lg gap-y-sm text-caption">
        {rows.map(([label, value]) => <div key={label} className="contents"><dt className="text-muted-foreground">{label}</dt><dd className="whitespace-pre-wrap break-keep text-foreground">{value}</dd></div>)}
      </dl>
    </section>
  );
}

/**
 * An agent's conversation beside its card (P2): what a pane's own
 * conversation is (`PaneConversation`), its questions and its box included.
 * What it opens that needs a Workspace goes to its pane first, and another
 * session its words name opens here in its place. A finished turn shown here
 * is read while the window is looked at, and an ask never is, so its card
 * stays in 내 차례 until it is answered.
 */
export function AgentPlace({ paneId, actions, onOpen, onClose }: { paneId: string; actions: Actions; onOpen: (paneId: string) => void; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const agent = useShellStore((s) => allAgents(s.agents, s.rest?.status?.remote).find((row) => row.pane_id === paneId) ?? null);
  const project = useShellStore((s) => {
    const place = checkoutOfPane(s.rest, paneId);
    return place ? (catalogWorkspaces(s.rest).find((row) => row.id === place.workspace)?.label ?? null) : null;
  });
  const group = useShellStore((s) => paneGroup(s.rest, paneId));
  const choice = useUiStore((s) => (s.threadLease?.paneId === paneId ? (s.threadLease.thread?.choice ?? null) : null));
  const time = useElapsed(agent?.last_prompt_at_unix_ms);
  const unread = agent?.group === "done";
  useEffect(() => {
    if (!unread) return;
    const read = () => { if (pageLooked()) actions.readSession(paneId); };
    read();
    return subscribeKeyboardOwner(read);
  }, [actions, paneId, unread, agent?.changed_at_unix_ms]);
  // Its pane closed: there is no conversation to stand beside.
  const gone = agent === null;
  useEffect(() => { if (gone) onClose(); }, [gone]);
  const beside = useMemo(() => {
    const go = () => actions.openAgent(paneId);
    return withActions(actions, {
      togglePaneConversation: go,
      openSessionBeside: (_source, target) => onOpen(target),
      openFileLink: (...press) => { go(); actions.openFileLink(...press); },
      openPageView: (...page) => { go(); return actions.openPageView(...page); },
    });
  }, [actions, paneId]);
  if (!agent) return null;
  const runs = [agentProductName(agent.agent_kind), choice?.model?.value, choice?.effort?.value, time === null ? null : t("taskBoard.for", { time })].filter(Boolean).join(" · ");
  return (
    <Place
      over={[project, group ? t(`taskLens.group.${group === "cleanup" ? "resting" : group}`) : null].filter(Boolean).join(" · ")}
      label={agent.identity_label}
      onClose={onClose}
      data-board-place="agent"
      data-board-place-agent={paneId}
      title={<>
        <h2 className={cn(TITLE, "line-clamp-2 break-keep")} title={agent.identity_label}>{agent.identity_label}</h2>
        <div className="flex min-w-0 items-center gap-sm pt-sm text-caption text-muted-foreground">
          <Badge className={cn(PILL, "border-none bg-selected text-primary")}>{t("taskBoard.run")}</Badge>
          <span className="min-w-0 flex-1 truncate" title={runs} data-board-run="true">{runs}</span>
          <Button variant="text" size="inline" className={WORD} onClick={() => actions.openAgent(paneId)} data-board-terminal="true">{t("desk.thread.toTerminal")}</Button>
        </div>
      </>}
    >
      <PaneConversation paneId={paneId} actions={beside} />
    </Place>
  );
}
