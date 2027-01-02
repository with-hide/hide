import { CheckIcon, ChevronDownIcon, FolderIcon, GitBranchIcon, PlusIcon, XIcon } from "lucide-react";
import { useEffect, useMemo, useReducer, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { Actions } from "./actions";
import { launchToSend, rememberedSelection, selectKind, type AgentSelection, type ProviderKind } from "./agentPicker";
import { AgentPicker } from "./components/agent-picker";
import { BUILT_IN_PROFILE, preselectedProfile, startCatalog, startItems } from "./agentProfiles";
import { Button } from "./components/ui/button";
import { useEscapeLayer } from "./components/ui/layer";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "./components/ui/select";
import { Popover, PopoverAnchor, PopoverContent, PopoverTrigger } from "./components/ui/popover";
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList, CommandSeparator } from "./components/ui/command";
import { Textarea } from "./components/ui/textarea";
import { Hint } from "./components/ui/tooltip";
import { DeviceChip } from "./components/device-chip";
import { agentAnswer, START_ANSWER_TIMEOUT_MS, startAnswer, startRequestId } from "./startAnswer";
import { agentFailure, START_TRAY, useStartPanel, startFailure, startRefusal } from "./startDraft";
import { QuotedLine } from "./QuotedLine";
import { projectOf, resolveTarget, startTargets, type StartProject, type StartTarget, type StartTargets } from "./startTargets";
import { HANDED_ANSWER_MS, handedFailure, startWork } from "./computerWork";
import { hostBridge } from "./host";
import { windowDeviceId } from "./screenMachine";
import { useShellStore } from "./store";
import { restoreFocus } from "./terminals";
import { useUiStore } from "./ui";
import { useInterfaceTranslation } from "./i18n/client";
import { notSignedIn } from "./firstRun";
import { Status } from "./components/settings-rows";
import { Input } from "./components/ui/input";
import { catalogWorkspaces, localDeviceId } from "./snapshot";
import { projectBaseBranch } from "./projectSettings";
import { branchProblem } from "./workspaceManage";
import { useComposerMenus } from "./components/desk/composer-menus";
import { DESK_MENU_GAP, DESK_MENU_PANEL } from "./components/desk/desk-menu";
import { attachedWords } from "./attachments";
import { AttachFiles, pasteFiles } from "./components/desk/attach-files";
import { AttachmentTile } from "./components/desk/desk-composer";
import { FileDropZone } from "./components/desk/file-drop";
import { fileWords, pickWords, traySendable, useComposerTray } from "./deskComposer";
import { inputRefusal } from "./inputRefusal";
import { readFailureText } from "./fileFailure";
import { useComposerWrite, useMentionAnswer, useRequestMentionIndex } from "./sessionInput";
import { enterFolder, isStartPath, startMentionAt } from "./startMentions";
import { composingKey } from "./keys";
import { followStartedPane } from "./opening";
import { ModalSurface } from "./components/ui/floating-surface";

// The start panel (PRD home-device-rail D-17..D-21, B23-B31): ⌘K's position
// and width, no backdrop, the keyboard in the text box. What is written is the
// new agent's first prompt; Enter or Start sends one `agent_start_in_checkout`
// and the panel then follows only the answer that carries its request id.
// Over the text, one quiet row says where (the device when it is another one,
// the project › the branch); under it, one says who (the agent and its model)
// and starts.

/**
 * Follows the answer to the request the panel sent, whether or not the panel
 * is still open: a start that lands after Esc still spends the draft and
 * moves the center to its pane.
 */
function useStartAnswer() {
  const request = useStartPanel((s) => s.request);
  const requestKind = useStartPanel((s) => s.requestKind);
  const preparing = useStartPanel((s) => s.preparing);
  useEffect(() => {
    if (!request || preparing) return undefined;
    const settle = (): boolean => {
      const answer = startAnswer(useShellStore.getState().rest, request, requestKind);
      const panel = useStartPanel.getState();
      if (answer.phase === "pending") return false;
      if (answer.phase === "refused" || answer.phase === "failed") {
        panel.fail(answer.phase === "refused" ? startRefusal(answer.kind) : startFailure(answer.message));
        return true;
      }
      const ui = useUiStore.getState();
      // A watched task reports the agent's own start after the panel is gone (the notice bar).
      if (answer.agentPhase) ui.setWatchedTask(answer.taskId);
      // A start's core result owns selection and ordered engine focus.
      // Opening it again here would undo a newer visit made while it waited;
      // only a device's worktree is opened from the page once listed.
      // A start sent from an open that asked to stay presents nothing, on a device either.
      if (answer.paneId && requestKind === "worktree_create" && panel.present) followStartedPane(answer.paneId, answer.deviceId);
      if (answer.agentPhase === "failed") panel.fail(agentFailure(answer.agentReason, answer.agentLine));
      else panel.finish(answer.agentPhase === "starting" ? answer.taskId : null);
      return true;
    };
    if (settle()) return undefined;
    const unsubscribe = useShellStore.subscribe(() => {
      if (settle()) unsubscribe();
    });
    const timer = window.setTimeout(() => {
      unsubscribe();
      useStartPanel.getState().fail({ key: "shell.startTimeout" });
    }, START_ANSWER_TIMEOUT_MS);
    return () => {
      unsubscribe();
      window.clearTimeout(timer);
    };
  }, [request, requestKind, preparing]);
}

/**
 * Follows a start whose tab opened while its agent was still starting: an
 * agent that then fails to start puts its text back in the draft with the
 * reason, so the next ⌘N shows both and nothing written is lost (B31).
 */
function useSpentStart() {
  const spent = useStartPanel((s) => s.spent);
  const operation = useShellStore((s) => s.rest?.task_operation);
  useEffect(() => {
    if (!spent) return;
    const panel = useStartPanel.getState();
    const answer = agentAnswer(operation, spent.taskId);
    if (answer.phase === "failed") panel.restore(agentFailure(answer.reason, answer.line));
    else if (answer.phase === "started") panel.settle();
  }, [spent, operation]);
}

/**
 * Follows a start handed to another computer's screen (PRD device-connect-iroh
 * D-73): that computer says how it ended, by the request id; one that did not
 * go, or that no answer came for within `HANDED_ANSWER_MS`, opens the panel
 * again on its text and target with why (B31's rule for a start's words).
 * Once its tab exists there and its agent is coming up, it is followed like
 * `spent`, to its agent's own answer, with no bound of its own.
 */
function useHandedStart() {
  const handed = useStartPanel((s) => s.handed);
  useEffect(
    () =>
      hostBridge()?.remoteScreens?.onWorkResult?.((result) => {
        const panel = useStartPanel.getState();
        if (!panel.handed || result.request !== panel.handed.request || result.outcome === "shown" || result.outcome === "not_listed") return;
        // Its tab exists there and its agent is coming up: no longer silence, and its end follows.
        if (result.outcome === "starting") return panel.handedStarting();
        const failure = handedFailure(result, panel.handed.device);
        if (failure) panel.takeBack(failure);
        else panel.settleHanded();
      }),
    [],
  );
  useEffect(() => {
    if (!handed || handed.starting) return undefined;
    const timer = window.setTimeout(() => useStartPanel.getState().takeBack({ key: "startPanel.handOff.noAnswer", values: { device: handed.device } }), HANDED_ANSWER_MS);
    return () => window.clearTimeout(timer);
  }, [handed]);
}

export function StartPanelHost({ actions }: { actions: Actions }) {
  useStartAnswer();
  useSpentStart();
  useHandedStart();
  const open = useStartPanel((s) => s.isOpen);
  // A palette or a dialog opening over the panel takes the place; the draft stays.
  const covered = useUiStore((s) => s.overlay !== "none" || s.workspaceDialog !== null);
  useEffect(() => {
    if (covered) useStartPanel.getState().close();
  }, [covered]);
  // Over the Overview's layer the panel is drawn inside that layer: a modal layer keeps the keyboard
  // and the pointer to its own subtree, so a panel beside it could be neither typed in nor pressed, and
  // a press on it would read as outside and close the Overview (issue 2514). The layer is already on
  // screen whenever the panel opens over it, so it is found while rendering.
  const overviewLayer = useUiStore((s) => s.overviewOpen);
  const layer = useMemo(() => (open && overviewLayer ? document.querySelector<HTMLElement>("[data-overview-modal]") : null), [open, overviewLayer]);
  if (!open) return null;
  return layer ? createPortal(<StartPanel actions={actions} />, layer) : <StartPanel actions={actions} />;
}

/** A chip of the where row: a quiet word that names its value and opens its menu. */
const CHIP = "h-(--size-control-sm) max-w-full min-w-0 gap-xxs rounded-sm px-xs text-caption font-normal";

/**
 * The project menu: each device's projects, the window's own device first. Choosing one starts on its main checkout; a device that is not
 * connected is listed and cannot be chosen.
 */
function ProjectPicker({ targets, project, target, disabled, onPick, onAdd }: { targets: StartTargets; project: StartProject | null; target: StartTarget | null; disabled: boolean; onPick: (key: string) => void; onAdd: () => void }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button variant="ghost" size="sm" className={CHIP} disabled={disabled} aria-label={t("startPanel.project")} data-start-target={target?.key ?? ""} data-start-project={project?.key ?? ""}>
          {project ? <FolderIcon aria-hidden="true" /> : null}
          <span className="truncate font-medium">{project?.label ?? t("shell.noTarget")}</span>
          <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
        </Button>
      </PopoverTrigger>
      <PopoverContent align="start" className="flex w-(--size-picker-popover) flex-col p-none" data-start-project-menu="true">
        <Command>
          <CommandInput placeholder={t("startPanel.findProject")} />
          <CommandList>
            <CommandEmpty>{t("startPanel.noMatch")}</CommandEmpty>
            {targets.groups.map((group, index) => (
              <div key={group.deviceId} data-start-target-group={group.deviceId}>
                {index > 0 ? <CommandSeparator /> : null}
                <CommandGroup heading={group.connected ? group.deviceLabel : t("startPanel.deviceOffline", { device: group.deviceLabel })}>
                  {group.projects.map((row) => (
                    <CommandItem
                      key={row.key}
                      value={`${group.deviceLabel} ${row.label} ${row.key}`}
                      disabled={row.disabled !== null}
                      onSelect={() => {
                        onPick(row.branches[0]!.key);
                        setOpen(false);
                      }}
                      data-start-target-option={row.branches[0]!.key}
                    >
                      <FolderIcon aria-hidden="true" />
                      <span className="min-w-0 flex-1 truncate">{row.label}</span>
                      {row.key === project?.key ? <CheckIcon aria-hidden="true" className="text-primary" /> : null}
                    </CommandItem>
                  ))}
                </CommandGroup>
              </div>
            ))}
            {/* A folder not listed yet is added from here, whatever the search field holds. */}
            <CommandSeparator alwaysRender />
            <CommandGroup forceMount>
              <CommandItem forceMount value="add-project" onSelect={() => { setOpen(false); onAdd(); }} data-start-add-project-option="true">
                <PlusIcon aria-hidden="true" />
                <span className="min-w-0 flex-1 truncate">{t("startPanel.addProject")}</span>
              </CommandItem>
            </CommandGroup>
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  );
}

/**
 * The branch menu of the chosen project: its main checkout (`기본`), the one in
 * front (`지금`), its other checkouts, and a new branch Hide makes a worktree for.
 */
function BranchPicker({ project, target, currentKey, disabled, onPick }: { project: StartProject; target: StartTarget; currentKey: string | null; disabled: boolean; onPick: (key: string) => void }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const shown = target.kind === "checkout" ? target.branch : "";
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button variant="ghost" size="sm" className={CHIP} disabled={disabled} aria-label={t("startPanel.branch")} data-start-branch={target.key}>
          <GitBranchIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
          <span className="truncate">{shown}</span>
          <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
        </Button>
      </PopoverTrigger>
      <PopoverContent align="start" className="flex w-(--size-picker-popover) flex-col p-none" data-start-branch-menu="true">
        <Command>
          <CommandInput placeholder={t("startPanel.findBranch")} />
          <CommandList>
            <CommandEmpty>{t("startPanel.noMatch")}</CommandEmpty>
            <CommandGroup>
              {project.branches.map((row) => (
                <CommandItem
                  key={row.key}
                  value={`${row.kind === "checkout" ? row.branch : row.label} ${row.key}`}
                  onSelect={() => {
                    onPick(row.key);
                    setOpen(false);
                  }}
                  data-start-target-option={row.key}
                >
                  <GitBranchIcon aria-hidden="true" />
                  <span className="min-w-0 flex-1 truncate">{row.kind === "checkout" ? row.branch : row.label}</span>
                  {row.kind === "checkout" && row.primary ? <span className="text-caption text-muted-foreground">{t("startPanel.mainCheckout")}</span> : null}
                  {row.key === currentKey ? <span className="text-caption text-muted-foreground">{t("startPanel.current")}</span> : null}
                  {row.key === target.key ? <CheckIcon aria-hidden="true" className="text-primary" /> : null}
                </CommandItem>
              ))}
            </CommandGroup>
            {project.worktree ? (
              <>
                <CommandSeparator />
                <CommandGroup forceMount>
                  <CommandItem
                    forceMount
                    value={`new ${project.worktree.key}`}
                    onSelect={() => {
                      onPick(project.worktree!.key);
                      setOpen(false);
                    }}
                    data-start-new-branch="true"
                  >
                    <PlusIcon aria-hidden="true" />
                    <span className="min-w-0 flex-1 truncate">{t("startPanel.newBranch")}</span>
                  </CommandItem>
                </CommandGroup>
              </>
            ) : null}
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  );
}

function StartPanel({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const text = useStartPanel((s) => s.text);
  const setText = useStartPanel((s) => s.setText);
  const chosen = useStartPanel((s) => s.target);
  const request = useStartPanel((s) => s.request);
  const preparing = useStartPanel((s) => s.preparing);
  const failure = useStartPanel((s) => s.failure);
  const rest = useShellStore((s) => s.rest);
  const screen = useUiStore((s) => s.screen);
  const overSettings = useStartPanel((s) => s.overSettings);
  const preset = useStartPanel((s) => s.preset);
  // What is in front is read again on every open; the panel itself lives only while open.
  const frontProjectId = useUiStore((s) => s.overviewOpen || s.screen?.kind === "main" ? s.overview.projectId : null);
  const overviewProjectId = preset?.projectId ?? frontProjectId;
  const targets = useMemo(() => startTargets(rest, screen, t, overSettings, overviewProjectId), [rest, screen, t, overSettings, overviewProjectId]);
  // A pick whose device stops answering drops out of that device's list; the
  // panel keeps showing it, disabled, rather than moving the start elsewhere.
  const held = useRef<{ target: StartTarget; project: StartProject | null } | null>(null);
  const listed = resolveTarget(targets, chosen);
  const lost = chosen !== null && listed?.key !== chosen && held.current?.target.key === chosen && targets.groups.find((group) => group.deviceId === held.current!.target.deviceId)?.connected === false;
  const target: StartTarget | null = lost ? { ...held.current!.target, disabled: "not_connected" } : listed;
  const project = lost ? held.current!.project : projectOf(targets, target);
  useEffect(() => {
    if (!lost && target) held.current = { target, project };
  });
  const own = windowDeviceId(rest?.navigator?.devices);
  const offline = target?.disabled === "not_connected" ? targets.groups.find((group) => group.deviceId === target.deviceId) ?? null : null;
  const worktreeProject = target?.kind === "worktree" ? catalogWorkspaces(rest).find((workspace) => workspace.device_id === target.deviceId && workspace.path === target.repositoryRoot) ?? null : null;
  const initialBase = worktreeProject ? projectBaseBranch(rest, worktreeProject) : null;
  const [worktreeBranch, setWorktreeBranch] = useState("");
  const [worktreeBase, setWorktreeBase] = useState<{ project: string; branch: string } | null>(null);
  const base = worktreeBase && worktreeBase.project === target?.key ? worktreeBase.branch : initialBase?.branch ?? "";
  const [selection, setSelection] = useState<AgentSelection>(() => {
    const start = useShellStore.getState().rest?.ui_state?.agent_start;
    const kind = preset?.agent?.kind ?? preset?.kind;
    return kind ? selectKind(kind, start) : rememberedSelection(start);
  });
  // The agent menu lists (agent, profile) items (PRD agent-profiles-phase2
  // D-01). What the core would pick is shown chosen (D-03) and the item shown
  // is the item started, `default` included (D-02).
  const usage = useShellStore((s) => s.usage);
  const menu = useMemo(() => (target ? startItems(rest, target.deviceId, usage, Date.now(), target.disabled === null) : null), [rest, target, usage]);
  const itemKey = target && selection.kind !== "terminal" ? `${target.deviceId}:${target.workspaceId}:${selection.kind}` : null;
  const asked = preset?.agent?.kind === selection.kind && preset.agent.deviceId === target?.deviceId ? preset.agent.profile : null;
  const preselected = asked !== null ? asked : target && selection.kind !== "terminal" && menu ? preselectedProfile(rest, target.deviceId, target.workspaceId, selection.kind) : BUILT_IN_PROFILE;
  const preselectedItem = menu?.items.some((item) => item.kind === selection.kind && item.profile === preselected) ? preselected : BUILT_IN_PROFILE;
  // The item the menu shows is held for the one target and agent it was shown for, until the operator chooses another or the target
  // or agent changes (I-1.8): Radix gives no change when the item already shown is pressed, so a pick cannot be the only record, and a
  // snapshot that moves the project's choice under an open panel must not move the account the shown item starts (D-02). An item the
  // list no longer holds is replaced by what the menu then shows, which is held in turn. The panel lives only while open, so the next
  // open reads the core again.
  const shown = useRef<{ key: string; profile: string } | null>(null);
  const [, rerender] = useReducer((count: number) => count + 1, 0);
  let profile = preselectedItem;
  if (itemKey && menu && (menu.listed || menu.note !== null)) {
    const held = shown.current;
    if (held?.key !== itemKey || !menu.items.some((item) => item.kind === selection.kind && item.profile === held.profile)) shown.current = { key: itemKey, profile: preselectedItem };
    profile = shown.current!.profile;
  }
  // A machine that keeps profiles starts the item shown, the built-in one included, even with no profile listed: the core would
  // pick again when it starts (D-02, B1). A device whose Hide predates profiles is sent none.
  const profileToSend = menu?.listed && selection.kind !== "terminal" ? profile : null;
  // A model remembered for the agent that the chosen item's list does not have opens on the item's own default (B5); only the
  // core machine's list is read, so a device's choice is never swapped.
  const catalog = target ? startCatalog(rest, selection.kind, target, profile) : null;
  const unlisted = menu?.showLeft === true && target?.deviceId === localDeviceId(rest) && selection.model !== null && catalog?.state === "ready" && !catalog.fromDefault && !catalog.models.includes(selection.model);
  const effective: AgentSelection = unlisted ? { ...selection, model: null } : selection;
  const surface = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  const previous = useRef<HTMLElement | null>(document.activeElement instanceof HTMLElement ? document.activeElement : null);
  const working = request !== null;
  const tray = useComposerTray(START_TRAY);
  // A machine whose own Hide dials this core takes files from its own screen alone (`Device.dials_in`).
  const takesFiles = rest?.navigator?.devices?.some((device) => device.id === target?.deviceId && device.dials_in) !== true;
  const noFiles = takesFiles ? null : t("startPanel.noFiles", { device: targets.groups.find((group) => group.deviceId === target?.deviceId)?.deviceLabel ?? "" });
  /** What takes a dropped, pasted or picked file now: nothing while a start is under way, or for a machine that takes none. */
  const attachTo = working || !takesFiles ? null : tray;
  const [caret, setCaret] = useState(0);
  const write = useComposerWrite(field, text, caret, setText, setCaret);
  // A new worktree does not exist yet. Its primary checkout can differ from the chosen base.
  const place = target && !target.disabled && (!chosen || chosen === target.key) && !working
    ? { device: target.deviceId, root: target.kind === "checkout" ? target.checkoutPath : target.repositoryRoot }
    : null;
  const at = place ? startMentionAt(text, caret) : null;
  const index = useMentionAnswer(place, at?.search ?? null, true);
  const searchPending = !index || (index.indexing && !index.unavailable);
  const files = useMemo(() => index?.files.filter(isStartPath) ?? [], [index]);
  const paths = useComposerMenus({
    text, caret, projects: false, commands: null, mentions: null,
    files,
    browse: {
      at,
      heading: index?.truncated ? t("startPanel.partialPaths") : t("startPanel.paths"),
      empty: index?.unavailable ? t("documents.filesUnavailable", { reason: readFailureText(index.unavailable, t) })
        : searchPending ? t("common.loading") : index.truncated ? t("startPanel.partialPaths") : t("startPanel.noMatch"),
      enter: (folder) => { if (at) write(enterFolder(text, at, folder)); },
    },
    onCommand: () => {},
    onMention: () => {},
    onFile: (word, file) => write(pickWords(text, word, fileWords(file))),
  });
  useRequestMentionIndex(actions.requestFileIndex, place, paths.menuOpen && at ? at.search : null, index, true);

  const dismiss = () => {
    useStartPanel.getState().close();
    restoreFocus(previous.current);
  };
  useEscapeLayer(true, dismiss);
  useEffect(() => {
    field.current?.focus();
  }, []);
  // A press outside closes, except inside the menus the panel opened: they render in their own portal.
  useEffect(() => {
    const onPointerDown = (event: PointerEvent) => {
      const at = event.target;
      if (!(at instanceof Element)) return;
      if (surface.current?.contains(at) || at.closest("[data-radix-popper-content-wrapper]")) return;
      useStartPanel.getState().close();
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    return () => document.removeEventListener("pointerdown", onPointerDown, true);
  }, []);

  // A file still read in, or one that cannot go, holds the start, so none goes missing from it unseen.
  const filesReady = tray.files.length === 0 || (takesFiles && traySendable(tray.files) !== null);
  const canStart = filesReady && target !== null && target.disabled === null && selection.kind !== "terminal" && !working && (target.kind !== "worktree" || (worktreeProject !== null && branchProblem(worktreeBranch) === null));
  // A device with no project has nothing to start in: Add a project takes the start's place. The project menu ends in the same Add.
  const addProject = () => {
    useStartPanel.getState().close();
    actions.openAddProject(targets.frontDeviceId);
  };
  const start = () => {
    const files = tray.outgoing();
    if (!canStart || !target || selection.kind === "terminal" || !files) return;
    const id = startRequestId();
    if (files.length === 0) return send(id, target, selection.kind, text.trim() || null);
    // The files go up first and come back as the words that name them where the agent starts; only then is there a start to send.
    useStartPanel.getState().prepare(id);
    void attachedWords(target.deviceId, text.trim(), files).then((words) => {
      if ("text" in words) send(id, target, selection.kind, words.text.trim());
      else useStartPanel.getState().fail({ message: inputRefusal(words.refused, t) });
    });
  };
  // An open that asked to stay (from the Overview's work map) leaves the screen where it is when the start goes.
  const stay = useStartPanel((s) => s.stay);
  const send = (id: string, target: StartTarget, provider: ProviderKind, prompt: string | null) => {
    const launch = launchToSend(effective, catalog);
    // A start on a paired computer is that computer's own work (PRD device-connect-iroh D-59, D-73, B64): its own screen makes it and
    // shows it, and the window moves to that computer's tile. The panel keeps its words until that computer says the start went; one
    // that could not be handed (no screen of it drawn here) does not go at all, never as this computer's work there.
    const handed = actions.openComputerWork(target.deviceId, startWork(target, { request: id, provider, launch, prompt, profile: profileToSend, branch: worktreeBranch.trim(), base: base || null }));
    if (handed !== "not_paired") {
      const device = targets.groups.find((group) => group.deviceId === target.deviceId)?.deviceLabel ?? target.deviceId;
      if (handed === "handed") useStartPanel.getState().handOff(id, target.key, device);
      else useStartPanel.getState().fail({ key: "startPanel.handOff.needsScreen", values: { device } });
      return;
    }
    useStartPanel.getState().begin(id, target.kind === "worktree" ? "worktree_create" : "agent_start", !stay);
    if (target.kind === "worktree") {
      actions.createWorktree({ requestId: id, deviceId: target.deviceId, repositoryRoot: target.repositoryRoot, branch: worktreeBranch.trim(), baseBranch: base || null, agentKind: provider, launch, prompt, purpose: null, profile: profileToSend, ...(stay ? { present: false } : {}) });
      return;
    }
    actions.startAgent({
      target: { checkoutPath: target.checkoutPath },
      deviceId: target.deviceId,
      provider,
      launch,
      prompt,
      requestId: id,
      profile: profileToSend,
      ...(stay ? { present: false } : {}),
    });
  };

  return (
    // A modal drawn by hand rather than through Dialog: it marks itself as one, so its pickers stand a step above it.
    <ModalSurface>
      <FileDropZone
        ref={surface}
        tray={attachTo}
        role="dialog"
        aria-label={t("commands.start_agent")}
        data-start-panel="true"
        data-modal-surface="true"
        className="fixed left-1/2 top-(--size-settings-sheet-window-inset) z-50 flex w-(--size-search-sheet-w) max-w-[calc(100%-var(--spacing-xxl))] -translate-x-1/2 flex-col overflow-hidden rounded-lg border border-border bg-popover text-body text-popover-foreground shadow-modal data-file-drop:border-ring dark:shadow-overlay"
      >
        <div className="flex min-w-0 flex-wrap items-center gap-xxs px-sm pt-sm" data-start-where="true">
          {target && target.deviceId !== own ? <DeviceChip variant="remote" label={targets.groups.find((group) => group.deviceId === target.deviceId)?.deviceLabel ?? ""} /> : null}
          <ProjectPicker targets={targets} project={project} target={target} disabled={working || targets.groups.length === 0} onPick={(key) => useStartPanel.getState().setTarget(key)} onAdd={addProject} />
          {project && target ? <span aria-hidden="true" className="text-caption text-muted-foreground">›</span> : null}
          {project && target && target.kind !== "worktree" ? (
            <BranchPicker project={project} target={target} currentKey={targets.currentKey} disabled={working} onPick={(key) => useStartPanel.getState().setTarget(key)} />
          ) : null}
          {project && target?.kind === "worktree" ? (
            <span className="flex min-w-0 items-center gap-xs" data-start-worktree="true">
              <Input
                value={worktreeBranch}
                disabled={working}
                placeholder={t("startPanel.newBranchName")}
                onChange={(event) => setWorktreeBranch(event.target.value)}
                aria-label={t("workspace.branch")}
                aria-invalid={worktreeBranch !== "" && branchProblem(worktreeBranch) !== null}
                className="h-(--size-control-sm) w-(--size-start-branch-field) text-caption"
                data-start-branch-name="true"
              />
              <span className="text-caption text-muted-foreground">{t("startPanel.from")}</span>
              <Select value={base} disabled={working || !worktreeProject} onValueChange={(branch) => setWorktreeBase({ project: target.key, branch })}>
                <SelectTrigger size="sm" aria-label={t("projectSettings.base")} className="w-auto min-w-0"><SelectValue /></SelectTrigger>
                <SelectContent>{worktreeProject?.branches?.map((branch) => <SelectItem key={branch} value={branch}>{branch}</SelectItem>)}</SelectContent>
              </Select>
              <Hint label={t("startPanel.cancelNewBranch")}>
                <Button variant="ghost" size="icon-xs" disabled={working} aria-label={t("startPanel.cancelNewBranch")} onClick={() => useStartPanel.getState().setTarget(project.branches[0]!.key)} data-start-cancel-new-branch="true"><XIcon /></Button>
              </Hint>
            </span>
          ) : null}
        </div>
        {target?.kind === "worktree" && worktreeBranch && branchProblem(worktreeBranch) ? <p role="alert" className="px-md pt-xs text-caption text-destructive">{t(branchProblem(worktreeBranch)!)}</p> : null}
        {target?.kind === "worktree" && initialBase?.missing ? <p className="px-md pt-xs text-caption text-warning">{t("projectSettings.branchMissing", { branch: initialBase.missing, fallback: initialBase.branch })}</p> : null}
        {tray.files.length > 0 ? (
          <ul className="flex min-w-0 flex-wrap gap-sm px-md pt-sm pb-xs" data-start-attachments={tray.files.length}>
            {tray.files.map((file) => <AttachmentTile key={file.id} name={file.name} size={file.size} preview={file.preview} state={file.state} read={file.read} onRemove={working ? undefined : () => tray.remove(file.id)} />)}
          </ul>
        ) : null}
        {noFiles && tray.files.length > 0 ? <p role="status" className="px-md pt-xs text-caption text-warning" data-start-no-files="true">{noFiles}</p> : null}
        <Textarea
          ref={field}
          bare
          // What the files went up with is what starts: nothing written meanwhile would be in it.
          readOnly={preparing}
          rows={1}
          value={text}
          autoComplete="off"
          spellCheck={false}
          aria-label={t("shell.firstInstruction")}
          placeholder={t("shell.instructionPrompt")}
          data-start-text="true"
          className="field-sizing-content max-h-(--size-start-text-max) min-h-(--size-control-lg) overflow-y-auto px-md pt-xs pb-sm"
          aria-autocomplete={paths.menuIds ? "list" : undefined}
          aria-controls={paths.menuIds?.list}
          aria-activedescendant={paths.menuIds?.option ?? undefined}
          onBlur={(event) => {
            // Leaving the field for a target picker ends this search, including an Escape dismissal.
            if (surface.current?.contains(event.relatedTarget)) setCaret(0);
          }}
          onPaste={(event) => pasteFiles(attachTo, event)}
          onSelect={(event) => setCaret(event.currentTarget.selectionStart)}
          onChange={(event) => {
            setCaret(event.currentTarget.selectionStart);
            setText(event.currentTarget.value);
          }}
          onKeyDown={(event) => {
            if (composingKey(event)) return;
            paths.onKeyDown(event);
            if (event.defaultPrevented || event.key !== "Enter" || event.shiftKey) return;
            event.preventDefault();
            // An empty menu can still be waiting for its first reply. A failed search is finished.
            if (!event.repeat && (!paths.menuOpen || (paths.menuEmpty && !searchPending))) start();
          }}
        />
        <Popover open={paths.menuOpen} onOpenChange={paths.onMenuOpenChange}>
          <PopoverAnchor virtualRef={surface} />
          {paths.menu ? (
            <PopoverContent
              side="bottom"
              sideOffset={DESK_MENU_GAP}
              className={DESK_MENU_PANEL}
              onOpenAutoFocus={(event) => event.preventDefault()}
              onCloseAutoFocus={(event) => event.preventDefault()}
              onInteractOutside={(event) => { if (event.target === field.current) event.preventDefault(); }}
            >
              {paths.menu}
            </PopoverContent>
          ) : null}
        </Popover>
        {failure ? (
          <p role="alert" data-start-failure="true" data-core-error={"code" in failure ? failure.code : undefined} className="whitespace-pre-line break-words px-md pb-xs text-caption text-destructive">
            {"values" in failure ? t(failure.key, failure.values) : "key" in failure ? t(failure.key) : failure.message}
            {"line" in failure && failure.line ? <QuotedLine line={failure.line} /> : null}
          </p>
        ) : null}
        {offline ? (
          <p role="status" data-start-offline={offline.deviceId} className="flex flex-wrap items-center gap-xs px-md pb-xs text-caption text-muted-foreground">
            {t("startPanel.deviceOffline", { device: offline.deviceLabel })}
            <Button variant="text" size="inline" onClick={() => actions.retryDevice(offline.deviceId)} data-start-reconnect={offline.deviceId}>{t("sidebar.reconnect")}</Button>
          </p>
        ) : null}
        <div className="flex min-w-0 items-center gap-xs px-sm pt-xs pb-sm" data-start-who="true">
          <AttachFiles tray={tray} className="text-muted-foreground" disabled={attachTo === null} hint={noFiles ?? undefined} onPicked={() => field.current?.focus()} />
          <AgentPicker
            variant="ghost"
            actions={actions}
            value={effective}
            catalog={catalog}
            onChange={setSelection}
            items={
              menu
                ? {
                    list: menu.items,
                    profile,
                    showLeft: menu.showLeft,
                    note: menu.note === "offline" ? t("startPanel.deviceOffline", { device: targets.groups.find((group) => group.deviceId === target?.deviceId)?.deviceLabel ?? "" }) : menu.note === "unsupported" ? t("agentProfiles.unsupported") : null,
                    onItem: (item) => {
                      setSelection(selectKind(item.kind, useShellStore.getState().rest?.ui_state?.agent_start));
                      if (target) shown.current = { key: `${target.deviceId}:${target.workspaceId}:${item.kind}`, profile: item.profile };
                      rerender();
                    },
                  }
                : undefined
            }
            disabled={working}
            kindNote={
              /* The provider probe describes the core machine, never a remote target's login (B23, B37). */
              target?.deviceId === localDeviceId(rest) && notSignedIn(selection.kind, rest?.status?.background_ai?.providers) ? (
                <span className="flex shrink-0 items-center [&>span]:text-caption" data-start-not-signed-in={selection.kind}>
                  <Status tone="warn">{t("firstRun.tile.notSignedIn")}</Status>
                </span>
              ) : null
            }
          />
          <span className="flex-1" />
          {target === null && !working ? (
            <Button size="default" onClick={addProject} data-start-add-project="true">
              <PlusIcon aria-hidden="true" />
              {t("firstRun.home.addProject")}
            </Button>
          ) : (
            <Button size="default" disabled={!canStart} onClick={start} data-start-submit="true">
              {working ? t("shell.starting") : t("common.start")}
              {working ? null : <span aria-hidden="true" className="opacity-(--opacity-dimmed)">⏎</span>}
            </Button>
          )}
        </div>
      </FileDropZone>
    </ModalSurface>
  );
}
