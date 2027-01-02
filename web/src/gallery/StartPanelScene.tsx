// The ⌘N start panel drawn by the production component over invented snapshot
// data: the where row over the text, the agent and Start under it.
// Starting requires the real daemon; this scene only shows the panel.
import { useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { createActions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import { StartPanelHost } from "../StartPanel";
import type { AiProvider, BackgroundAi } from "../snapshot";
import { useComposerTray } from "../deskComposer";
import { START_TRAY, useStartPanel } from "../startDraft";
import { worktreeKey } from "../startTargets";
import { useShellStore } from "../store";
import { PALETTE_HIDE_CLASS } from "../theme";
import { useUiStore } from "../ui";
import { REFERENCE_FOLDS, sidebarStatusAxisScene } from "./sceneData";
import { sceneParams } from "./SidebarScene";

// `no-list` is an agent with no model list, whose model box opens to a line to type a name in, `no-list-typed` with one chosen.
// `files` holds a picture and a file, `files-drop` the same with more dragged over the panel.
const STATES = ["default", "written", "files", "files-drop", "mentions", "new-branch", "no-list", "no-list-typed"] as const;

/** Puts the scene's files in the panel's own tray, as a drop does. */
function SceneFiles({ dragging }: { dragging: boolean }) {
  const tray = useComposerTray(START_TRAY);
  const given = useRef(false);
  useEffect(() => {
    if (given.current) return;
    given.current = true;
    const picture = '<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96"><rect width="96" height="96" fill="gainsboro"/><rect x="18" y="22" width="60" height="10" rx="3" fill="slategray"/><rect x="18" y="42" width="60" height="10" rx="3" fill="slategray"/><rect x="18" y="62" width="34" height="12" rx="3" fill="steelblue"/></svg>';
    tray.add([new File([picture], "로그인 화면.svg", { type: "image/svg+xml" }), new File(["x".repeat(18_400)], "server-2027-01-02.log", { type: "text/plain" })]);
  }, [tray]);
  const held = tray.files.length > 0;
  useEffect(() => {
    if (!dragging || !held) return;
    const drag = new Event("dragover", { bubbles: true, cancelable: true });
    Object.defineProperty(drag, "dataTransfer", { value: { types: ["Files"], dropEffect: "none" } });
    document.querySelector("[data-start-panel]")?.dispatchEvent(drag);
  }, [dragging, held]);
  return null;
}

export function StartPanelScene({ params }: { params: URLSearchParams }) {
  const { theme, scale, content } = sceneParams(params);
  const state = params.get("state") ?? "default";
  if (!(STATES as readonly string[]).includes(state)) throw new Error(`Unknown start panel state ${state}`);
  const palette = params.get("palette") ?? "hide";
  if (palette !== "hide" && palette !== "neutral") throw new Error(`Unknown start panel palette ${palette}`);
  const scene = useMemo(() => {
    const fixture = sidebarStatusAxisScene(content, REFERENCE_FOLDS, Date.now());
    const navigator = fixture.rest.navigator!;
    const project = navigator.workspaces![0]!;
    navigator.focused_workspace_id = project.id;
    navigator.focused_checkout_id = project.checkouts[0]!.id;
    navigator.focused_device_id = "local";
    fixture.rest.ui_state = { ...fixture.rest.ui_state, agent_start: state.startsWith("no-list") ? { kind: "hermes", models: state === "no-list-typed" ? { hermes: "anthropic/claude-sonnet-5.6" } : {} } : { kind: "claude", models: {} } };
    // What Claude's CLI said of its models, for the menus' names and defaults.
    const claude = { id: "claude", agent: "claude-code", device_id: null, state: "ready", selectable: true, models: ["opus", "fable", "sonnet", "haiku"], model_labels: { opus: "Opus 5.6", fable: "Fable 5.2", sonnet: "Sonnet 5.6", haiku: "Haiku 5.5" }, cli_default_model: "opus", model_efforts: { opus: { default: "xhigh" }, fable: { default: "xhigh" }, sonnet: { default: "high" }, haiku: { default: "medium" } } } as unknown as AiProvider;
    fixture.rest.status = { ...fixture.rest.status, background_ai: { ...fixture.rest.status?.background_ai, providers: [claude] } as BackgroundAi };
    return fixture;
  }, [content, state]);
  const actions = useMemo(() => {
    const actions = createActions(() => false);
    if (state === "mentions") {
      actions.requestFileIndex = (root_path, query, device_id) => {
        const paths = ["docs/", "src/", "tests/", "package.json", "README.md", "docs/getting started.md", "src/components/", "src/App.tsx", "src/login.ts", "src/styles.css", "tests/login.test.ts"];
        const parent = query.slice(0, query.lastIndexOf("/") + 1);
        const files = paths.filter((path) => {
          const name = path.replace(/\/$/, "").split("/").at(-1)!;
          return (query && !parent || path === parent + name || path === parent + name + "/") && name.toLowerCase().includes(query.slice(parent.length).toLowerCase());
        }).map((relative_path) => ({ relative_path, path: `${root_path}/${relative_path}` }));
        useShellStore.setState({ browseIndex: { device_id, root_path, query, files, indexing: false, truncated: false, unavailable: null } });
      };
    }
    return actions;
  }, [state]);
  useLayoutEffect(() => {
    useShellStore.setState({ rest: scene.rest, agents: scene.agents, connection: "live" });
    useUiStore.setState({ screen: { kind: "workspace" }, overviewOpen: false });
    const panel = useStartPanel.getState();
    panel.open(false);
    panel.setText(state.startsWith("files") ? "이 화면에서 로그인이 안 돼. 로그 보고 원인 찾아 줘" : state === "written" ? (content === "long" ? "로그인 화면의 예외 상황을 모두 찾아서 정리하고, 재현 순서와 함께 고칠 방법을 제안해 줘" : "로그인 예외 상황 점검해 줘") : "");
    if (state === "mentions") panel.setText("로그인 흐름을 확인해 줘. @");
    if (state === "new-branch") {
      const project = scene.rest.navigator!.workspaces![0]!;
      panel.setTarget(worktreeKey(project.device_id ?? "local", project.path));
    }
    const root = document.documentElement;
    root.classList.toggle("dark", theme === "dark");
    root.classList.toggle("light", theme === "light");
    root.classList.toggle(PALETTE_HIDE_CLASS, palette === "hide");
    root.style.setProperty("--interface-scale", String(scale));
  }, [scene, theme, scale, state, palette, content]);
  return <TooltipProvider><div className="h-full min-w-0 bg-background text-foreground" data-gallery-scene="start-panel" data-start-scene-state={state}><StartPanelHost actions={actions} />{state.startsWith("files") ? <SceneFiles dragging={state === "files-drop"} /> : null}</div></TooltipProvider>;
}
