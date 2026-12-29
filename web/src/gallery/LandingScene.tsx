// The introduction site's product shots (site/index.html, the hero's tabs and
// the sections under it): the shell's own window, Sidebar, Overview, Project
// tool, browser display and Settings tabs over the invented story of the page's one-night timeline
// (`landingSceneData.ts`). One shot fills one document, because the stores a
// scene seeds are the app's singletons; separately maintained capture tooling
// photographs each in both themes.
//
//   hero       the whole window: the sidebar's Projects list, a lead and the agent asking to merge side by side, and the Project tool
//   tasks      the hero's window with the sidebar on its Tasks list, every task of the device by state
//   quiet      the tasks shot with Agent summaries off: provider names and native questions only
//   prs        the Overview's PR tab: open pull requests across projects by review, agent and others
//   map        the Overview's work graph: who started whom across the projects, and who waits on you
//   projects   the Overview's Projects tab: each project's sessions, root tasks by state, disk and what to handle
//   team       the hero's window, where the capture opens the lead's child tree from its pane head
//   pr         the hero's window with the card of pull request 431 in the lane
//   record     the hero's window with the lead's session record in the lane
//   conductor  the lead's pane conducting its mission, with the mission's map in the lane
//   attention  the sidebar with the Needs You and Unread groups raised above the project tree
//   plain      the attention shot with Agent summaries off: provider names and native questions only
//   memory     the lead beside a wide Memory tool
//   browser-spec  a Codex worker beside the export spec it opened, a PDF
//   browser-page  the same, with the invoices page it opened in front
//   browser    the same after it pressed Export CSV and reported back
//   core       the device rail beside Settings > Devices and the paired phone

import { useEffect, useLayoutEffect, useMemo, useState } from "react";
import { createActions } from "../actions";
import { configureFileBytes, receiveBytes } from "../fileBytes";
import { hostKey, useBrowserStore } from "../browserViews";
import type { HostBridge } from "../host";
import type { SnapshotRest } from "../snapshot";
import { TooltipProvider } from "../components/ui/tooltip";
import { clientI18n } from "../i18n/translator";
import { OverviewPage } from "../Overview";
import { DevicesTab } from "../settings/DevicesTab";
import { Sidebar } from "../sidebar";
import { NOTHING_UNDER_WAY } from "../pairing";
import { useShellStore } from "../store";
import { PALETTE_HIDE_CLASS } from "../theme";
import { feedChunks, terminalFor } from "../terminals";
import { TitleRow } from "../TitleRow";
import { useUiStore } from "../ui";
import { workspaceKey } from "../viewLayout";
import { WorkspaceScreen } from "../WorkspaceScreen";
import { LEAD_PANE, laneItem, withSessions, landingMission, landingPrCard, landingPrLink, landingPrWork, landingRecord, type LandingLane } from "./landingLaneData";
import { BROWSER_DISPLAY, BROWSER_PANE, HERO_PANES, browserTerminal, landingSpecPdf, type BrowserStep, HERO_TERMINALS, RULE, landingBrowser, landingDevices, landingMap, landingMemory, landingPlainSidebar, landingSidebar, landingTaskTitles, landingUsage, landingWorkspace, withoutHideAi } from "./landingSceneData";
// The invoices page the agent opened, after its click: what the desktop host would show in the browser display.
import invoicesDark from "./landing-invoices-dark.svg?url";
import invoicesLight from "./landing-invoices-light.svg?url";

export const LANDING_SHOTS = ["hero", "tasks", "quiet", "prs", "map", "projects", "attention", "plain", "team", "pr", "record", "conductor", "memory", "browser-spec", "browser-page", "browser", "core"] as const;
export type LandingShot = (typeof LANDING_SHOTS)[number];
export type LandingSceneParams = { shot: LandingShot; theme: "light" | "dark" };

export function landingSceneParams(params: URLSearchParams): LandingSceneParams {
  const shot = params.get("shot") ?? LANDING_SHOTS[0];
  if (!(LANDING_SHOTS as readonly string[]).includes(shot)) throw new Error(`Unknown landing scene shot ${shot}`);
  return { shot: shot as LandingShot, theme: params.get("theme") === "light" ? "light" : "dark" };
}

/** The sidebar's width: wide enough that the page's example titles read whole, narrower where Settings needs the room. */
const SIDEBAR_WIDTH: Record<LandingShot, number> = { hero: 320, tasks: 320, quiet: 320, prs: 320, map: 320, projects: 320, attention: 380, plain: 380, team: 320, pr: 300, record: 300, conductor: 300, memory: 320, "browser-spec": 300, "browser-page": 300, browser: 300, core: 340 };
/** The shots of a Workspace: the hero's window, and the browser shot's pane beside its View area. */
const WORKSPACE_SHOTS: readonly LandingShot[] = ["hero", "tasks", "quiet", "team", "pr", "record", "conductor", "memory", "browser-spec", "browser-page", "browser"];
/** The browser story's shots by how far it got. */
const BROWSER_STEPS: Partial<Record<LandingShot, BrowserStep>> = { "browser-spec": 1, "browser-page": 2, browser: 3 };
/** The shots whose desk shows a card tab. */
const LANE_SHOTS: readonly LandingShot[] = ["pr", "record", "conductor"];
/** The desk's width in a lane shot: room for a card, a record or a map beside the lead. */
const DETAIL_WIDTH: Record<LandingLane, number> = { pr: 620, record: 620, conductor: 720 };

/**
 * A browser display's page is drawn by the desktop host, which a gallery tab
 * does not have; the browser shot stands in a host that keeps no page and
 * answers nothing, so the shell draws the display's toolbar and the still it is
 * given. Every other shot runs as a plain browser tab.
 */
function standInHost(): HostBridge {
  const quiet = (name: string) => (name.startsWith("on") ? () => () => {} : () => Promise.resolve(null));
  const part = <T extends object>(fixed: Record<string, unknown>): T => new Proxy(fixed, { get: (target, name) => (typeof name !== "string" || name === "then" ? undefined : name in target ? target[name] : quiet(name)) }) as T;
  return part<HostBridge>({ kind: "electron", platform: "darwin", browser: part({}), updates: part({}) });
}

export function LandingScene({ shot, theme }: LandingSceneParams) {
  const [prOnly, setPrOnly] = useState(false);
  const actions = useMemo(() => createActions((event) => {
    if (event.kind === "task_pr_only_set" && typeof event.payload.only_prs === "boolean") setPrOnly(event.payload.only_prs);
    return true;
  }), []);
  const workspace = WORKSPACE_SHOTS.includes(shot);
  const fixture = useMemo(() => {
    const now = Date.now();
    const none = { mobile: null, usage: null, memory: null, editor: null, documents: null, linkPanel: null, sessionRecord: null };
    if (shot === "core") return { ...none, ...landingDevices(now, SIDEBAR_WIDTH.core) };
    if (shot === "attention") return { ...none, ...landingSidebar(now, [], SIDEBAR_WIDTH.attention) };
    if (shot === "plain") return { ...none, ...landingPlainSidebar(now, SIDEBAR_WIDTH.plain) };
    if (shot === "map" || shot === "projects") return { ...none, ...landingMap(now) };
    if (shot === "prs") return { ...none, ...landingWorkspace(now, SIDEBAR_WIDTH.prs) };
    if ((LANE_SHOTS as readonly string[]).includes(shot)) {
      const lane = shot as LandingLane;
      const base = landingWorkspace(now, SIDEBAR_WIDTH[shot]);
      const scene = { ...base, agents: withSessions(base.agents) };
      const rest = structuredClone(scene.rest);
      // Hide AI on, as the hero's titles say it is, so the record shows its summaries.
      rest.status = { ...rest.status, background_ai: { provider: "claude", providers: [], unavailable_reason: null, enabled: true, chosen: true, agent_summary: true, profile: null, profile_missing: false, device: null, model: "", fallback: [], refusal: null, usage_limit: null, memory: true, memory_notice: false, model_picked: true } } as SnapshotRest["status"];
      const project = rest.navigator!.workspaces!.find((row) => row.id === "hide")!;
      const tab = project.checkouts[0]!.tabs[0]!;
      const card = { id: "card", tab_id: null, path: "", label: "", kind: "card" as const, committed: null, preview: false, state: "open" as const, reason: null, card: laneItem(lane, scene.agents) };
      rest.workspace_view = {
        ...rest.workspace_view!, tool: null, document_width: DETAIL_WIDTH[lane], tray: { ...rest.workspace_view!.tray, shown: true, count: 1 },
        layout: { root: { area: { id: "v1", active: card.id, displays: [card] } }, active_area: "v1", display_count: 1, limits: { areas: 4, depth: 3, displays: 32 } },
      };
      // The lead alone in its tab, so the slot beside it has the room.
      rest.pane_layouts = [{ workspace_id: project.id, tab_id: tab.id!, focused_pane_id: LEAD_PANE, zoomed: false, root: { type: "pane", pane_id: LEAD_PANE } }];
      if (lane === "conductor") rest.missions = { items: [landingMission(now, scene.agents)] };
      let linkPanel = null;
      if (lane === "pr") {
        project.pull_requests = (project.pull_requests ?? []).map((pull) => (pull.number === 431 ? landingPrWork(pull) : pull));
        rest.pr_work = { link: null, feedback: null, cards: [landingPrCard()] };
        linkPanel = landingPrLink(now, scene.agents, project.pull_requests.find((pull) => pull.number === 431)!);
      }
      const record = lane === "record" ? landingRecord(now, scene.agents) : null;
      return { ...none, rest, agents: scene.agents, usage: landingUsage(now), linkPanel, sessionRecord: record ? { session: record.session, loading: false, failure: null, record, views_omitted: 0 } : null };
    }
    const step = BROWSER_STEPS[shot];
    if (step) {
      if (!window.hideHost) window.hideHost = standInHost();
      return { ...none, ...landingBrowser(now, SIDEBAR_WIDTH[shot], step) };
    }
    if (shot === "memory") {
      // The lead alone beside the Memory tool as wide as the lane shots' slot, so the page can crop the lane at one size.
      const scene = landingWorkspace(now, SIDEBAR_WIDTH.memory);
      const rest = structuredClone(scene.rest);
      const project = rest.navigator!.workspaces!.find((row) => row.id === "hide")!;
      const tab = project.checkouts[0]!.tabs[0]!;
      rest.workspace_view = { ...rest.workspace_view!, tool: "memory", panel_width: DETAIL_WIDTH.pr };
      rest.pane_layouts = [{ workspace_id: project.id, tab_id: tab.id!, focused_pane_id: LEAD_PANE, zoomed: false, root: { type: "pane", pane_id: LEAD_PANE } }];
      return { ...none, rest, agents: scene.agents, usage: landingUsage(now), memory: landingMemory(now, "hide") };
    }
    if (shot === "quiet") return { ...none, ...withoutHideAi(landingWorkspace(now, SIDEBAR_WIDTH.quiet, [], "tasks", false)), usage: landingUsage(now) };
    const lens = shot === "tasks" ? "tasks" : "projects";
    return { ...none, ...landingWorkspace(now, SIDEBAR_WIDTH[shot], [], lens), usage: landingUsage(now) };
  }, [shot]);

  // The spec's bytes, answered as hided answers a `file_bytes` request, so the shell's own PDF viewer draws it.
  useLayoutEffect(() => {
    if (!BROWSER_STEPS[shot]) return;
    const pdf = landingSpecPdf();
    configureFileBytes((message) => {
      const { request_id, path } = message.payload as { request_id: string; path: string };
      queueMicrotask(() => {
        const header = new TextEncoder().encode(JSON.stringify({ type: "file_bytes", request_id, path, offset: 0, total: pdf.byteLength, eof: true }));
        const frame = new Uint8Array(4 + header.byteLength + pdf.byteLength);
        new DataView(frame.buffer).setUint32(0, header.byteLength, false);
        frame.set(header, 4);
        frame.set(pdf, 4 + header.byteLength);
        receiveBytes(frame.buffer);
      });
      return true;
    });
  }, [shot]);

  useLayoutEffect(() => {
    const rest = prOnly ? { ...fixture.rest, ui_state: { ...fixture.rest.ui_state, task_pr_only: true } } : fixture.rest;
    useShellStore.setState({ rest, agents: fixture.agents, pairing: NOTHING_UNDER_WAY, mobile: fixture.mobile, usage: fixture.usage ? { nodes: [fixture.usage] } : null, linkSummaries: fixture.usage ? landingTaskTitles() : null, memory: { project: fixture.memory }, connection: "live", linkPanel: fixture.linkPanel, sessionRecord: fixture.sessionRecord, ...(fixture.editor ? { editor: fixture.editor, documents: fixture.documents } : {}) });
    useUiStore.setState({ screen: { kind: workspace ? "workspace" : "main" }, overviewOpen: false, stackFront: "view", ...(shot === "map" ? { mainView: "work" as const } : shot === "projects" ? { mainView: "projects" as const } : shot === "prs" ? { mainView: "prs" as const } : {}) });
    const root = document.documentElement;
    root.classList.toggle("dark", theme === "dark");
    root.classList.toggle("light", theme === "light");
    root.classList.add(PALETTE_HIDE_CLASS);
  }, [fixture, shot, theme, workspace, prOnly]);

  // The browser display's page: the still the desktop host would hold of it, with the page's own state.
  useEffect(() => {
    if (!BROWSER_STEPS[shot]) return undefined;
    const view = fixture.rest.workspace_view!;
    const key = hostKey(workspaceKey({ device_id: view.device_id, path: view.path }), BROWSER_DISPLAY);
    const page = { url: "http://localhost:5173/invoices", title: "Invoices", loading: false, canGoBack: true, canGoForward: false, failure: null, zoom: 1 };
    const still = theme === "dark" ? invoicesDark : invoicesLight;
    const put = () => useBrowserStore.setState((store) => ({ pages: { ...store.pages, [key]: page }, stills: { ...store.stills, [BROWSER_DISPLAY]: still } }));
    put();
    return useBrowserStore.subscribe((store) => { if (store.stills[BROWSER_DISPLAY] !== still || store.pages[key] !== page) put(); });
  }, [fixture, shot, theme]);

  // The workspace's terminals show what each agent CLI drew, written as the core
  // streams a pane's output, once each terminal has fitted its pane: a pane
  // keeps no scrollback, so text written into a smaller grid would be lost.
  const [written, setWritten] = useState(false);
  useEffect(() => {
    if (!workspace) return;
    const encode = (text: string) => btoa(String.fromCharCode(...new TextEncoder().encode(text)));
    const screens: Record<string, string> = BROWSER_STEPS[shot] ? { [BROWSER_PANE]: browserTerminal(BROWSER_STEPS[shot]!) } : (LANE_SHOTS as readonly string[]).includes(shot) || shot === "memory" ? { [LEAD_PANE]: HERO_TERMINALS[LEAD_PANE] } : Object.fromEntries(HERO_PANES.map((id) => [id, HERO_TERMINALS[id]]));
    const panes = Object.keys(screens);
    let frame = requestAnimationFrame(function wait() {
      const fitted = panes.every((id) => (terminalFor(id)?.rows ?? 0) > screens[id]!.split("\r\n").length);
      if (!fitted) {
        frame = requestAnimationFrame(wait);
        return;
      }
      feedChunks(panes.map((pane_id) => ({ pane_id, bytes_base64: encode(screens[pane_id]!.replaceAll(RULE, "─".repeat(terminalFor(pane_id)!.cols))) })));
      setWritten(true);
    });
    return () => cancelAnimationFrame(frame);
  }, [shot, workspace]);

  useLayoutEffect(() => {
    void clientI18n.changeLanguage("en");
    document.documentElement.lang = "en";
  }, []);

  return (
    <TooltipProvider>
      <div className="flex h-full flex-col bg-background text-foreground" data-gallery-scene="landing" data-landing-shot={shot} data-landing-terminals={written ? "written" : undefined}>
        <TitleRow actions={actions} />
        <div className="flex min-h-0 flex-1">
          {shot === "map" || shot === "projects" || shot === "prs" ? null : <Sidebar actions={actions} />}
          {workspace ? <WorkspaceScreen actions={actions} /> : null}
          {shot === "map" || shot === "projects" || shot === "prs" ? (
            <main className="flex min-h-0 min-w-0 flex-1 flex-col">
              <OverviewPage actions={actions} />
            </main>
          ) : null}
          {shot === "core" ? (
            <main className="min-w-0 flex-1 overflow-hidden px-xl py-lg" data-landing-settings>
              <DevicesTab actions={actions} />
            </main>
          ) : null}
        </div>
      </div>
    </TooltipProvider>
  );
}
