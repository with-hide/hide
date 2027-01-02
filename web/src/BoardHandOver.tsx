import { useEffect, useMemo, useRef, useState, type FormEvent, type KeyboardEvent, type ReactNode } from "react";
import type { Actions } from "./actions";
import { launchToSend, rememberedSelection, type AgentSelection } from "./agentPicker";
import { AgentPicker, useStartCatalog } from "./components/agent-picker";
import { WordMark } from "./components/agent-chip";
import { Badge } from "./components/ui/badge";
import { Button } from "./components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuTrigger } from "./components/ui/dropdown-menu";
import { Kbd } from "./components/ui/kbd";
import { Textarea } from "./components/ui/textarea";
import { coreErrorText } from "./coreError";
import { useInterfaceTranslation } from "./i18n/client";
import { issueFailureText } from "./issueFailure";
import { composingKey } from "./keys";
import { cn } from "./lib/utils";
import { useNoticeFloor } from "./noticeFloor";
import type { CodedFailure, IssueAnswer, Workspace } from "./snapshot";
import { useShellStore } from "./store";
import { flushTodoEdits } from "./todoEdits";
import { issueAnswer, todoWorkspace, type Todo } from "./todos";

// 맡기기 (docs/ui-behavior/task-board.md, Handing a to-do over): who takes the
// to-do this time, where it runs and the words for this time alone, under its
// spec. 시작 is one event the core carries through; until it answers the press
// stands, and a start that failed says why here with the choices as they were.

/** Why a start was refused or failed, in words: the store's own reason, else the start surfaces' sentence for it. */
export function useStartFailure(): (failure: CodedFailure | null | undefined) => string | null {
  const { t } = useInterfaceTranslation();
  return (failure) => (failure ? (issueFailureText(failure, t) ?? coreErrorText({ kind: failure.code }, t, "taskBoard.startFailed")) : null);
}

export type HandOverDraft = ReturnType<typeof useHandOver>;

/** The choices of one hand over and its press. `project` is none while the to-do has none, and 시작 waits for it. */
export function useHandOver(todo: Todo, actions: Actions) {
  const project = todo.project;
  const remembered = useShellStore((s) => s.rest?.ui_state?.agent_start);
  const [agent, setAgent] = useState<AgentSelection>(() => rememberedSelection(useShellStore.getState().rest?.ui_state?.agent_start));
  const [words, setWords] = useState("");
  const [own, setOwn] = useState(false);
  const [request, setRequest] = useState<string | null>(null);
  const catalog = useStartCatalog(agent.kind, project ?? { device_id: "", id: "" });
  const live = useShellStore((s) => s.connection === "live");
  const said = useShellStore((s) => issueAnswer(s.rest, request));
  // The last one said stands, since the core keeps the newest answers alone.
  const [heard, setHeard] = useState<IssueAnswer | null>(null);
  if (said && said !== heard) setHeard(said);
  const answer = heard?.request_id === request ? heard : null;
  // Its card stands as one being started from the press on, in line behind another start too.
  const starting = todo.task.why?.kind === "starting" || (request !== null && (answer === null || answer.phase === "working"));
  const git = project?.is_git === true;
  const last = useMemo(() => rememberedSelection(remembered), [remembered]);
  return {
    agent, setAgent, words, setWords, catalog, starting,
    folder: !git || own, setFolder: setOwn, git,
    /** The branch a new folder starts from, the core's pick. */
    base: project?.start_base ?? null,
    /** The choice is the last start's, untouched. */
    asLast: Boolean(remembered?.kind) && agent.kind === last.kind && agent.model === last.model && agent.effort === last.effort,
    failure: answer?.phase === "failed" ? (answer.failure ?? { code: "todo_unavailable" }) : null,
    ready: project !== null && live && !starting && agent.kind !== "terminal",
    start: () => {
      if (!project || !live || starting || agent.kind === "terminal") return;
      const requestId = crypto.randomUUID();
      // What was just typed in the spec goes first, so the agent's first words hold it.
      flushTodoEdits();
      if (actions.startTodo({ requestId, workspaceId: todoWorkspace(todo), taskKey: todo.task.key, agentKind: agent.kind, launch: launchToSend(agent, catalog), words: words.trim(), worktree: git && !own })) setRequest(requestId);
    },
  };
}

/** 이번 실행: the start panel's own menus, where it runs, and the words for this time. */
export function HandOverChoices({ draft, project, projects, actions, pill }: { draft: HandOverDraft; project: Workspace | null; /** The menu that gives the to-do a project, which stands where it runs while it has none. */ projects: ReactNode; actions: Actions; pill: string }) {
  const { t } = useInterfaceTranslation();
  const words = useRef<HTMLTextAreaElement>(null);
  // Its project picked, what is left to say is the words; the menu it was picked in is gone.
  useEffect(() => words.current?.focus(), [project?.id]);
  const enter = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== "Enter" || event.shiftKey || composingKey(event)) return;
    event.preventDefault();
    draft.start();
  };
  return (
    <section className="flex flex-col gap-md rounded-lg border border-border p-lg" data-board-hand-over="true">
      <div className="flex min-w-0 items-center gap-sm">
        <Badge className={`${pill} border-none bg-selected text-primary`}>{t("taskBoard.thisRun")}</Badge>
        {draft.asLast ? <span className="min-w-0 truncate text-caption text-muted-foreground" data-board-as-last="true">{t("taskBoard.asLast")}</span> : null}
      </div>
      <div className="rounded-md bg-card px-sm py-xs"><AgentPicker actions={actions} value={draft.agent} catalog={draft.catalog} onChange={draft.setAgent} disabled={draft.starting} variant="ghost" className="flex-wrap" /></div>
      {project ? <Where draft={draft} project={project} /> : <div className="flex min-w-0" data-board-where="needed">{projects}</div>}
      <label className="flex flex-col gap-xs">
        <span className="text-caption font-semibold text-foreground">{t("taskBoard.words")}</span>
        <Textarea ref={words} rows={2} value={draft.words} placeholder={t("taskBoard.wordsNone")} disabled={draft.starting} className="rounded-md px-md py-sm" onChange={(event) => draft.setWords(event.target.value)} onKeyDown={enter} data-board-words="true" />
      </label>
    </section>
  );
}

/** Where it runs: a new folder from the project's base, or the project's own as it is. */
function Where({ draft, project }: { draft: HandOverDraft; project: Workspace }) {
  const { t } = useInterfaceTranslation();
  const made = draft.base ? t("taskBoard.where.new", { base: draft.base }) : t("taskBoard.where.newPlain");
  const own = t("taskBoard.where.own");
  const said = (word: ReactNode) => <span className="min-w-0 truncate">{project.label} › {word}</span>;
  if (!draft.git) return <p className="flex min-w-0 text-caption text-muted-foreground" data-board-where="own">{said(own)}</p>;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="text" size="inline" disabled={draft.starting} className="max-w-full min-w-0 self-start gap-xxs text-caption text-muted-foreground" aria-label={`${t("taskBoard.where")}: ${draft.folder ? own : made}`} data-board-where={draft.folder ? "own" : "new"}>{said(draft.folder ? own : made)}<WordMark /></Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start">
        <DropdownMenuRadioGroup value={draft.folder ? "own" : "new"} onValueChange={(value) => draft.setFolder(value === "own")}>
          <DropdownMenuRadioItem value="new">{made}</DropdownMenuRadioItem>
          <DropdownMenuRadioItem value="own">{own}</DropdownMenuRadioItem>
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** What the board's place offers at its foot, which the window's corner notices stand above. */
export function PlaceFoot({ className, children }: { className?: string; children: ReactNode }) {
  const foot = useRef<HTMLElement>(null);
  useNoticeFloor(foot);
  return <footer ref={foot} className={cn("flex shrink-0 items-center justify-end gap-sm px-lg py-lg", className)}>{children}</footer>;
}

/** 취소 and 시작 at the place's foot, with why the last press made nothing; once pressed, `할 일로` takes it back. */
export function HandOverFoot({ draft, onCancel, onTakeBack }: { draft: HandOverDraft; onCancel: () => void; onTakeBack: () => void }) {
  const { t } = useInterfaceTranslation();
  const failure = useStartFailure()(draft.failure);
  const submit = (event: FormEvent) => { event.preventDefault(); draft.start(); };
  const foot = useRef<HTMLFormElement>(null);
  useNoticeFloor(foot);
  return (
    <form ref={foot} className="flex shrink-0 flex-col gap-sm px-lg py-lg" onSubmit={submit}>
      {failure ? <p role="alert" className="text-caption text-destructive" data-board-start-failed={draft.failure?.code}>{failure}</p> : null}
      <div className="flex items-center justify-end gap-sm">
        {draft.starting ? <Button variant="ghost" onClick={onTakeBack} data-board-take-back="true">{t("taskBoard.takeBack")}</Button> : <Button variant="ghost" onClick={onCancel} data-board-hand-cancel="true">{t("common.cancel")}</Button>}
        <Button type="submit" disabled={!draft.ready} data-board-start={draft.starting ? "starting" : "ready"}>{t(draft.starting ? "taskBoard.starting" : "common.start")}<Kbd aria-hidden="true" className="border-none px-0 text-inherit">↵</Kbd></Button>
      </div>
    </form>
  );
}
