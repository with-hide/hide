import { XIcon } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import type { Actions } from "./actions";
import { withActions } from "./actionOverrides";
import { agentProductName } from "./agentAdapters";
import { HandOverChoices, HandOverFoot, PlaceFoot, useHandOver, useStartFailure } from "./BoardHandOver";
import { WordMark } from "./components/agent-chip";
import { useEndedAt } from "./components/board-card";
import { useElapsed } from "./components/elapsed";
import { Badge } from "./components/ui/badge";
import { Button } from "./components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuTrigger } from "./components/ui/dropdown-menu";
import { Input } from "./components/ui/input";
import { useEscapeLayer } from "./components/ui/layer";
import { Textarea } from "./components/ui/textarea";
import { ToggleChip } from "./components/ui/toggle-group";
import { Hint } from "./components/ui/tooltip";
import { useInterfaceTranslation } from "./i18n/client";
import { withParticle } from "./i18n/particle";
import { useIssueDetail } from "./issueDetails";
import { issueFailureText } from "./issueFailure";
import { useErrorSince } from "./errorSince";
import { composingKey } from "./keys";
import { cn } from "./lib/utils";
import { allAgents } from "./paneAgents";
import { PaneConversation } from "./PaneConversation";
import { paneGroup } from "./boardModel";
import { checkoutOfPane, catalogWorkspaces, localDeviceId, type TodoCriterion, type TodoWhy, type Workspace } from "./snapshot";
import { useShellStore } from "./store";
import { criterionOf, criterionText, NO_PROJECT, todoWorkspace, type Todo } from "./todos";
import { editTodo, flushTodoEdits, takeTodoEdit, type TodoParts } from "./todoEdits";
import { useUiStore, type BoardOpen } from "./ui";
import { pageLooked, subscribeKeyboardOwner } from "./viewFocus";

// The one place at the task board's right (docs/ui-behavior/task-board.md):
// a to-do's parts, edited where they stand and kept as they are typed, its
// hand over to an agent, or that agent's conversation in the parts a pane's
// own conversation has. × and Esc close it; on a board too narrow for both it
// lies over the columns.

function Place({ over, title, label, children, onClose, onEscape = onClose, ...data }: { /** `쇼핑몰 · 할 일`. */ over: ReactNode; title: ReactNode; label: string; children: ReactNode; onClose: () => void; /** What Esc does where it is not closing. */ onEscape?: () => void } & Record<`data-${string}`, string | undefined>) {
  const { t } = useInterfaceTranslation();
  useEscapeLayer(true, onEscape, false, true);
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
          <div className="flex min-w-0 flex-1 items-center truncate text-caption text-muted-foreground" data-board-place-over="true">{over}</div>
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
    /** The criterion is the line its agent wrote, which the operator had left blank. */
    byAgent: !edit?.parts.criterion && ready && detail.criterion_by_agent === true,
    /** The kept words are here as they are now, so typing goes on from them and never over words this window has not read. */
    ready: ready && current,
  };
}

/**
 * A field that keeps what is typed in it until the keyboard leaves, and shows what is kept otherwise. It takes no typing before it is `ready`, but for words already being typed.
 * Words of it no longer `waits` to be kept: once the kept ones change to others, a command wrote them, and they are shown with the keyboard still here, so typing goes on from them and not over them.
 */
function useTyped(value: string, waits: boolean, ready: boolean, onChange: (value: string) => void) {
  const [typed, setTyped] = useState<string | null>(null);
  const [kept, setKept] = useState(value);
  if (ready && !waits && value !== kept) {
    setKept(value);
    // The store trims the ends of what this window sent, which is no change.
    if (typed !== null && typed.trim() !== value.trim()) setTyped(null);
  }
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

/** A to-do by what it is now: its hand over, its agent's conversation, or its own parts. */
export function TodoPlace({ todo, open, projects, ownMachine, actions, onOpen, onClose }: {
  todo: Todo;
  open: Extract<BoardOpen, { kind: "todo" }>;
  /** The projects it can go to, `ownMachine` adding 내 일. */
  projects: readonly Workspace[];
  ownMachine: boolean;
  actions: Actions;
  onOpen: (next: BoardOpen) => void;
  onClose: () => void;
}) {
  const at = todo.task.pane_id;
  const menu = (asking: boolean) => <ProjectMenu asking={asking} todo={todo} projects={projects} own={ownMachine} actions={actions} open={open} onOpen={onOpen} />;
  const place = { todo, actions, onClose, menu: menu(false) };
  const handed = open.hand !== undefined && at !== undefined && todo.column !== "todo";
  useEffect(() => { if (handed) onOpen({ ...open, hand: undefined }); }, [handed]);
  // The choices stand until an agent has it, so a start that fails on the way is pressed again with them.
  const choosing = todo.column === "todo" || (at === undefined && todo.task.why?.kind === "starting");
  if (open.hand && choosing) return <HandOverPlace {...place} pick={menu(true)} onCancel={() => (open.hand === "drop" ? onClose() : onOpen({ ...open, hand: undefined }))} />;
  if (at && (todo.column === "turn" || todo.column === "working")) return <AgentPlace key={at} paneId={at} todo={todo} actions={actions} onOpen={(paneId) => onOpen({ kind: "agent", paneId })} onClose={onClose} />;
  return <PartsPlace {...place} onHandOver={() => { flushTodoEdits(); onOpen({ ...open, hand: "place" }); }} />;
}

/** The project's name at the head of the place, which is the menu that gives the to-do another while nobody works on it. `asking`, it stands where 시작 waits for one. */
function ProjectMenu({ asking, todo, projects, own, actions, open, onOpen }: { asking: boolean; todo: Todo; projects: readonly Workspace[]; own: boolean; actions: Actions; open: Extract<BoardOpen, { kind: "todo" }>; onOpen: (next: BoardOpen) => void }) {
  const { t } = useInterfaceTranslation();
  const here = todo.project?.label ?? t("taskBoard.own");
  if (todo.column !== "todo" || projects.length + (own ? 1 : 0) < 2) return <span className="min-w-0 truncate">{here}</span>;
  const move = (to: string) => {
    if (to === todoWorkspace(todo)) return;
    // What waits to be kept goes with the move, which gives the to-do another key.
    const request = crypto.randomUUID();
    if (actions.updateLocalIssue(request, open.workspaceId, open.key, takeTodoEdit(open.key), to)) onOpen({ ...open, moving: { request, to } });
  };
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="text" size="inline" className={cn("min-w-0 max-w-full gap-xxs text-caption", asking ? "text-warning hover:text-warning" : "text-muted-foreground")} aria-label={`${t("taskBoard.addTo")}: ${here}`} data-board-project={todoWorkspace(todo)}><span className="min-w-0 truncate">{asking ? t("taskBoard.pickProject") : here}</span><WordMark /></Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start">
        <DropdownMenuRadioGroup value={todoWorkspace(todo)} onValueChange={move}>
          {own ? <DropdownMenuRadioItem value={NO_PROJECT}>{t("taskBoard.own")}</DropdownMenuRadioItem> : null}
          {projects.map((project) => <DropdownMenuRadioItem key={project.id} value={project.id}>{project.label}</DropdownMenuRadioItem>)}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** What follows the project's name over the title. */
const Then = ({ children }: { children: ReactNode }) => <span className="shrink-0 whitespace-pre"> · {children}</span>;

type PlaceOf = { todo: Todo; actions: Actions; onClose: () => void; menu: ReactNode };

/** A to-do's own parts, open or ended (T3, T4, T5). */
function PartsPlace({ todo, actions, onClose, menu, onHandOver }: PlaceOf & { onHandOver: () => void }) {
  const { t } = useInterfaceTranslation();
  const parts = useParts(todo, actions);
  const workspace = todoWorkspace(todo);
  const { key, pane_id: pane, why } = todo.task;
  const ended = todo.column === "ended_today" || todo.column === "past";
  const at = useEndedAt(todo);
  // What ended is read, and opened to edit by 고치기.
  const [editing, setEditing] = useState(false);
  const write = (change: TodoParts) => editTodo(workspace, key, change);
  const column = t(ended ? (todo.column === "past" ? "taskBoard.past" : "taskBoard.column.ended") : todo.column === "working" ? "taskLens.group.working" : "taskBoard.column.todo");
  // Reading how it ended reads its agent's last turn, which says the same.
  useReadTurn(ended ? (pane ?? null) : null, actions);
  const setOpen = (open: boolean) => {
    flushTodoEdits();
    actions.setIssueOpen(workspace, key, open);
  };
  return (
    <Place
      over={<>{menu}<Then>{ended && at ? `${column} ${at}` : column}</Then></>}
      label={todo.task.title}
      onClose={onClose}
      data-board-place="todo"
      data-board-place-todo={key}
      title={ended && !editing ? <h2 className={cn(TITLE, "break-keep")}>{parts.title}</h2> : <TodoTitle todo={todo} />}
    >
      <div className="flex min-h-0 flex-1 flex-col gap-md overflow-y-auto px-lg pb-lg">
        {ended ? <Ended why={why} onReopen={() => setOpen(true)} /> : <Stopped why={why} />}
        <Spec parts={parts} write={write} editing={!ended || editing} onEdit={ended ? setEditing : undefined} />
      </div>
      {why?.kind === "starting" ? <RunFoot todo={todo} actions={actions} /> : ended || todo.column !== "todo" ? null : (
        <PlaceFoot>
          <Button variant="ghost" onClick={() => setOpen(false)} data-board-end="true">{t("taskBoard.end")}</Button>
          <Button onClick={onHandOver} data-board-hand="true">{t("taskBoard.handOver")}</Button>
        </PlaceFoot>
      )}
    </Place>
  );
}

/** The title, edited where it stands as every part is. */
function TodoTitle({ todo }: { todo: Todo }) {
  const { t } = useInterfaceTranslation();
  const { key } = todo.task;
  const typed = useUiStore((s) => s.todoEdits[key]?.parts.title);
  const field = useTyped(typed ?? todo.task.title, typed !== undefined, true, (next) => editTodo(todoWorkspace(todo), key, { title: next.replace(/[\r\n]+/g, " ") }));
  return <GrowingText title rows={1} label={t("taskBoard.name")} field={field} data-board-part="title" />;
}

/** Who ended it and what they saw, with the way back. */
function Ended({ why, onReopen }: { why: TodoWhy | undefined; onReopen: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const by = why?.kind === "ended" ? why.by : null;
  const text = why?.kind === "ended" ? why.text : undefined;
  const subject = (name: string) => withParticle(name, "subject", i18n.language);
  const who = by?.kind === "merge" ? t("taskBoard.endedByMerge", { pr: text ?? "" })
    : by?.kind === "agent" ? t("taskBoard.endedByAgent", { agent: subject(agentProductName(by.agent)) })
    : by?.kind === "bot" ? t("taskBoard.endedByAgent", { agent: subject(by.name) })
    : t("taskBoard.endedByMe");
  return (
    <section className="flex flex-col items-start gap-sm rounded-lg bg-success/10 p-lg" data-board-ended={by?.kind ?? "operator"}>
      <p className="text-caption font-semibold text-success">{who}</p>
      {text && by?.kind !== "merge" ? <p className="whitespace-pre-wrap break-keep text-body text-foreground">{text}</p> : null}
      <Button variant="secondary" size="sm" onClick={onReopen} data-board-reopen="true">{t("taskBoard.reopen")}</Button>
    </section>
  );
}

/** Why an open to-do nobody works on is back in 할 일, and that one is being started. */
function Stopped({ why }: { why: TodoWhy | undefined }) {
  const { t } = useInterfaceTranslation();
  const failure = useStartFailure();
  if (why?.kind === "starting") return <p role="status" className="text-caption text-muted-foreground" data-board-why="starting">{t("taskBoard.starting")}</p>;
  if (why?.kind === "agent_closed") return <p className="text-caption text-muted-foreground" data-board-why="agent_closed">{t("taskBoard.agentClosed")}</p>;
  if (why?.kind === "start_failed") return <p className="text-caption text-destructive" data-board-why="start_failed">{[t("taskBoard.startFailed"), why.code ? failure({ code: why.code }) : null].filter((words, index, all) => words && all.indexOf(words) === index).join(" ")}</p>;
  return null;
}

/** 맡기기: the spec to read, the choices of this run, and 시작 (s3). */
function HandOverPlace({ todo, actions, onClose, menu, pick, onCancel }: PlaceOf & { /** The menu where a to-do of no project gets one. */ pick: ReactNode; onCancel: () => void }) {
  const { t } = useInterfaceTranslation();
  const parts = useParts(todo, actions);
  const draft = useHandOver(todo, actions);
  const [editing, setEditing] = useState(false);
  return (
    <Place
      over={<>{menu}<Then>{t("taskBoard.handOver")}</Then></>}
      label={todo.task.title}
      onClose={onClose}
      onEscape={onCancel}
      data-board-place="hand-over"
      data-board-place-todo={todo.task.key}
      title={<h2 className={cn(TITLE, "break-keep")}>{parts.title}</h2>}
    >
      <div className="flex min-h-0 flex-1 flex-col gap-md overflow-y-auto px-lg pb-lg">
        <Spec parts={parts} write={(change) => editTodo(todoWorkspace(todo), todo.task.key, change)} editing={editing} onEdit={setEditing} />
        <HandOverChoices draft={draft} project={todo.project} projects={pick} actions={actions} pill={PILL} />
      </div>
      <HandOverFoot draft={draft} onCancel={onCancel} onTakeBack={() => actions.takeTodoBack(todoWorkspace(todo), todo.task.key)} />
    </Place>
  );
}

type Parts = ReturnType<typeof useParts>;

function useCriterionWords() {
  const { t } = useInterfaceTranslation();
  return { confirm: t("taskBoard.criterion.confirm"), merge: t("taskBoard.criterion.merge") };
}

/** The spec to read or to edit, with why an edit was not kept. */
function Spec({ parts, write, editing, onEdit, children }: { parts: Parts; write: (change: TodoParts) => void; editing: boolean; /** 고치기 and its way back; none where the parts are always open to edit. */ onEdit?: (editing: boolean) => void; /** What stands over its parts. */ children?: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const live = useShellStore((s) => s.connection === "live");
  const refused = parts.edit?.failure ? (issueFailureText(parts.edit.failure, t) ?? t("taskBoard.notSaved")) : parts.edit && !live ? t("taskBoard.notSaved") : null;
  return (
    <>
      {parts.detail?.phase === "failed" ? <p role="status" className="text-caption text-warning" data-board-parts-failed="true">{issueFailureText({ code: parts.detail.failure ?? "" }, t) ?? t("taskBoard.unread")}</p>
        : editing ? <SpecFields parts={parts} write={write} onDone={onEdit && (() => onEdit(false))}>{children}</SpecFields>
        : <SpecRead parts={parts} onEdit={() => onEdit?.(true)}>{children}</SpecRead>}
      {refused ? <p role="alert" className="text-caption text-destructive" data-board-refused={parts.edit?.failure?.code ?? "offline"}>{refused}</p> : null}
    </>
  );
}

/** 할 것, 메모 and 완료 기준, each edited in its place. */
function SpecFields({ parts, write, onDone, children }: { parts: Parts; write: (change: TodoParts) => void; onDone?: () => void; children?: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const words = useCriterionWords();
  const waits = (part: keyof TodoParts) => parts.edit?.parts[part] !== undefined;
  const work = useTyped(parts.work, waits("work"), parts.ready, (next) => write({ work: next }));
  const body = useTyped(parts.body, waits("body"), parts.ready, (next) => write({ body: next }));
  const criterion = useTyped(criterionText(parts.criterion, words), waits("criterion"), parts.ready, (next) => write({ criterion: criterionOf(next, words) }));
  const pick = (kind: "confirm" | "merge") => (pressed: boolean) => write({ criterion: pressed ? { kind } : { kind: "said", text: "" } });
  return (
    <>
      <section className="flex flex-col gap-md rounded-lg bg-card p-lg" aria-busy={!parts.ready} data-board-spec="fields">
        <div className="flex items-center justify-between"><Badge className={PILL}>{t("taskBoard.spec")}</Badge>{onDone ? <Button variant="text" size="inline" className={WORD} onClick={onDone} data-board-edit-done="true">{t("taskBoard.editDone")}</Button> : null}</div>
        {children}
        <Part label={t("taskBoard.work")}><GrowingText rows={2} label={t("taskBoard.work")} field={work} data-board-part="work" /></Part>
        <Part label={t("taskBoard.memo")}><GrowingText rows={2} label={t("taskBoard.memo")} field={body} data-board-part="memo" /></Part>
        <Part label={t("taskBoard.criterion")} aside={parts.byAgent ? t("taskBoard.byAgent") : undefined}><Input aria-label={t("taskBoard.criterion")} maxLength={256} className="h-xxxl rounded-md px-md" {...criterion} data-board-part="criterion" /></Part>
      </section>
      <div className="flex flex-wrap gap-xs" role="group" aria-label={t("taskBoard.criterion")}>
        {(["merge", "confirm"] as const).map((kind) => <ToggleChip key={kind} variant="tint" size="default" className="font-normal" disabled={!parts.ready} pressed={parts.criterion?.kind === kind} onPressedChange={pick(kind)} data-board-criterion={kind}>{words[kind]}</ToggleChip>)}
      </div>
    </>
  );
}

function Part({ label, aside, children }: { label: string; aside?: string; children: ReactNode }) {
  return <div className="flex flex-col gap-xs"><span aria-hidden="true" className="flex items-baseline gap-sm text-caption font-semibold text-foreground">{label}{aside ? <span className="font-normal text-muted-foreground">{aside}</span> : null}</span>{children}</div>;
}

/** The spec to read, `고치기` opening it to edit. */
function SpecRead({ parts, onEdit, children }: { parts: Pick<Parts, "work" | "body" | "ready" | "byAgent"> & { criterion: TodoCriterion | null }; onEdit: () => void; children?: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const words = useCriterionWords();
  const rows = [[t("taskBoard.work"), parts.work], [t("taskBoard.memo"), parts.body], [t("taskBoard.criterion"), criterionText(parts.criterion, words)]] as const;
  return (
    <section className="flex flex-col gap-sm rounded-lg bg-card p-lg" aria-busy={!parts.ready} data-board-spec="read">
      <div className="flex items-center justify-between"><Badge className={PILL}>{t("taskBoard.spec")}</Badge><Button variant="text" size="inline" className={WORD} onClick={onEdit} data-board-edit="true">{t("taskBoard.edit")}</Button></div>
      {children}
      <dl className="grid grid-cols-[max-content_minmax(0,1fr)] gap-x-lg gap-y-sm text-caption">
        {rows.map(([label, value], index) => <div key={label} className="contents"><dt className="text-muted-foreground">{label}</dt><dd className="whitespace-pre-wrap break-keep text-foreground">{value}{index === 2 && parts.byAgent ? <span className="block text-muted-foreground" data-board-by-agent="true">{t("taskBoard.byAgent")}</span> : null}</dd></div>)}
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
 * stays in 내 차례 until it is answered. Of a `todo` it has the spec beside the
 * talk, over it while the agent works and under it once it is the operator's
 * turn, and the to-do's own foot.
 */
export function AgentPlace({ paneId, todo = null, actions, onOpen, onClose }: { paneId: string; todo?: Todo | null; actions: Actions; onOpen: (paneId: string) => void; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const agent = useShellStore((s) => allAgents(s.agents, s.rest?.status?.remote).find((row) => row.pane_id === paneId) ?? null);
  const project = useShellStore((s) => {
    const place = checkoutOfPane(s.rest, paneId);
    return place ? (catalogWorkspaces(s.rest).find((row) => row.id === place.workspace)?.label ?? null) : null;
  });
  const group = useShellStore((s) => paneGroup(s.rest, paneId));
  const choice = useUiStore((s) => (s.threadLease?.paneId === paneId ? (s.threadLease.thread?.choice ?? null) : null));
  const time = useElapsed(agent?.last_prompt_at_unix_ms);
  useReadTurn(paneId, actions);
  // Its pane closed: there is no conversation to stand beside. A to-do's place stays, with its parts.
  const gone = agent === null && todo === null;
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
  const turn = todo?.column === "turn";
  const spec = todo ? <RunSpec todo={todo} actions={actions} /> : null;
  return (
    <Place
      over={[project, todo ? t(turn ? "taskLens.group.needs_you" : "taskLens.group.working") : group ? t(`taskLens.group.${group === "cleanup" ? "resting" : group}`) : null].filter(Boolean).join(" · ")}
      label={todo?.task.title ?? agent.identity_label}
      onClose={onClose}
      data-board-place="agent"
      data-board-place-agent={paneId}
      data-board-place-todo={todo?.task.key}
      title={<>
        {todo ? <TodoTitle todo={todo} /> : <h2 className={cn(TITLE, "line-clamp-2 break-keep")} title={agent.identity_label}>{agent.identity_label}</h2>}
        {spec && !turn ? <div className="flex max-h-[40dvh] flex-col gap-md overflow-y-auto pt-sm">{spec}</div> : null}
        <div className="flex min-w-0 items-center gap-sm pt-sm text-caption text-muted-foreground">
          <Badge className={cn(PILL, "border-none bg-selected text-primary")}>{t("taskBoard.run")}</Badge>
          <span className="min-w-0 flex-1 truncate" title={runs} data-board-run="true">{runs}</span>
          <Button variant="text" size="inline" className={WORD} onClick={() => actions.openAgent(paneId)} data-board-terminal="true">{t("desk.thread.toTerminal")}</Button>
        </div>
        {todo?.task.why?.kind === "said" ? <div className="max-h-[30dvh] overflow-y-auto pt-sm"><ToLook text={todo.task.why.text} /></div> : null}
      </>}
    >
      <PaneConversation paneId={paneId} actions={beside} />
      {spec && turn ? <div className="flex max-h-[40dvh] shrink-0 flex-col gap-md overflow-y-auto px-lg">{spec}</div> : null}
      {todo ? <RunFoot todo={todo} actions={actions} /> : null}
    </Place>
  );
}

/** Reads `paneId`'s finished turn while this page is looked at; an ask it holds is not read. */
function useReadTurn(paneId: string | null, actions: Actions) {
  const turn = useShellStore((s) => {
    const agent = paneId === null ? undefined : allAgents(s.agents, s.rest?.status?.remote).find((row) => row.pane_id === paneId);
    // A finished turn, or the rest of a to-do's agent, which the core keeps in 내 차례 once read.
    const ended = agent?.group === "done" || (agent?.group === "needs_you" && agent.unread && agent.demand === "none" && !agent.state.ask);
    return ended ? (agent.changed_at_unix_ms ?? 0) : null;
  });
  useEffect(() => {
    if (turn === null || paneId === null) return;
    const read = () => { if (pageLooked()) actions.readSession(paneId); };
    read();
    return subscribeKeyboardOwner(read);
  }, [actions, paneId, turn]);
}

/** What its agent asks the operator to look at, in the look of an agent's own question. */
function ToLook({ text }: { text: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <section className="flex flex-col gap-xs rounded-lg border border-warning/50 bg-warning/10 p-lg" data-board-said="true">
      <p className="text-caption font-semibold text-warning">{t("taskBoard.toLook")}</p>
      <p className="whitespace-pre-wrap break-keep text-body text-foreground">{text}</p>
    </section>
  );
}

/** The spec beside its agent's talk, with the change the agent has not read and why its start went wrong. */
function RunSpec({ todo, actions }: { todo: Todo; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const parts = useParts(todo, actions);
  const workspace = todoWorkspace(todo);
  const [editing, setEditing] = useState(false);
  const { key, why, spec_changed: changed, told } = todo.task;
  return (
    <>
      <Stopped why={why} />
      <Spec parts={parts} write={(change) => editTodo(workspace, key, change)} editing={editing} onEdit={setEditing}>
        {changed ? (
          <div className="flex items-center gap-sm rounded-md bg-warning/15 px-md py-sm text-caption" role="status" data-board-spec-changed={told ? "told" : "changed"}>
            <span className="shrink-0 font-semibold text-warning">{t("taskBoard.specChanged")}</span>
            <span className="min-w-0 flex-1 truncate text-subtle-foreground">{t("taskBoard.readsFirst")}</span>
            {told ? <span className="shrink-0 text-muted-foreground">{t("taskBoard.told")}</span> : <Button variant="text" size="inline" className={WORD} onClick={() => { flushTodoEdits(); actions.tellTodo(workspace, key); }} data-board-tell="true">{t("taskBoard.tell")}</Button>}
          </div>
        ) : null}
      </Spec>
    </>
  );
}

/** What the operator does with a to-do its agent holds: take it back, or end it. */
function RunFoot({ todo, actions }: { todo: Todo; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const workspace = todoWorkspace(todo);
  // The core's word when a press here was refused, such as a waiting line that is full.
  const [since] = useState(() => Date.now());
  const refused = useErrorSince(since, ["todo_"]);
  const why = refused ? issueFailureText({ code: refused.kind }, t) : null;
  return (
    <PlaceFoot className="py-md">
      {why ? <p role="alert" className="min-w-0 flex-1 text-caption text-destructive" data-board-refused={refused?.kind}>{why}</p> : null}
      <Button variant="ghost" size="sm" onClick={() => actions.takeTodoBack(workspace, todo.task.key)} data-board-take-back="true">{t("taskBoard.takeBack")}</Button>
      <Button variant={todo.task.why?.kind === "said" ? "default" : "secondary"} size="sm" onClick={() => { flushTodoEdits(); actions.setIssueOpen(workspace, todo.task.key, false); }} data-board-end="true">{t("taskBoard.end")}</Button>
    </PlaceFoot>
  );
}
