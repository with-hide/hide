// The production sidebar on the gallery's synthetic scene (PRD
// design-review-workflow D-04, B3, B4). This is the shell's own `Sidebar` and
// `createActions`, fed by `sidebarScene` instead of a daemon: a fold the
// operator clicks goes through the real action, and `applyEvent` answers it
// the way the core does. One scene fills one document, because the stores it
// seeds are the app's singletons.

import { blankPeer } from "../blankRows";
import { useLayoutEffect, useMemo, useState } from "react";
import { createActions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import { InterfaceLanguageBoundary } from "../i18n/client";
import { Sidebar } from "../sidebar";
import { TitleRow } from "../TitleRow";
import { SettingsGate } from "../SettingsSheet";
import { NOTHING_UNDER_WAY } from "../pairing";
import type { AgentScope } from "../agentScope";
import type { DisplayPreferences } from "../displayPreferences";
import { sidebarSectionsOf, type AgentRow, type DeskSection, type SidebarSections, type SnapshotRest } from "../snapshot";
import { useShellStore } from "../store";
import { OVERVIEW_ENTRY, useUiStore } from "../ui";
import { SCENE_TILES } from "./botFixtures";
import { withMissionAsk } from "./MissionScene";
import { applyEvent, applySidebarSectionsEvent, OFFLINE_DEVICE, REFERENCE_FOLDS, sidebarScene, sidebarStatusAxisScene, type SceneContent, type SceneDevices, type SceneFolds, type SceneFront } from "./sceneData";

/** What one scene document shows; every value comes from its query string. */
export type SceneParams = {
  axis?: boolean;
  state?: string;
  theme: "light" | "dark";
  /** The sidebar's width in CSS pixels, seeded as the core's `ui_state.sidebar_width`; absent, the sidebar's default. */
  width: number | null;
  /** The interface text scale the Appearance font size sets (`--interface-scale`); the sidebar follows it with the rest of the interface. */
  scale: number;
  content: SceneContent;
  /** One device, the two-device fixture, or that fixture with a busy `mini`; the rail shows in all three. */
  devices: SceneDevices;
  /** What is in front once the scene opens; a rail tile changes it. */
  front: SceneFront;
  /** `hidden` seeds the core's `ui_state.device_rail_visible` as false: the name on the top line is the device menu. */
  rail: "shown" | "hidden";
  /** The list the sidebar shows, seeded as the core's `ui_state.sidebar_lens`; `tasks-project` is the 태스크 list in 프로젝트별. */
  lens?: "projects" | "tasks" | "tasks-project";
  /** `on`: seeds `ui_state.task_pr_only = true` so the 태스크 list shows only rows carrying a pull request. */
  prOnly?: boolean;
  /** `on`: seeds Hide Bot tiles so the `봇` section shows in the sidebar gallery scene. */
  bots?: "off" | "on";
  /** `shown` seeds the core's `ui_state.agent_logo_mode`, so the rows draw their logos. */
  logos?: "hidden" | "shown";
  /** `on`: a paired Mac-mini and a Windows PC tell rows of their own, after this computer's, each ending in its machine's chip (operator review 2026-11-23); `long`: the Mac-mini alone counts more to read than it tells. */
  peers?: "off" | "on" | "long";
  /** The interface language, seeded as the core's `ui_state.interface_language`. */
  lang?: "en" | "ko";
  /** `on`: a paired MacBook Pro and Windows PC run terminals on this computer, in this computer's projects' folders and outside them (B10). */
  guests?: "off" | "on";
  /**
   * Who shows the screen: `own`, this computer's window; `unsaid`, another
   * computer's window whose desktop app sends no display choices, so the
   * screen draws its own (`logos`); `shown`, another computer's window whose
   * View menu shows logos, which the screen draws with (UI_BEHAVIOR.md, Device rail).
   */
  viewer?: "own" | "unsaid" | "shown";
};

export function sceneParams(params: URLSearchParams): SceneParams {
  const width = params.get("width");
  const scale = Number(params.get("scale") ?? "1");
  const content = params.get("content") ?? "reference";
  if (width !== null && !(Number(width) > 0)) throw new Error(`Scene width must be a positive number, got ${width}`);
  if (!(scale > 0)) throw new Error(`Scene scale must be a positive number, got ${params.get("scale")}`);
  if (content !== "reference" && content !== "long") throw new Error(`Unknown scene content ${content}`);
  const devices = params.get("devices") ?? "one";
  if (devices !== "one" && devices !== "two" && devices !== "busy") throw new Error(`Unknown scene devices ${devices}`);
  const front = params.get("front") ?? "local";
  if (front !== "local" && front !== "mini" && front !== "offline") throw new Error(`Unknown scene front ${front}`);
  if (devices === "one" && front !== "local") throw new Error(`Scene front ${front} needs devices=two`);
  const rail = params.get("rail") ?? "shown";
  if (rail !== "shown" && rail !== "hidden") throw new Error(`Unknown scene rail ${rail}`);
  const lens = params.get("lens") ?? "projects";
  if (lens !== "projects" && lens !== "tasks" && lens !== "tasks-project") throw new Error(`Unknown scene lens ${lens}`);
  const logos = params.get("logos") ?? "hidden";
  if (logos !== "hidden" && logos !== "shown") throw new Error(`Unknown scene logos ${logos}`);
  const peers = params.get("peers") ?? "off";
  if (peers !== "off" && peers !== "on" && peers !== "long") throw new Error(`Unknown scene peers ${peers}`);
  const lang = params.get("lang") ?? "en";
  if (lang !== "en" && lang !== "ko") throw new Error(`Unknown scene lang ${lang}`);
  const guests = params.get("guests") ?? "off";
  if (guests !== "off" && guests !== "on") throw new Error(`Unknown scene guests ${guests}`);
  const viewer = params.get("viewer") ?? "own";
  if (viewer !== "own" && viewer !== "unsaid" && viewer !== "shown") throw new Error(`Unknown scene viewer ${viewer}`);
  const bots = params.get("bots") ?? "off";
  if (bots !== "off" && bots !== "on") throw new Error(`Unknown scene bots ${bots}`);
  return { lens, prOnly: params.get("prOnly") === "1", bots, logos, peers, lang, guests, viewer, theme: params.get("theme") === "light" ? "light" : "dark", width: width === null ? null : Number(width), scale, content, devices, front, rail, state: params.get("state") ?? "rest" };
}

export function SidebarScene({ theme, width, scale, content, devices, front, rail, state, lens = "projects", prOnly: initialPrOnly = false, bots = "off", logos = "hidden", peers = "off", lang = "en", guests = "off", viewer = "own", axis = false }: SceneParams) {
  if (viewer !== "own") standInViewer(lang, viewer === "shown" ? { agent_logo_mode: "shown", pane_turn_row_mode: "one_line" } : undefined);
  const [folds, setFolds] = useState<SceneFolds>({ ...REFERENCE_FOLDS, frontDevice: front === "mini" ? "mini" : front === "offline" ? OFFLINE_DEVICE : "local" });
  const [activeLens, setActiveLens] = useState<"projects" | "tasks">(lens === "projects" ? "projects" : "tasks");
  const [prOnly, setPrOnly] = useState(initialPrOnly);
  const [sidebarSections, setSidebarSections] = useState<SidebarSections>(() => sidebarSectionsOf());
  const actions = useMemo(
    () =>
      createActions((event) => {
        if (event.kind === "sidebar_lens_set" && (event.payload.lens === "projects" || event.payload.lens === "tasks")) {
          setActiveLens(event.payload.lens);
          return;
        }
        if (event.kind === "task_pr_only_set" && typeof event.payload.only_prs === "boolean") {
          setPrOnly(event.payload.only_prs);
          return;
        }
        if (event.kind === "sidebar_sections_set") {
          setSidebarSections((current) => applySidebarSectionsEvent(current, event.payload as Record<string, unknown>));
          return;
        }
        setFolds((current) => {
          const next = applyEvent(current, event);
          if (!next) console.info(`gallery scene: ${event.kind} is not modelled here`);
          return next ?? current;
        });
      }),
    [],
  );

  // Seed the app's stores before the first paint, and again on every fold.
  const scene = useMemo(() => axis ? withOwnTurn(sidebarStatusAxisScene(content, folds, Date.now()), peers === "on") : sidebarScene(content, folds, Date.now(), devices), [content, folds, devices, axis, peers]);
  useLayoutEffect(() => {
    const sized = width === null ? scene.rest : { ...scene.rest, ui_state: { ...scene.rest.ui_state, sidebar_width: width } };
    const shown = { ...sized, ui_state: { ...sized.ui_state, device_rail_visible: rail === "shown", sidebar_lens: activeLens, task_view: lens === "tasks-project" ? "project" as const : "status" as const, task_pr_only: prOnly, sidebar_sections: sidebarSections, agent_logo_mode: logos, interface_language: lang } };
    // `mission-ask`: a mission waits on the operator with no session row to carry it, so Needs You lists the mission itself.
    // `mission-close-refused`: the same, for a mission whose nodes are all done and whose close was refused.
    // `mission-gate`: the same, for a reached review gate (PRD mission-human-gate D-23).
    // `mission-net`, `mission-net-parent`: a Conductor's safety net with the core's `Conductor에게 다시 맡기기`, before and after its parent got it first (mission-144 E3).
    const asked = { "mission-ask": "no-conductor", "mission-gate": "gate-nocond", "mission-close-refused": "close-refused", "mission-net": "net-hand-back", "mission-net-parent": "net-parent" }[state ?? ""];
    const rest = asked ? withMissionAsk(shown, "local", Date.now(), asked) : shown;
    const told = withGuestWork(peers === "on" ? withPeerWork(rest, Date.now()) : peers === "long" ? withLongPeerWork(rest, Date.now()) : rest, guests === "on");
    const desk: DeskSection | null = bots === "on"
      ? ({ bots: SCENE_TILES.slice(0, 4).map((tile) => tile.bot), settings: { enabled: true }, lane: {} } as unknown as DeskSection)
      : null;
    // This computer's own window, the only one that lists another computer's rows.
    useShellStore.setState({ rest: told, agents: scene.agents, desk, connection: "live", pairing: peers === "off" ? null : NOTHING_UNDER_WAY, ...(axis ? { focusedPaneId: "a1" } : {}) });
  }, [scene, width, rail, axis, state, lens, activeLens, prOnly, sidebarSections, bots, logos, peers, lang, guests]);

  useLayoutEffect(() => {
    useUiStore.setState({ screen: axis ? { kind: "workspace" } : { kind: "main" }, overview: { ...OVERVIEW_ENTRY, projectId: "hide" }, overviewOpen: false });
  }, [front, axis]);

  useLayoutEffect(() => {
    const root = document.documentElement;
    root.classList.toggle("dark", theme === "dark");
    root.classList.toggle("light", theme === "light");
    if (scale === 1) root.style.removeProperty("--interface-scale");
    else root.style.setProperty("--interface-scale", String(scale));
  }, [theme, scale]);

  return (
    <TooltipProvider>
      <InterfaceLanguageBoundary />
      <div className="flex h-full flex-col bg-background text-foreground" data-gallery-scene="projects-sidebar" data-scene-content={content} data-scene-devices={devices} data-scene-front={front} data-scene-rail={rail}>
        {/* The device name sits in the window's top row over the sidebar (PRD sidebar-titlebar-refresh B17). */}
        <TitleRow actions={actions} />
        <div className="flex min-h-0 flex-1">
          <Sidebar actions={actions} />
        </div>
      </div>
      <SettingsGate actions={actions} />
    </TooltipProvider>
  );
}

/**
 * A stand-in for the desktop's remote preload, put on the page before
 * anything hears the viewer: it says only who shows the screen, and with
 * `display` that window's View menu choices. It stays for the page's life,
 * since one scene fills one document and the page hears its viewer once.
 */
function standInViewer(lang: string, display: DisplayPreferences | undefined): void {
  (window as unknown as { hideRemote?: unknown }).hideRemote = {
    bridge: 1,
    socket: { events: () => undefined, open: () => undefined, send: () => undefined, close: () => undefined },
    clipboardWrite: async () => false,
    onMenuCommand: () => undefined,
    onVisible: () => undefined,
    onViewer: (listener: (viewer: { language: string; name: string | null; display?: DisplayPreferences }) => void) => listener({ language: lang, name: "Mac mini", ...(display ? { display } : {}) }),
  };
}

/**
 * Two paired computers and the rows they tell: a Mac-mini's two Needs You,
 * and a Windows PC's one Needs You and one Done, the only row of 읽을 것.
 */
function withPeerWork(rest: SnapshotRest, now: number): SnapshotRest {
  const mini = "m".repeat(64);
  const pc = "w".repeat(64);
  const miniRows = [
    { id: "w1:p1", group: "needs_you", title: "Claude", agent_kind: "claude", place: "docs · main", mark: "turn", status_code: "approval", changed_at_unix_ms: now - 3 * 60_000 },
    { id: "w2:p1", group: "needs_you", title: "Claude", agent_kind: "claude", place: "shop-api · main", mark: "turn", status_code: "approval", changed_at_unix_ms: now - 3 * 60_000 },
  ];
  const pcRows = [
    { id: "w1:p1", group: "needs_you", title: "로그인 오류 재현", agent_kind: "codex", place: "web-app · fix/login-redirect-after-session-expiry", mark: "turn", status_code: "question", changed_at_unix_ms: now - 9 * 60_000 },
    { id: "w1:p2", group: "done", title: "Claude", agent_kind: "claude", place: "test · master", mark: "unread", status_code: "done", changed_at_unix_ms: now - 2 * 60_000 },
  ];
  const navigator = rest.navigator!;
  return {
    ...rest,
    navigator: {
      ...navigator,
      peers: [
        { key: mini, device_id: "mac-mini", name: "Mac-mini", opens: "active", opened_by: "active", connected: true, path: "direct" },
        { key: pc, device_id: "windows-pc", name: "window", opens: "active", opened_by: null, connected: true, path: "direct" },
      ],
      peer_work: [
        { device_id: "mac-mini", key: mini, needs_you: miniRows.length, done: 0, rows: miniRows },
        { device_id: "windows-pc", key: pc, needs_you: 1, done: 1, rows: pcRows },
      ],
    },
  } as SnapshotRest;
}

/**
 * With `peers=long`, a Mac-mini that counts 73 to read and tells 64 of its lines and two agent rows, the lines oldest first
 * as a build before the told order sends them: once automations, whose runs say how they ended, and its bot's replies.
 */
function withLongPeerWork(rest: SnapshotRest, now: number): SnapshotRest {
  const mini = "m".repeat(64);
  const device = "mac-mini";
  const at = (minutes: number) => now - minutes * 60_000;
  const rows = [
    { id: "w1:p1", group: "done", title: "로그인 오류 재현", agent_kind: "codex", place: "web-app · main", mark: "unread", status_code: "done", changed_at_unix_ms: at(4), request_since_unix_ms: at(4), standing: "02|a" },
    { id: "w1:p2", group: "done", title: "배포 스크립트 정리", agent_kind: "claude", place: "infra · main", mark: "unread", status_code: "done", changed_at_unix_ms: at(11), request_since_unix_ms: at(11), standing: "02|b" },
  ];
  const run = (minutes: number, seconds: number) => ({ state: "succeeded" as const, attempt: 1, started_at_unix_ms: at(minutes) - seconds * 1000, ended_at_unix_ms: at(minutes) });
  const lines = [
    { kind: "automation", id: "photos:1", title: "사진 옮기기", detail: "사진 1,204장을 모두 옮겼어요.", run: run(7, 4), changed_at_unix_ms: at(7) },
    ...Array.from({ length: 62 }, (_, index) => ({ kind: "bot", id: `desk:${20 + index}`, title: `#${20 + index} 댓글에 답할 말 고르기`, place: "Hide", mark: "done", reply: { summary: `${index + 1}번째 답을 골랐어요.`, preview: { kind: "text" as const, text: "" } }, changed_at_unix_ms: at(2 * (62 - index)) })),
    { kind: "automation", id: "notes:1", title: "회의록 정리", detail: "회의록 세 개를 한 장으로 줄였어요.", run: run(1, 4), changed_at_unix_ms: at(1) },
  ];
  const peers = [{ ...blankPeer(), key: mini, device_id: device, name: "Mac-mini", opens: "active", opened_by: "active", connected: true, path: "direct" }];
  const work = { device_id: device, key: mini, needs_you: 0, done: rows.length, rows, lines_done: 71, done_lines: lines };
  return { ...rest, navigator: { ...rest.navigator!, peers, peer_work: [work] } } as SnapshotRest;
}

/**
 * With `guests=on`, two paired computers' terminals on this one (B10): the
 * MacBook Pro's in `hide`'s main checkout (an agent and a plain terminal),
 * in a worktree that waits in 다른 체크아웃, in the folded `sasu`, in the
 * `team-notes` folder and in two folders no project holds; the Windows PC's
 * one terminal in `hide`'s main checkout.
 */
function withGuestWork(rest: SnapshotRest, on: boolean): SnapshotRest {
  if (!on) return rest;
  const macbook = "b".repeat(64);
  const pc = "p".repeat(64);
  const pane = (device: string, id: string, since: number, folder: string, told: { name?: string; branch?: string; mark?: string; agent?: string }) => ({ id: `guest:${device}:pane:${id}`, pane: id, since_unix_ms: since, folder, ...told });
  const navigator = rest.navigator!;
  return {
    ...rest,
    navigator: {
      ...navigator,
      peers: [
        ...(navigator.peers ?? []),
        { key: macbook, device_id: "macbook", name: "MacBook Pro", opens: null, opened_by: "active", connected: true, path: "direct" },
        { key: pc, device_id: "windows-pc", name: "Windows PC", opens: null, opened_by: "active", connected: true, path: "direct" },
      ],
      guest_panes: [
        {
          device_id: "macbook",
          key: macbook,
          panes: [
            pane("macbook", "w1:p1", 1, "/work/hide", { name: "결제 재시도 고치기", branch: "main", mark: "going", agent: "claude" }),
            pane("macbook", "w1:p2", 2, "/work/hide/web", { branch: "main", mark: "quiet" }),
            pane("macbook", "w2:p1", 3, "/work/hide.worktrees/quick/155-browser-display", { name: "주소 경계 확인", branch: "quick/155-browser-display", mark: "going", agent: "codex" }),
            pane("macbook", "w3:p1", 4, "/work/sasu", { name: "파이프라인 점검", branch: "main", mark: "going", agent: "codex" }),
            pane("macbook", "w4:p1", 5, "/work/team-notes", { name: "회의록 다듬기", mark: "quiet", agent: "claude" }),
            pane("macbook", "w5:p1", 6, "/Users/example/blog", { branch: "main", mark: "quiet" }),
            pane("macbook", "w5:p2", 7, "/Users/example/scratch", { name: "로그 모으기", mark: "going", agent: "codex" }),
          ],
        },
        { device_id: "windows-pc", key: pc, panes: [pane("windows-pc", "w1:p1", 1, "/work/hide", { branch: "main", mark: "quiet" })] },
      ],
    },
  } as SnapshotRest;
}

/** With `peers=on`, one of this computer's own tasks waits on the operator too, so its row and the paired machine's stand in one Needs You. */
function withOwnTurn(scene: { rest: SnapshotRest; agents: AgentRow[] }, on: boolean): { rest: SnapshotRest; agents: AgentRow[] } {
  if (!on) return scene;
  const agents = scene.agents.map((row) => row.pane_id === "q1" ? { ...row, group: "needs_you" as const, mark: "turn" as const, status_code: "approval" as const, demand: "approval" as const, detail: null } : row);
  const scope: AgentScope = { ...scene.rest.navigator!.agent_scope!, tasks: { cards: [{ root: "q1", state: "needs_you", group: "needs_you", members: ["q1"], checkouts: ["hide:main"], recency: "" }], needs_you: 1, recency: "" } };
  const navigator = scene.rest.navigator!;
  const rest = { ...scene.rest, navigator: { ...navigator, agents, agent_scope: scope, devices: navigator.devices!.map((device) => ({ ...device, agent_scope: scope })), workspaces: navigator.workspaces!.map((row) => ({ ...row, agent_scope: scope, checkouts: row.checkouts.map((c) => ({ ...c, agent_scope: scope })) })) } } as SnapshotRest;
  return { rest, agents };
}
