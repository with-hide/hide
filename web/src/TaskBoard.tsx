import { useLayoutEffect, useMemo, useRef, useState, type DragEvent, type KeyboardEvent, type ReactNode, type UIEvent } from "react";
import type { Actions } from "./actions";
import { AgentPlace, TodoPlace } from "./BoardPlace";
import { OwnCard, TaskCard, TodoCard } from "./components/board-card";
import { Button } from "./components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuTrigger } from "./components/ui/dropdown-menu";
import { Input } from "./components/ui/input";
import { RowButton } from "./components/ui/row-button";
import { ToggleGroup, ToggleGroupItem } from "./components/ui/toggle-group";
import { WordMark } from "./components/agent-chip";
import { deviceConnected, frontDeviceId, tileDevices } from "./devices";
import { frontTasks } from "./frontTasks";
import { PeerWorkRows, usePeerMachines } from "./GuestWorkRows";
import { useInterfaceTranslation } from "./i18n/client";
import { issueFailureText } from "./issueFailure";
import { composingKey } from "./keys";
import { cn } from "./lib/utils";
import { backlogTitle } from "./overviewBacklog";
import { ownAskKey } from "./ownAsks";
import { agentsByPane, allAgents as everyPaneAgent } from "./paneAgents";
import { machineName } from "./screenMachine";
import { listedCatalog, localDeviceId, type Workspace } from "./snapshot";
import { useShellStore } from "./store";
import { boardChips, boardOf, groupCount, ALL_CARDS, type BoardChip, type BoardGroup } from "./boardModel";
import { dropOf, type Drop } from "./boardDrop";
import { elsewhereTasks, taskList } from "./taskList";
import { deviceTodos, lastTodoProject, NO_PROJECT, todoOf, todoProjects, todosUnread, todoWorkspace, type Todo } from "./todos";
import { flushTodoEdits } from "./todoEdits";
import { useUiStore, type BoardOpen } from "./ui";

// The task board (docs/ui-behavior/task-board.md): the sidebar's 태스크 list
// widened over the center into 내 차례, 할 일, 작업 중 and 오늘 끝남. Its cards
// are the list's rows in the list's order (`boardOf` over the one `taskList`)
// with the operator's own to-dos, and everything that needs room stands in
// the one place at its right (`BoardPlace.tsx`). A to-do is dragged where a
// drop means something (`boardDrop.ts`), and each drop has a button there.

/** How many cards a column draws before it is scrolled to its end, and how many more each time it is. */
const CARDS = 40;

export function TaskBoard({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const rest = useShellStore((s) => s.rest);
  const agents = useShellStore((s) => s.agents);
  const automations = useShellStore((s) => s.automations);
  const deskThreads = useShellStore((s) => s.deskThreads);
  const { chip: asked, open: opened, past } = useUiStore((s) => s.board);
  const open = useMoved(opened);
  const deviceId = frontDeviceId(rest);
  const projects = useMemo(() => listedCatalog(rest).filter((project) => project.device_id === deviceId), [rest, deviceId]);
  const todos = useMemo(() => deviceTodos(rest, projects, deviceId), [rest, projects, deviceId]);
  const needsYou = usePeerMachines("needs_you");
  const done = usePeerMachines("done");
  const front = useMemo(() => frontTasks({ rest, automations, deskThreads }, deviceId, null), [rest, automations, deskThreads, deviceId]);
  const list = useMemo(() => {
    const byPane = agentsByPane(everyPaneAgent(agents, rest?.status?.remote));
    const elsewhere = elsewhereTasks(tileDevices(rest, deviceId), deviceId, (id) => machineName(rest?.navigator?.devices, id, t));
    return taskList(front.scope?.tasks, deviceId, byPane, listedCatalog(rest), "status", [], front.lines, elsewhere);
  }, [front, rest, agents, deviceId, t]);
  const whole = useMemo(() => boardOf(list, todos, { needs_you: needsYou, done }, ALL_CARDS), [list, todos, needsYou, done]);
  const chips = useMemo(() => boardChips(whole, projects), [whole, projects]);
  // A chip whose last card left reads as 전체 until one is back.
  const held = asked.kind === "all" || (asked.kind === "own" ? chips.own : chips.projects.some((project) => project.id === asked.id));
  const chip = held ? asked : ALL_CARDS;
  const board = useMemo(() => (chip.kind === "all" ? whole : boardOf(list, todos, { needs_you: needsYou, done }, chip)), [whole, chip, list, todos, needsYou, done]);
  const connected = deviceConnected(rest, deviceId);
  const reading = rest === null || front.scope === null;
  const turnCount = board.turn.reduce((sum, group) => sum + groupCount(group), 0);
  const show = (next: BoardOpen | null) => useUiStore.getState().setBoard({ open: next });
  const openTodo = (todo: Todo) => show({ kind: "todo", workspaceId: todoWorkspace(todo), key: todo.task.key });
  const shownTodo = open?.kind === "todo" ? todoOf(todos, open) : null;
  const goesTo = todoProjects(projects, deviceId);
  const ownMachine = deviceId === localDeviceId(rest);
  // The to-do being handed over stands in 작업 중 until its start answers or is taken back.
  const handing = open?.kind === "todo" && open.hand && shownTodo?.column === "todo" ? shownTodo : null;
  const [dragged, setDragged] = useState<Todo | null>(null);
  const drag = (todo: Todo) => ({ onDragStart: () => setDragged(todo), onDragEnd: () => setDragged(null) });
  const drops = (column: "todo" | "working" | "ended") => {
    const drop = dragged && dragged !== handing ? dropOf(dragged.column, column) : null;
    return drop ? { onDrop: () => { setDragged(null); act(drop, dragged!); } } : null;
  };
  const act = (drop: Drop, todo: Todo) => {
    const at = { workspaceId: todoWorkspace(todo), key: todo.task.key };
    if (drop === "hand") return show({ kind: "todo", ...at, hand: "drop" });
    flushTodoEdits();
    actions.setIssueOpen(at.workspaceId, at.key, drop === "reopen");
  };
  const todoCard = (todo: Todo) => <TodoCard key={todo.task.key} todo={todo} handing={todo === handing} selected={shownTodo?.task.key === todo.task.key} onOpen={() => openTodo(todo)} drag={drag(todo)} />;
  const group = (one: BoardGroup) => [
    ...one.rows.map((row) => {
      if (row.kind === "item") return <OwnCard key={ownAskKey(row.own)} own={row.own} actions={actions} />;
      if (row.kind === "todo") return todoCard(row.todo);
      const { entry, todo } = row;
      const selected = todo ? shownTodo?.task.key === todo.task.key : open?.kind === "agent" && open.paneId === entry.agent.pane_id;
      return <TaskCard key={entry.card.root} entry={entry} todo={todo} actions={actions} selected={selected} onOpen={() => (todo ? openTodo(todo) : openAgentCard(actions, entry.agent))} drag={todo ? drag(todo) : undefined} />;
    }),
    ...(one.peers.length > 0 && (one.state === "needs_you" || one.state === "done") ? [<PeerWorkRows key={`peers:${one.state}`} group={one.state} list="tasks" actions={actions} />] : []),
  ];
  const folded = open !== null;
  const waiting = handing ? board.todo.filter((todo) => todo !== handing) : board.todo;
  const nothing = todos.length === 0 && turnCount === 0 && groupCount(board.working) === 0;
  return (
    <section className="@container/board relative flex min-h-0 min-w-0 flex-1 bg-background text-foreground" aria-label={t("taskBoard.title")} data-task-board={reading ? "loading" : "ready"} data-task-board-device={deviceId}>
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <Chips chip={chip} chips={chips} />
        <div className={cn("flex min-h-0 flex-1 gap-xl overflow-x-auto px-xl pb-lg", !connected && "opacity-(--opacity-disabled)")} data-task-board-columns="true">
          <Column name={t("taskLens.group.needs_you")} id="turn" count={reading ? null : turnCount} turn={turnCount > 0}>
            {reading ? <Skeleton /> : turnCount === 0 ? [<li key="none" className="px-xs text-caption text-muted-foreground" data-board-empty="turn">{t("taskBoard.emptyTurn")}</li>] : board.turn.flatMap(group)}
          </Column>
          <Column name={t("taskBoard.column.todo")} id="todo" count={reading ? null : waiting.length} drop={drops("todo")}
            head={<AddTodo key={deviceId} chip={chip} todos={todos} projects={goesTo} own={ownMachine} connected={connected} first={nothing} actions={actions} />}>
            {reading ? <Skeleton /> : [
              ...(todosUnread(rest) ? [<li key="unread" role="status" className="px-xs text-caption text-warning" data-board-unread="true">{t("taskBoard.unread")}</li>] : []),
              ...(nothing && !todosUnread(rest) ? [<li key="how" className="break-keep px-xs text-caption text-muted-foreground" data-board-empty="todo">{t("taskBoard.emptyTodo")}</li>] : []),
              ...waiting.map(todoCard),
            ]}
          </Column>
          <Column name={t("taskLens.group.working")} id="working" count={reading ? null : groupCount(board.working) + (handing ? 1 : 0)} drop={drops("working")}>
            {reading ? <Skeleton /> : [...(handing ? [todoCard(handing)] : []), ...group(board.working)]}
          </Column>
          {folded ? <EndedFold count={board.ended.length} onOpen={() => show(null)} drop={drops("ended")} /> : (
            <Column name={t("taskBoard.column.ended")} id="ended" count={reading ? null : board.ended.length} drop={drops("ended")}
              foot={board.past.length > 0 ? (
                <Button variant="text" size="inline" className="px-xs py-xs text-caption" aria-expanded={past} onClick={() => useUiStore.getState().setBoard({ past: !past })} data-board-past={past ? "open" : "folded"}>{t(past ? "taskBoard.pastClose" : "taskBoard.past")}</Button>
              ) : null}>
              {reading ? <Skeleton /> : [...board.ended, ...(past ? board.past : [])].map(todoCard)}
            </Column>
          )}
        </div>
      </div>
      {open?.kind === "todo" && shownTodo ? <TodoPlace key={open.place ?? open.key} todo={shownTodo} open={open} projects={goesTo} ownMachine={ownMachine} actions={actions} onOpen={show} onClose={() => show(null)} />
        : open?.kind === "agent" ? <AgentPlace key={open.paneId} paneId={open.paneId} actions={actions} onOpen={(paneId) => show({ kind: "agent", paneId })} onClose={() => show(null)} /> : null}
    </section>
  );
}

/** What is open, by the key the core gave a to-do that moved to another project from the frame that says so, so its place stands on with what is chosen and typed there. */
function useMoved(open: BoardOpen | null): BoardOpen | null {
  const moving = open?.kind === "todo" ? open.moving : undefined;
  const answer = useShellStore((s) => (moving && s.rest?.issue_work?.update?.request_id === moving.request ? s.rest.issue_work.update : null));
  const moved = useMemo<BoardOpen | null>(() => {
    if (!answer || !moving || open?.kind !== "todo") return open;
    return { kind: "todo", workspaceId: answer.moved_to ? moving.to : open.workspaceId, key: answer.moved_to ?? open.key, hand: open.hand, place: open.place ?? open.key };
  }, [open, answer]);
  useLayoutEffect(() => { if (moved !== open) useUiStore.getState().setBoard({ open: moved }); }, [moved, open]);
  return moved;
}

/** An agent's card opens its conversation at the right; one Hide has no conversation of opens its pane, as its row does. */
function openAgentCard(actions: Actions, agent: { pane_id: string; thread_capability?: string; thread_identity?: string }) {
  if (agent.thread_capability === "ready" && agent.thread_identity) useUiStore.getState().setBoard({ open: { kind: "agent", paneId: agent.pane_id } });
  else actions.openSidebarRow(agent.pane_id);
}

const chipValue = (chip: BoardChip) => (chip.kind === "project" ? `project:${chip.id}` : chip.kind);

/** 전체, 내 일 and each project that has a card. */
function Chips({ chip, chips }: { chip: BoardChip; chips: ReturnType<typeof boardChips> }) {
  const { t } = useInterfaceTranslation();
  // Nothing to narrow to yet: the columns alone.
  if (!chips.own && chips.projects.length === 0) return <div className="h-lg shrink-0" />;
  const values: { chip: BoardChip; label: string }[] = [
    { chip: ALL_CARDS, label: t("taskBoard.all") },
    ...(chips.own ? [{ chip: { kind: "own" } as const, label: t("taskBoard.own") }] : []),
    ...chips.projects.map((project) => ({ chip: { kind: "project", id: project.id } as const, label: project.label })),
  ];
  return (
    <ToggleGroup type="single" variant="soft" value={chipValue(chip)} aria-label={t("taskBoard.chips")} className="shrink-0 px-xl pt-md pb-sm"
      onValueChange={(value) => { const next = values.find((one) => chipValue(one.chip) === value); if (next) useUiStore.getState().setBoard({ chip: next.chip }); }}>
      {values.map((one) => <ToggleGroupItem key={chipValue(one.chip)} variant="soft" className="data-[state=off]:bg-transparent data-[state=off]:text-subtle-foreground" value={chipValue(one.chip)} data-board-chip={chipValue(one.chip)}>{one.label}</ToggleGroupItem>)}
    </ToggleGroup>
  );
}

/** A column: its name and count over its cards, which scroll alone and are drawn as far as it was scrolled. */
function Column({ name, id, count, turn = false, head, foot, drop = null, children }: { name: string; id: string; count: number | null; turn?: boolean; head?: ReactNode; foot?: ReactNode; /** It takes the card that is dragged now, and lights. */ drop?: DropTarget; children: ReactNode }) {
  const [shown, setShown] = useState(CARDS);
  const cards = Array.isArray(children) ? children : null;
  const more = (event: UIEvent<HTMLElement>) => {
    const box = event.currentTarget;
    if (cards && cards.length > shown && box.scrollTop + box.clientHeight * 2 >= box.scrollHeight) setShown(shown + CARDS);
  };
  return (
    <section className="flex min-h-0 min-w-(--size-board-column) flex-1 flex-col" aria-label={name} data-board-column-box={id} data-board-drop={drop ? "takes" : undefined} {...dropping(drop)}>
      <div className={cn("-mx-sm flex max-h-full min-h-0 flex-col gap-sm rounded-xl px-sm py-sm", turn && "bg-warning/10", drop && LIT)}>
        <h2 className={cn("flex shrink-0 items-baseline gap-sm px-xs text-body font-semibold", turn ? "text-warning" : "text-foreground")}>
          <span>{name}</span>
          {count === null ? null : <span className="font-normal tabular-nums text-muted-foreground" data-board-count={id}>{count}</span>}
        </h2>
        {head}
        <ul className="flex min-h-0 flex-col gap-sm overflow-y-auto p-xxs -m-xxs [&>li:not([data-board-card]):not([data-board-empty]):not([data-board-unread])]:shrink-0 [&>li:not([data-board-card]):not([data-board-empty]):not([data-board-unread])]:rounded-lg [&>li:not([data-board-card]):not([data-board-empty]):not([data-board-unread])]:bg-card [&>li]:shrink-0" onScroll={more} data-board-cards={id}>
          {cards ? cards.slice(0, shown) : children}
          {foot ? <li data-board-empty="foot">{foot}</li> : null}
        </ul>
      </div>
    </section>
  );
}

type DropTarget = { onDrop: () => void } | null;

/** A column that takes the dragged card. */
const LIT = "bg-primary/5 ring-1 ring-primary ring-inset";

/** What makes an element take the card that is dragged; nothing where the drop means nothing, so the pointer says so. */
function dropping(drop: DropTarget) {
  return drop ? {
    onDragOver: (event: DragEvent) => { event.preventDefault(); event.dataTransfer.dropEffect = "move"; },
    onDrop: (event: DragEvent) => { event.preventDefault(); drop.onDrop(); },
  } : {};
}

/** 오늘 끝남 while the place at the right is open: its count alone, whose press closes that place. */
function EndedFold({ count, onOpen, drop }: { count: number; onOpen: () => void; drop: DropTarget }) {
  const { t } = useInterfaceTranslation();
  return (
    <RowButton className={cn("h-max w-(--size-task-column) shrink-0 flex-col gap-xxs rounded-sm py-sm text-center", drop && LIT)} {...dropping(drop)} data-board-drop={drop ? "takes" : undefined} onClick={onOpen} aria-label={`${t("taskBoard.column.ended")} ${count}`} data-board-ended-fold={count}>
      <span className="text-body font-semibold tabular-nums text-foreground">{count}</span>
      <span className="w-xxxl break-keep text-caption text-muted-foreground">{t("taskBoard.column.ended")}</span>
    </RowButton>
  );
}

function Skeleton() {
  return <>{[0, 1].map((key) => <li key={key} aria-hidden="true" className="h-xxxl rounded-lg bg-card" data-board-card="loading" />)}</>;
}

/** Where the line's to-do goes: a chip at the top decides it, else the last choice of this window, else where the newest open one stands. */
function destination(chip: BoardChip, chosen: string | null, todos: readonly Todo[], projects: readonly Workspace[], own: boolean): { id: string; fixed: boolean } | null {
  const takes = (id: string) => (id === NO_PROJECT ? own : projects.some((project) => project.id === id));
  const asked = chip.kind === "own" ? NO_PROJECT : chip.kind === "project" ? chip.id : null;
  if (asked !== null) return takes(asked) ? { id: asked, fixed: true } : null;
  const last = lastTodoProject(todos)?.id ?? NO_PROJECT;
  const id = [chosen ?? last, last, NO_PROJECT, projects[0]?.id].find((one) => one !== undefined && takes(one));
  return id === undefined ? null : { id, fixed: false };
}

/**
 * `+ 할 일 적기`: a title and Enter write a to-do, and the line is ready for
 * the next. While the keyboard is in it, or words are, it names where the
 * to-do goes. One the core refused comes back into the line with why, unless
 * the next is already being written there; one that could not be sent stays.
 */
function AddTodo({ chip, todos, projects, own, connected, first, actions }: { /** The board holds nothing yet, so the line takes the keyboard. */ first: boolean; chip: BoardChip; todos: readonly Todo[]; projects: readonly Workspace[]; own: boolean; connected: boolean; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const [title, setTitle] = useState("");
  const [inside, setInside] = useState(false);
  const [picking, setPicking] = useState(false);
  const [chosen, setChosen] = useState<string | null>(null);
  const [sent, setSent] = useState<{ intent: string; title: string } | null>(null);
  const field = useRef<HTMLInputElement>(null);
  const live = useShellStore((s) => s.connection === "live");
  const failed = useShellStore((s) => (sent ? (s.rest?.issue_work?.backlog?.find((row) => row.intent === sent.intent && row.phase === "failed") ?? null) : null));
  const to = destination(chip, chosen, todos, projects, own);
  if (!to) return null;
  const label = (id: string) => projects.find((project) => project.id === id)?.label ?? t("taskBoard.own");
  const shown = title === "" && failed && sent ? sent.title : title;
  const write = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key !== "Enter" || composingKey(event)) return;
    event.preventDefault();
    const text = shown.trim();
    if (!text || !live || !connected) return;
    if (failed && sent) actions.dismissBacklog(sent.intent);
    setSent({ intent: actions.addBacklog(to.id, text), title: text });
    setTitle("");
  };
  return (
    <div className="flex shrink-0 flex-col gap-xxs" data-board-add={to.id}>
      <div className="relative flex items-center" onFocus={() => setInside(true)} onBlur={(event) => { if (!event.currentTarget.contains(event.relatedTarget)) setInside(false); }}>
        <Input ref={field} autoFocus={first} value={shown} placeholder={t("taskBoard.add")} aria-label={t("taskBoard.add")} className="h-xxxl rounded-lg bg-transparent px-md" onChange={(event) => { if (failed && sent) { actions.dismissBacklog(sent.intent); setSent(null); } setTitle(backlogTitle(event.target.value)); }} onKeyDown={write} data-board-add-input="true" />
      </div>
      {inside || picking || shown ? (
        <div className="flex min-w-0 items-center px-xs text-caption text-muted-foreground" onMouseDown={(event) => event.preventDefault()}>
          {to.fixed || projects.length + (own ? 1 : 0) < 2 ? <span className="truncate" data-board-add-to={to.id}>{label(to.id)}</span> : (
            <DropdownMenu open={picking} onOpenChange={setPicking}>
              <DropdownMenuTrigger asChild>
                <Button variant="text" size="inline" className="min-w-0 max-w-full gap-xxs text-caption" aria-label={`${t("taskBoard.addTo")}: ${label(to.id)}`} data-board-add-to={to.id}><span className="min-w-0 truncate">{label(to.id)}</span><WordMark /></Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="start" onCloseAutoFocus={(event) => { event.preventDefault(); field.current?.focus(); }}>
                <DropdownMenuRadioGroup value={to.id} onValueChange={setChosen}>
                  {own ? <DropdownMenuRadioItem value={NO_PROJECT}>{t("taskBoard.own")}</DropdownMenuRadioItem> : null}
                  {projects.map((project) => <DropdownMenuRadioItem key={project.id} value={project.id}>{project.label}</DropdownMenuRadioItem>)}
                </DropdownMenuRadioGroup>
              </DropdownMenuContent>
            </DropdownMenu>
          )}
        </div>
      ) : null}
      {failed ? <p role="alert" className="px-xs text-caption text-destructive" data-board-add-failure={failed.failure ?? "refused"}>{issueFailureText(failed.reason, t) ?? t(`backlog.failure.${failed.failure ?? "refused"}`)}</p> : null}
    </div>
  );
}
