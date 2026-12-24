// The real area and pane renderers, with bounded read-only fixtures for the
// focus depth and rounded-card visual comparison. Native pages are verified in the app.
import { useEffect, useMemo } from "react";
import { createActions } from "../actions";
import { AgentAreas } from "../AgentAreas";
import { createAreaTree, type AreaAdapter } from "../AreaTree";
import { TooltipProvider } from "../components/ui/tooltip";
import { RemotePaneCanvas } from "../PaneGrid";
import { PairLayer } from "../PairLayer";
import type { RemoteView } from "../remote";
import type { AgentLayoutSnapshot } from "../generated/snapshot";
import type { AgentRow, Checkout, EditorDocumentSnapshot, EditorTabSnapshot, PaneLayout, PaneRow, SnapshotRest, Tab, ViewDisplaySnapshot, ViewLayoutSnapshot } from "../snapshot";
import { useShellStore } from "../store";
import { applyTerminalTheme, feedChunks, focusTerminal } from "../terminals";
import { useUiStore } from "../ui";
import { DisplayTab, ViewAreas } from "../ViewAreas";
import { installKeyboardOwner, noteKeyboardOwner, useKeyboardOwner } from "../viewFocus";
import { VIEW_WORDS } from "../viewLayout";
import { emptyScope, legacyRest } from "../../test/legacyAgentScope";
import { blankCheckout, blankDevice, blankPane, blankWorkspace, blankWorkspaceView } from "../blankRows";

const Tree = createAreaTree<ViewDisplaySnapshot>("view");
const CONTENT = "# 한글 노트\n\n현재 입력을 받는 영역만 강조합니다.\n다른 영역의 원래 선택과 내용은 읽을 수 있습니다.\n\nfixture % echo 한글 확인\n한글 확인";

const CLAUDE_FRAME = "\x1b[?1049l" + [
  "> 터미널 칸 포커스를 테두리 말고 깊이로 보여 줘",
  "",
  "\x1b[33m*\x1b[0m PaneView.tsx 를 읽었어요. 지금은 쓰는 칸에",
  "  라임 테두리를 두르고 있어요.",
  "",
  "  \x1b[32m●\x1b[0m Read web/src/PaneView.tsx",
  "  \x1b[32m●\x1b[0m Read docs/ui-behavior/views.md",
  "",
  "\x1b[33m*\x1b[0m 테두리 div 를 안 쓰는 칸에 덮는 막으로",
  "  바꾸려고 해요.",
  "",
  "  Edit web/src/PaneView.tsx ?",
  "  \x1b[7m > 1. Yes \x1b[0m",
  "    2. Yes, and don't ask again",
  "    3. No, and tell Claude what to do",
  "",
  " ",
].join("\r\n");

const SHELL_ONE_FRAME = "\x1b[?1049l" + [
  "\x1b[32m➜\x1b[0m \x1b[36mhide\x1b[0m \x1b[34mgit:(\x1b[31mmain\x1b[34m)\x1b[0m pnpm --dir web test pane",
  "  \x1b[32m✓\x1b[0m PaneFocusDepth (3 tests) 184ms",
  "  \x1b[32m✓\x1b[0m paneNavigation (5 tests)  32ms",
  "",
  "  Test Files  \x1b[32m2 passed\x1b[0m (2)",
  "\x1b[32m➜\x1b[0m \x1b[36mhide\x1b[0m \x1b[34mgit:(\x1b[31mmain\x1b[34m)\x1b[0m ",
].join("\r\n");

const SHELL_TWO_FRAME = "\x1b[?1049l" + [
  "\x1b[32m➜\x1b[0m \x1b[36mhide\x1b[0m \x1b[34mgit:(\x1b[31mmain\x1b[34m)\x1b[0m node scripts/check-design-contract.mjs",
  "  web token contract ok",
  "  Text contrast holds: Neutral and Hide, Dark and Light.",
  "  agent logos ok: 5 bundled, 2 existing, 6 adapters",
  "  ui parts ok: none above baseline",
  "\x1b[32m➜\x1b[0m \x1b[36mhide\x1b[0m \x1b[34mgit:(\x1b[31mmain\x1b[34m)\x1b[0m ",
].join("\r\n");

function utf8Base64(text: string): string {
  const bytes = new TextEncoder().encode(text);
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary);
}

function makePane(id: string, title: string, identity: string | null, device = "local"): PaneRow {
  return { ...blankPane(),
    id, device_id: device, device_pane_id: id, engine_label: id, terminal_title: title,
    cwd: "~/projects/hide", status_code: identity ? "approval" : "idle",
    requires_close_confirmation: false, requires_close_status_check: false, identity_label: identity,
  };
}

function ViewAreasPanel({ workspaceId, owner, actions, kind = "file" }: { workspaceId: string; owner: ReturnType<typeof useKeyboardOwner>; actions: ReturnType<typeof createActions>; kind?: "file" | "browser" }) {
  const layout = useMemo<ViewLayoutSnapshot>(() => {
    const area = (id: string) => ({
      id,
      active: `${id}-1`,
      displays: (kind === "browser"
        ? [{ id: `${id}-1`, label: "localhost:3000", kind: "browser", state: "open", tab_id: null, preview: false, path: "http://localhost:3000" }]
        : ["한글 노트.md", "검증 결과.md"].map((label, i) => ({
            id: `${id}-${i + 1}`, label, kind: "file", state: "open", tab_id: null, preview: false, path: `/fixture/${label}`,
          }))) as ViewDisplaySnapshot[],
    });
    return {
      root: workspaceId === "fixture"
        ? { split: { id: "s1", axis: "row", ratio: 0.5, first: { area: area("a1") }, second: { area: area("a2") } } }
        : { area: area("v1") },
      active_area: workspaceId === "fixture" ? "a1" : "v1",
      display_count: workspaceId === "fixture" ? 4 : kind === "browser" ? 1 : 2,
      limits: { areas: 6, depth: 5, displays: 64 },
    };
  }, [workspaceId, kind]);
  const adapter: AreaAdapter<ViewDisplaySnapshot> = {
    words: VIEW_WORDS,
    keyboardArea: owner.kind === "view" && owner.workspace === workspaceId ? owner.areaId : null,
    label: (item) => item.label,
    sameContent: (a, b) => a.path === b.path,
    tab: (item, interaction) => <DisplayTab display={item} interaction={interaction} actions={actions} />,
    body: (item) => item.kind === "browser" ? (
      <div className="flex min-h-0 min-w-0 flex-1 flex-col bg-background">
        <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border bg-card px-sm text-caption text-muted-foreground">
          <span className="min-w-0 flex-1 truncate rounded-sm border border-border bg-background px-sm py-xxs font-mono text-foreground">{item.path}</span>
        </div>
        <div className="relative min-h-0 min-w-0 flex-1 bg-background" data-browser-slot={item.id} />
      </div>
    ) : <textarea aria-label="Readable Korean content" readOnly value={CONTENT} className="min-h-0 min-w-0 flex-1 resize-none bg-background p-sm font-mono text-caption text-foreground outline-none" />,
    empty: () => null, floating: (item) => item.label,
    menu: () => [], runMenu: () => {}, focus: () => {}, focusArea: () => {}, move: () => {}, split: () => {}, resize: () => {}, newTab: () => {},
    newTabLabel: "New tab", tabListLabel: "View tabs", actionsLabel: "View actions",
  };
  return <Tree layout={layout} adapter={adapter} />;
}

const ASKED = ["테두리를 더 얇게 할까요, 색만 흐리게 할까요?", "밝은 테마도 이번에 같이 바꿀까요?"] as const;

function PaneFocusDemo({ state }: { state: "split" | "arrive" | "ask" | "ask-elsewhere" | "beside-view" | "beside-view-focused" | "beside-page" | "zoomed" | "device" | "focus-mode" | "focus-mode-view-focused" }) {
  const owner = useKeyboardOwner();
  const actions = useMemo(() => createActions(() => true), []);
  const zoomed = state === "zoomed";
  const focusMode = state === "focus-mode" || state === "focus-mode-view-focused";
  const withView = state === "beside-view" || state === "beside-view-focused" || state === "beside-page" || focusMode;
  const viewFocused = state === "beside-view-focused" || state === "focus-mode-view-focused";
  const isDevice = state === "device";
  // The agent's pane asks two questions, with the keyboard in it or, `ask-elsewhere`, in the pane beside it.
  const asking = state === "ask" || state === "ask-elsewhere";

  const p1 = useMemo(() => makePane("focus-p1", "Claude Code", "포커스 테두리 손보기", isDevice ? "mac-mini" : "local"), [isDevice]);
  const p2 = useMemo(() => makePane("focus-p2", "zsh ~/projects/hide", null, isDevice ? "mac-mini" : "local"), [isDevice]);
  const p3 = useMemo(() => makePane("focus-p3", "zsh ~/projects/hide", null, isDevice ? "mac-mini" : "local"), [isDevice]);

  const tabId = "focus-t1";
  const tab = useMemo<Tab>(() => ({
    id: tabId,
    workspace_id: "ws-focus",
    checkout_id: "c-focus",
    label: "Claude · 포커스",
    empty: false,
    delegated: false,
    panes: [p1, p2, p3],
    sidebar: { number: 1, manual_name: null, named_by_operator: false, focused_pane_id: p1.id, program: null }, agent: null,
  }), [p1, p2, p3]);

  const checkout = useMemo<Checkout>(() => ({ ...blankCheckout(),
    id: "c-focus",
    workspace_id: "ws-focus",
    label: "hide",
    path: "/fixture/hide",
    branch: "main",
    purpose: null,
    is_worktree: false,
    exists: true,
    has_panes: true,
    pull_request: null,
    active_tab_id: tabId,
    strip: [
      { id: "s1", kind: "engine", source_id: tabId, label: "Claude · 포커스", preview: false, agent_identity: null },
      { id: "s2", kind: "engine", source_id: "focus-t2", label: "hide", preview: false, agent_identity: null },
      { id: "s3", kind: "engine", source_id: "focus-t3", label: "봇 방", preview: false, agent_identity: null },
    ],
    next_tab_label: "4",
    tabs: [tab],
    agent_scope: emptyScope(),
  }), [tab]);

  const agentLayout = useMemo<AgentLayoutSnapshot>(() => ({
    root: { area: { id: "a1", active: tabId, displays: [{ id: tabId, focused: 0 }, { id: "focus-t2", focused: 0 }, { id: "focus-t3", focused: 0 }] } },
    active_area: "a1",
    canvases: {},
    group_id: null,
    groups: [], start_receipts: [], can_undo_group: false, waiting: 0,
    drafts: [],
    limits: { areas: 6, depth: 3, displays: 64 },
    display_count: 3,
  }), []);

  const paneLayout = useMemo<PaneLayout>(() => ({
    workspace_id: "ws-focus",
    tab_id: tabId,
    focused_pane_id: p1.id,
    zoomed,
    root: {
      type: "split",
      direction: "right",
      ratio: 0.54,
      first: { type: "pane", pane_id: p1.id },
      second: {
        type: "split",
        direction: "down",
        ratio: 0.5,
        first: { type: "pane", pane_id: p2.id },
        second: { type: "pane", pane_id: p3.id },
      },
    },
  }), [p1.id, p2.id, p3.id, zoomed]);

  const remoteView = useMemo<RemoteView>(() => ({
    workspace: { ...blankWorkspace(), id: "ws-focus", path: "/fixture/hide", device_id: "mac-mini", label: "hide", registered: true, temporary: false, pinned: false, agent_scope: emptyScope(), inactive_checkouts: { expanded: false, checkout_ids: [] }, checkouts: [checkout] },
    checkout,
    tab,
    focusedPaneId: p1.id,
    layout: {
      workspace_id: "ws-focus",
      tab_id: tabId,
      focused_pane_id: p1.id,
      zoomed: false,
      frames: [
        { pane_id: p1.id, x: 0, y: 0, width: 0.54, height: 1 },
        { pane_id: p2.id, x: 0.54, y: 0, width: 0.46, height: 0.5 },
        { pane_id: p3.id, x: 0.54, y: 0.5, width: 0.46, height: 0.5 },
      ],
    },
  }), [checkout, tab, p1.id, p2.id, p3.id]);

  useEffect(() => {
    const claudeAgent = {
      pane_id: p1.id, agent_kind: "claude", status_code: "approval", mark: "turn", identity_label: "포커스 테두리 손보기",
      letters_waiting: 0, notices_waiting: 0, letters_reason: null,
      state: { working: false, mark_tone: { read: false } },
      ...(asking ? { status_code: "question", open_asks: { session: { device_id: "local", agent: "claude", session_id: "gallery-ask" }, items: ASKED.map((text, index) => ({ id: `ask-${index}`, text, at_unix_ms: Date.now() - 180_000 })) } } : {}),
    } as unknown as AgentRow;
    const rest = legacyRest({
      navigator: {
        focused_device_id: "local",
        focused_checkout_id: checkout.id,
        devices: [
          { ...blankDevice(), id: "local", kind: "local", label: "This Mac", state: "local", message: null, ssh_alias: null, agent_count: 1, test: null, agent_scope: emptyScope() },
          ...(isDevice ? [{ ...blankDevice(), id: "mac-mini", kind: "ssh", label: "Mac mini", state: "connected", ssh_alias: "mini", agent_count: 1 }] : []),
        ],
        workspaces: [{ ...blankWorkspace(), id: "ws-focus", path: "/fixture/hide", device_id: "local", label: "hide", registered: true, temporary: false, pinned: false, agent_scope: emptyScope(), inactive_checkouts: { expanded: false, checkout_ids: [] }, checkouts: [checkout] }],
      },
      pane_layouts: [paneLayout],
      terminal: {
        panes: [p1, p2, p3].map((row) => ({ pane_id: row.id, transport_state: "connected", exit_code: null, closed: false, transport_message: null, transport_generation: 1, transport_attempt: 0, transport_last_attempt_at_unix_ms: null, transport_exit_category: null, transport_retry_decision: "none" })),
        headers: asking ? { [p1.id]: { working: false, notice: null, progress: null, request: { text: "포커스 테두리 색과 두께 다시 보기", images: 0 }, band: { kind: "answer", reason: ASKED[0], since_unix_ms: Date.now() - 180_000, action: null, more: 0 } } } : {},
      },
      workspace_view: { ...blankWorkspaceView(),
        device_id: "local", path: "/fixture/hide", open: withView,
        tray: { tab_id: tabId, shown: withView, count: 2, floats: false, ...(focusMode ? { pair: { tab_id: tabId, pane_id: p1.id, alone: false, folded: [], shown: 0 } } : {}) },
        ...(focusMode ? {
          pair_mode: { on: true, ratio: 0.5 },
          layout: {
            root: { area: { id: "v1", active: "d1", displays: [
              { id: "d1", label: "한글 노트.md", kind: "file", state: "open", tab_id: "et1", preview: false, committed: null, reason: null, path: "/fixture/hide/한글 노트.md" },
              { id: "d2", label: "검증 결과.md", kind: "file", state: "open", tab_id: "et2", preview: false, committed: null, reason: null, path: "/fixture/hide/검증 결과.md" },
            ] } },
            active_area: "v1",
            display_count: 2,
            limits: { areas: 6, depth: 3, displays: 32 },
          },
        } : {}),
        tool: null, document_width: null, explorer: false, panel_width: null,
        lane_called: 0, lane_calls: 0, lane_called_side: "view", agent_layout: agentLayout,
      },
    }, [claudeAgent]);
    const editorTabs: EditorTabSnapshot[] = focusMode ? [
      { id: "et1", device_id: "local", workspace_id: "ws-focus", checkout_id: checkout.id, path: "/fixture/hide/한글 노트.md", label: "한글 노트.md", kind: "file", diff_committed: null, markdown_live: false, wrap: true, dirty: false, preview: false },
      { id: "et2", device_id: "local", workspace_id: "ws-focus", checkout_id: checkout.id, path: "/fixture/hide/검증 결과.md", label: "검증 결과.md", kind: "file", diff_committed: null, markdown_live: false, wrap: true, dirty: false, preview: false },
    ] : [];
    const editorDocs: Record<string, EditorDocumentSnapshot> = focusMode ? {
      et1: { path: "/fixture/hide/한글 노트.md", language: "markdown", document_kind: "markdown", contents_utf8: CONTENT, revision: "sha256:0", dirty: false, readonly_reason: null, conflict: null, save: null },
    } : {};
    useShellStore.setState({ agents: [claudeAgent], focusedPaneId: p1.id, rest: rest as unknown as SnapshotRest, ...(focusMode ? { editor: { tabs: editorTabs, active_tab_id: "et1", document: null, archive_detail: null, opening: [] }, documents: editorDocs } : {}) });
    useUiStore.setState({ screen: { kind: "workspace" } as never, overviewOpen: false, paneConversation: null });

    const frame = requestAnimationFrame(() => {
      applyTerminalTheme();
      feedChunks([
        { pane_id: p1.id, bytes_base64: utf8Base64(CLAUDE_FRAME) },
        { pane_id: p2.id, bytes_base64: utf8Base64(SHELL_ONE_FRAME) },
        { pane_id: p3.id, bytes_base64: utf8Base64(SHELL_TWO_FRAME) },
      ]);
      if (viewFocused) {
        noteKeyboardOwner({ kind: "view", workspace: checkout.id, areaId: "v1" });
      } else {
        const keyboard = state === "ask-elsewhere" ? p2.id : p1.id;
        focusTerminal(keyboard);
        noteKeyboardOwner({ kind: "pane", workspace: checkout.id, paneId: keyboard });
        // Arrived at from the sidebar or Ctrl+Tab: the keyboard pane rings once (reload to see it again).
        if (state === "arrive") useUiStore.getState().setArrival(p1.id);
      }
    });
    return () => cancelAnimationFrame(frame);
  }, [checkout, tab, paneLayout, agentLayout, p1, p2, p3, withView, viewFocused, isDevice, focusMode, asking, state]);

  if (focusMode) {
    return (
      <div data-gallery-scene="area-focus" data-gallery-state={state} data-workspace-screen={checkout.id} className="relative flex h-full min-h-0 min-w-0 bg-pane-canvas text-foreground">
        <PairLayer checkout={checkout} paneId={p1.id} alone={false} paneWidth={640} covered={false} actions={actions} />
        <div className="absolute bottom-0 right-0 top-(--size-tab-strip) z-20 flex min-h-0 w-1/2 flex-col border-l border-border bg-pane-canvas">
          <ViewAreas actions={actions} />
        </div>
      </div>
    );
  }

  return (
    <div data-gallery-scene="area-focus" data-gallery-state={state} data-workspace-screen={checkout.id} className="flex h-full min-h-0 min-w-0 bg-pane-canvas text-foreground">
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        {isDevice ? <RemotePaneCanvas view={remoteView} connected actions={actions} /> : <AgentAreas checkout={checkout} actions={actions} />}
      </div>
      {withView ? (
        <div className="flex min-h-0 w-(--size-lane-ideal) shrink-0 flex-col border-l border-border bg-pane-canvas">
          <ViewAreasPanel workspaceId={checkout.id} owner={owner} actions={actions} kind={state === "beside-page" ? "browser" : "file"} />
        </div>
      ) : null}
    </div>
  );
}

export function AreaFocusScene({ theme, palette = "neutral", state }: { theme: "light" | "dark"; palette?: "neutral" | "hide"; state?: string }) {
  const owner = useKeyboardOwner();
  const actions = useMemo(() => createActions(() => {}), []);
  useEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
    document.documentElement.classList.toggle("palette-hide", palette === "hide");
    const remove = installKeyboardOwner();
    if (!state) noteKeyboardOwner({ kind: "view", workspace: "fixture", areaId: "a1" });
    return remove;
  }, [theme, palette, state]);

  if (state === "split" || state === "arrive" || state === "ask" || state === "ask-elsewhere" || state === "beside-view" || state === "beside-view-focused" || state === "beside-page" || state === "zoomed" || state === "device" || state === "focus-mode" || state === "focus-mode-view-focused") {
    return <TooltipProvider><PaneFocusDemo state={state} /></TooltipProvider>;
  }
  return (
    <TooltipProvider>
      <div data-gallery-scene="area-focus" data-workspace-screen="fixture" className="flex h-full bg-pane-canvas text-foreground">
        <ViewAreasPanel workspaceId="fixture" owner={owner} actions={actions} />
      </div>
    </TooltipProvider>
  );
}
