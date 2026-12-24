// The right lane (PRD right-lane B25; PRD lane-two-columns D-12) in the
// production Workspace over invented local data: each `state` the design
// boards drew, from the closed rail to a narrow window whose lane stacks its
// two columns over Agent Views; the rail has no Mission icon, missions being the page's
// mission screen (PRD mission-screen B18). The Project tool draws its
// week empty, partly filled and filled (PRD project-panel-results B21).
// `outside` and `focus-outside` put an image pasted into a terminal in front
// of a file under the home folder, on the usual screen and in focus mode, so
// the desk's Expand and both names are drawn as the operator meets them.
// `pane-list` and `focus-pane-list` draw the list beside the desk (operator
// decision 2026-12-11, mockup ⑤): a tab of two agents, the one in use open
// with its Views, mission, children and pull requests, the other folded, and a
// file the operator opened, on the usual screen and in focus mode.
// `session-tab` and `focus-session-tab` add a session that agent started, open
// as the desk's tab in front. No daemon is used.
import { useLayoutEffect, useMemo } from "react";
import { createActions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import { Sidebar } from "../sidebar";
import type { EditorDocumentSnapshot, EditorTabSnapshot, LayoutNode, ViewDisplaySnapshot } from "../snapshot";
import { useShellStore, type DirectoryList, type Documents } from "../store";
import { TitleRow } from "../TitleRow";
import { useUiStore } from "../ui";
import type { Tool, WorkspaceView } from "../workspace";
import { WorkspaceScreen } from "../WorkspaceScreen";
import { hideAiSceneProject } from "./HideAiScene";
import { missionFixture } from "./MissionScene";
import { landingTaskTitles, landingUsage, partialWeek } from "./landingSceneData";
import { memorySceneProject } from "./MemoryScene";
import { REFERENCE_FOLDS, sidebarScene } from "./sceneData";
import { sceneParams, type SceneParams } from "./SidebarScene";
import { blankWorkspaceView } from "../blankRows";

const STATES = ["closed", "overlay", "explorer-overlay", "explorer-only", "expanded", "project", "project-partial", "project-empty", "memory", "changes", "narrow", "outside", "focus-outside", "seven-panes", "pane-list", "focus-pane-list", "session-tab", "focus-session-tab"] as const;
type LaneState = (typeof STATES)[number];
/** `documents`: the checkout has views and the viewing column shows them; `tool`: the tool column; `explorer`: the file tree in the viewing column's list column (mission-152). */
type Lane = { tool: Tool | null; documents: boolean; expanded: boolean; explorer?: boolean };

const LANES: Record<LaneState, Lane> = {
  closed: { tool: null, documents: true, expanded: false },
  overlay: { tool: null, documents: true, expanded: false },
  "explorer-overlay": { tool: null, documents: true, expanded: false, explorer: true },
  // An empty desk beside the tree: where a file opens (decision ㄱ).
  "explorer-only": { tool: null, documents: false, expanded: false, explorer: true },
  expanded: { tool: "changes", documents: true, expanded: true, explorer: true },
  project: { tool: "project", documents: true, expanded: false },
  "project-partial": { tool: "project", documents: true, expanded: false },
  "project-empty": { tool: "project", documents: true, expanded: false },
  memory: { tool: "memory", documents: true, expanded: false },
  changes: { tool: "changes", documents: true, expanded: false },
  narrow: { tool: "changes", documents: true, expanded: false, explorer: true },
  outside: { tool: null, documents: true, expanded: false },
  "focus-outside": { tool: null, documents: true, expanded: false },
  // docs/UI_BEHAVIOR.md, The pane floor: the desk floats over a tab whose seven panes keep the floor.
  "seven-panes": { tool: null, documents: true, expanded: false },
  "pane-list": { tool: null, documents: true, expanded: false },
  "focus-pane-list": { tool: null, documents: true, expanded: false },
  "session-tab": { tool: null, documents: true, expanded: false },
  "focus-session-tab": { tool: null, documents: true, expanded: false },
};

/** A home folder and a clipboard image the core names as pasted (`pasted`, `home_relative`). */
const HOME = "/Users/alice";
const PASTED = "hide-a37308bf-2590-4cbb-9079-3d38116992f9.png";

const REVIEW = `# 설정 화면 검토

## 1. 공간

View를 열어도 왼쪽 터미널의 폭과 pane 배치는 그대로다. 핀을 켜면 그때 한 번만 자리를 나눈다.

## 2. 찾기

파일은 목록 열 머리의 폴더를 눌러 찾는다. 파일 목록은 문서 왼쪽 목록 열에 서고, 문서는 제 폭을 지킨다.

\`\`\`
pnpm --dir web install
pnpm --dir web build
\`\`\`

한 줄은 \`hide agent ps\`로 본다.

## 3. 읽기

길게 읽을 땐 확대한다. 돌아오면 이전 배치가 그대로 있다.
`;

export function rightLaneSceneParams(params: URLSearchParams): SceneParams & { state: LaneState } {
  const state = params.get("state") ?? "closed";
  if (!(STATES as readonly string[]).includes(state)) throw new Error(`Unknown right lane state ${state}`);
  return { ...sceneParams(params), state: state as LaneState };
}

export function RightLaneScene({ theme, scale, content, state }: SceneParams & { state: LaneState }) {
  const lane = LANES[state];
  const open = state !== "closed";
  const fixture = useMemo(() => {
    const scene = sidebarScene(content, REFERENCE_FOLDS, Date.now());
    const workspace = scene.rest.navigator!.workspaces!.find((project) => project.id === "hide")!;
    const checkout = workspace.checkouts[0]!;
    for (const project of scene.rest.navigator!.workspaces!) for (const row of project.checkouts) if (row !== checkout) row.tabs = [];
    checkout.tabs = checkout.tabs.slice(0, 1);
    const root = checkout.path;
    const file = (relative: string, label: string, id: string): EditorTabSnapshot => ({ id, device_id: workspace.device_id, workspace_id: workspace.id, checkout_id: checkout.id, path: `${root}/${relative}`, label, kind: "file", diff_committed: null, markdown_live: true, wrap: true, dirty: false, preview: false });
    const tabs = [file("docs/설정검토.md", "설정검토.md", "t1"), file("docs/작업계획.md", "작업계획.md", "t2")];
    const display = (tab: EditorTabSnapshot, id: string): ViewDisplaySnapshot => ({ id, tab_id: tab.id, path: tab.path, label: tab.label, kind: "file", committed: null, preview: false, state: "open", reason: null });
    const sessionTab = state === "session-tab" || state === "focus-session-tab";
    const listed = state === "pane-list" || state === "focus-pane-list" || sessionTab;
    const focus = state === "focus-outside" || state === "focus-pane-list" || state === "focus-session-tab";
    const pane = checkout.tabs[0]?.panes?.[0]?.id ?? null;
    // Files outside the checkout carry no editor tab here, so each draws its header over a loading body.
    const outside = (path: string, label: string, id: string, named: Partial<ViewDisplaySnapshot>): ViewDisplaySnapshot => ({ id, tab_id: null, path, label, kind: "file", committed: null, preview: false, state: "open", reason: null, ...(focus && pane ? { owner_pane: pane } : {}), ...named });
    // Each agent's Views on the desk, owned by its pane, and a file the operator opened from the Explorer, owned by none.
    const owned = (tab: EditorTabSnapshot, id: string, owner: string): ViewDisplaySnapshot => ({ ...display(tab, id), owner_pane: owner });
    const displays = !lane.documents ? [] : listed ? [
      owned(tabs[0]!, "d1", "a1"),
      { ...owned(tabs[0]!, "d2", "a1"), path: `${root}/docs/화면안.png`, label: "화면안.png", tab_id: null },
      { ...owned(tabs[0]!, "d3", "a2"), path: `${root}/docs/인터뷰.md`, label: "인터뷰.md", tab_id: null },
      display(tabs[1]!, "d4"),
      // A session a1 started, opened beside it from the list (operator decision 2026-12-15).
      ...(sessionTab ? [{ ...display(tabs[0]!, "d5"), tab_id: null, path: "", label: "", kind: "card" as const, card: { kind: "session" as const, device_id: "local", terminal_id: "term-child" }, owner_pane: "a1" }] : []),
    ] : state === "outside" || focus ? [
      outside(`${HOME}/.hide/state/TerminalClipboard/${PASTED}`, PASTED, "d1", { pasted: true, home_relative: `~/.hide/state/TerminalClipboard/${PASTED}` }),
      outside(`${HOME}/Downloads/report.pdf`, "report.pdf", "d2", { home_relative: "~/Downloads/report.pdf" }),
    ] : [display(tabs[0]!, "d1"), display(tabs[1]!, "d2")];
    const document: EditorDocumentSnapshot = { path: tabs[0]!.path, language: "markdown", document_kind: "markdown", contents_utf8: REVIEW, revision: "sha256:0", dirty: false, readonly_reason: null, conflict: null, save: null };
    const documents: Documents = lane.documents ? { t1: document } : {};
    const listing = (folder: string, entries: [string, boolean][]): DirectoryList => ({ kind: "file_list", root_path: folder, truncated: false, entries: entries.map(([name, is_directory]) => ({ name, path: `${folder}/${name}`, is_directory })) });
    // A project's usual kinds of folder and file, three levels deep, so the
    // tree's marks and indent guides are drawn as a real checkout shows them.
    const listings = {
      [root]: listing(root, [[".github", true], ["docs", true], ["web", true], [".gitignore", false], ["Cargo.toml", false], ["package.json", false], ["README.md", false]]),
      [`${root}/docs`]: listing(`${root}/docs`, [["설정검토.md", false], ["작업계획.md", false]]),
      [`${root}/web`]: listing(`${root}/web`, [["src", true], ["tsconfig.json", false], ["vite.config.ts", false]]),
      [`${root}/web/src`]: listing(`${root}/web/src`, [["components", true], ["SettingsPanel.tsx", false], ["SettingsPanel.test.tsx", false], ["lane.css", false]]),
    };
    if (state === "seven-panes" && checkout.tabs[0]) {
      const tab = checkout.tabs[0];
      const first = tab.panes[0]!;
      tab.panes = Array.from({ length: 7 }, (_, index) => ({ ...first, id: index === 0 ? first.id : `${first.id}-${index + 1}` }));
      const row = (from: number): LayoutNode => from === tab.panes.length - 1 ? { type: "pane", pane_id: tab.panes[from]!.id } : { type: "split", direction: "right", ratio: 1 / (tab.panes.length - from), first: { type: "pane", pane_id: tab.panes[from]!.id }, second: row(from + 1) };
      scene.rest.pane_layouts = [{ workspace_id: workspace.id, tab_id: tab.id!, focused_pane_id: first.id, zoomed: false, root: row(0) }];
      checkout.active_tab_id = tab.id!;
    }
    if (listed && checkout.tabs[0]) {
      // Two agents in one tab: a1, which conducts a mission, has two children and pull requests, and a2 beside it.
      const tab = checkout.tabs[0];
      const first = tab.panes[0]!;
      tab.panes = [{ ...first, id: "a1" }, { ...first, id: "a2" }];
      scene.rest.pane_layouts = [{ workspace_id: workspace.id, tab_id: tab.id!, focused_pane_id: "a1", zoomed: false, root: { type: "split", direction: "right", ratio: 0.5, first: { type: "pane", pane_id: "a1" }, second: { type: "pane", pane_id: "a2" } } }];
      checkout.active_tab_id = tab.id!;
      const child = sessionTab ? scene.agents.find((row) => row.lineage_parent_pane_id === "a1") : undefined;
      if (child) checkout.tabs.push({ ...tab, id: "t-child", panes: [{ ...first, id: child.pane_id, identity_label: child.identity_label, terminal_id: "term-child", lineage_path: [{ pane_id: "a1", label: scene.agents.find((row) => row.pane_id === "a1")?.identity_label ?? "", siblings: [] }, { pane_id: child.pane_id, label: child.identity_label, siblings: [] }] }] });
      const { mission } = missionFixture("running", Date.now());
      mission.conductor = { ...mission.conductor, pane_id: "a1", session: null };
      mission.device_id = "local";
      scene.rest.missions = { items: [mission] } as typeof scene.rest.missions;
      for (const row of scene.agents) if (row.pane_id === "a2") row.mark = "look";
    }
    scene.rest.navigator!.focused_workspace_id = workspace.id;
    scene.rest.navigator!.focused_checkout_id = checkout.id;
    scene.rest.ui_state = { ...scene.rest.ui_state!, expanded_paths: Object.keys(listings), selected_path: lane.documents ? tabs[0]!.path : null };
    scene.rest.workspace_view = { ...blankWorkspaceView(),
      device_id: "local", path: root, open, tray: { tab_id: listed ? checkout.tabs[0]!.id! : "t1", shown: lane.documents || lane.explorer === true, count: 0, floats: false, ...(focus && pane ? { pair: { tab_id: listed ? checkout.tabs[0]!.id! : "t1", pane_id: listed ? "a1" : pane, alone: false, shown: displays.length, folded: listed ? ["d3"] : [] } } : {}) }, ...(focus ? { pair_mode: { on: true } } : {}), tool: lane.tool, document_width: null, explorer: lane.explorer === true, panel_width: null, lane_called: 0, lane_calls: 0, lane_called_side: "view",
      layout: { root: { area: { id: "a1", active: sessionTab ? "d5" : displays[0]?.id ?? null, displays } }, active_area: "a1", limits: { areas: 4, depth: 3, displays: 32 }, display_count: displays.length },
      ...(listed ? { feedback: { comments: [], groups: [], opened: [
        { pane_id: "a1", view_id: "d2", kind: "file", label: "화면안.png", path: `${root}/docs/화면안.png`, comments: 0, unseen: true, opened_unix_ms: Date.now() - 60_000 },
        { pane_id: "a1", view_id: "d1", kind: "file", label: "설정검토.md", path: tabs[0]!.path, comments: 2, opened_unix_ms: Date.now() - 600_000 },
        { pane_id: "a2", view_id: "d3", kind: "file", label: "인터뷰.md", path: `${root}/docs/인터뷰.md`, comments: 0, unseen: true, opened_unix_ms: Date.now() - 120_000 },
      ] } satisfies NonNullable<WorkspaceView["feedback"]> } : {}),
    };
    // The Project tool's three weeks (PRD project-panel-results B21): filled, with two worktrees left behind and the
    // billing-app's week; partly filled, three tasks and no merge yet; and empty, nothing worked here this week.
    const left = [checkout, workspace.checkouts[1] ?? checkout];
    const strays = state === "project" ? [
      { checkout_id: left[0]!.id, branch: left[0]!.branch, name: "Retry failed invoice emails", changed_files: 4, unpushed: 0, since_unix_ms: Date.now() - 2 * 3_600_000 },
      { checkout_id: `${left[1]!.id}-2`, branch: left[1]!.branch, name: "Currency rounding in totals", changed_files: 0, unpushed: 3, since_unix_ms: Date.now() - 26 * 3_600_000 },
    ] : [];
    workspace.agent_scope = { ...workspace.agent_scope, status: {
      strays, strays_total: strays.length,
      prs: { open: state === "project" ? 4 : state === "project-partial" ? 2 : 0, mergeable: 1, failed: 0, review: 0, checking: 0 },
      git: { worktrees: state === "project-empty" ? 3 : 7, changed: 0, unpushed: 0, removable: 0, dots: [{ checkout_id: checkout.id, state: "clean" }] },
    } };
    workspace.disk = { total_bytes: 18_400_000_000, unavailable_reason: null, measuring: false, free_bytes: 180_000_000_000, confirmed_bytes: 18_400_000_000, layers: { build_cache: 9_200_000_000, dependencies: 5_500_000_000, source: 2_900_000_000, other: 600_000_000, shared_git: 200_000_000 } };
    const usage = lane.tool !== "project" ? null : state === "project" ? landingUsage(Date.now()) : state === "project-partial" ? partialWeek(Date.now(), workspace.id) : { node: "local", agents: [], history: null, projects: [] };
    // The project's Hide AI, so the tool draws its 제안 and Memory tabs and the rail counts both.
    const memory = { ...memorySceneProject("workspace"), workspace_id: workspace.id };
    const suggestions = hideAiSceneProject("new", workspace.id);
    return { scene, editor: { tabs: lane.documents ? tabs : [], active_tab_id: lane.documents ? "t1" : null, document: null, archive_detail: null, opening: [] }, documents, listings, memory, suggestions, usage };
  }, [content, lane, open, state]);
  const actions = useMemo(() => createActions(() => true), []);
  useLayoutEffect(() => {
    useShellStore.setState({ rest: fixture.scene.rest, agents: fixture.scene.agents, connection: "live", editor: fixture.editor, documents: fixture.documents, listings: fixture.listings, memory: { project: fixture.memory }, suggestions: { project: fixture.suggestions }, usage: fixture.usage ? { nodes: [fixture.usage] } : null, linkSummaries: fixture.usage ? landingTaskTitles() : null });
    if (state === "pane-list" || state === "focus-pane-list" || state === "session-tab" || state === "focus-session-tab") useShellStore.setState({ focusedPaneId: "a1" });
    useUiStore.setState({ screen: { kind: "workspace" }, laneExpanded: lane.expanded, stackFront: "view"});
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
    document.documentElement.style.setProperty("--interface-scale", String(scale));
  }, [fixture, lane, open, state, theme, scale]);
  return <TooltipProvider><div className="flex h-full flex-col bg-background text-foreground" data-gallery-scene="right-lane" data-lane-state={state}><TitleRow actions={actions}/><div className="flex min-h-0 flex-1"><Sidebar actions={actions}/><WorkspaceScreen actions={actions}/></div></div></TooltipProvider>;
}
