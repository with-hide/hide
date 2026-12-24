// Add a project on invented machines (PRD device-add-project B1-B19), one
// state per screen of the redesign (Doop page 프로젝트 추가 리디자인 12-05):
// - `start`: the first view on a connected Linux device, an offline Windows PC
//   beside it in the machine select, and the device's projects to import (one
//   found by two agents, one by Paseo and Herdr, one with a long path, enough
//   more to scroll under the source chips, B20-B23, B32), two of them checked
//   so Select all and Add N stand in the foot.
// - `bot`: the same, opened by a bot overview for its start folder.
// - `adding`, `outside`: this Mac after its folder window picked a folder, on
//   its way and asked about because it is outside home.
// - `list`: the dialog's own folder list of the device's home, with a
//   repository, a project already added, a folder holding repositories and a
//   file, one folder selected.
// - `clone`, `clone-progress`, `clone-failed`: Clone from URL typed, running at
//   42%, and failed with Git's own line.
// - `create`, `create-taken`: Create new project with a free name and with a
//   name something already holds.
// The scene answers each ask itself, as hided would from the machine's node;
// it proves the rendered views, not the node's reading.
import { useLayoutEffect, useMemo } from "react";
import { createActions } from "../actions";
import { AddProjectDialog } from "../AddProjectDialog";
import { TooltipProvider } from "../components/ui/tooltip";
import { InterfaceLanguageBoundary } from "../i18n/client";
import type { Device, DeviceHost } from "../snapshot";
import { homeFolderKey, useShellStore, type HomeListing, type ImportableProject } from "../store";
import { useUiStore } from "../ui";
import { EMPTY_GALLERY_SCOPE } from "./agentScopes";
import { blankDevice } from "../blankRows";

const STATES = ["start", "bot", "adding", "outside", "list", "clone", "clone-progress", "clone-failed", "create", "create-taken"] as const;
type AddProjectState = (typeof STATES)[number];

const host = (platform: string): DeviceHost => ({ consent: "granted", helper_root: "~/.hide/host-helper", cli_dir: "~/.local/bin", contract: 1, bound_identity: null, granted_at_unix_ms: 1, state: "ready", message: null, platform, helper_path: null });
const device = (id: string, over: Partial<Device>): Device => ({ ...blankDevice(), agent_scope: EMPTY_GALLERY_SCOPE, id, label: null, kind: "remote", state: "ready", message: null, ssh_alias: null, agent_count: 0, test: null, ...over });

const LOCAL = "local";
const BUILD = "build-box";
const DEVICES: Device[] = [
  device(LOCAL, { kind: "local", state: "local", host: { ...host("macos aarch64"), consent: "this_machine" } }),
  device(BUILD, { label: "build-box", ssh_alias: "build-box", host: host("linux x86_64") }),
  device("tower", { label: "tower", ssh_alias: "tower", state: "unavailable", host: { ...host("windows x86_64"), state: "unavailable" } }),
];

/** The states on this Mac, where Browse folder is macOS's own folder window. */
const ON_THIS_MAC: readonly AddProjectState[] = ["adding", "outside", "clone", "clone-progress", "clone-failed", "create", "create-taken"];

const HOME = "/srv/dev";
const MAC_HOME = "/Users/me";
const LISTINGS: Record<string, HomeListing> = {
  "~": {
    path: HOME,
    label: "~",
    home: HOME,
    truncated: false,
    entries: [
      { name: "api-server", is_directory: true, repository: true, branch: "main" },
      { name: "infra", is_directory: true, repository: true, branch: "feature/terraform-modules" },
      { name: "projects", is_directory: true, repositories: 4 },
      { name: "scratch", is_directory: true },
      { name: "web", is_directory: true, repository: true, branch: "main" },
      { name: "notes.md", is_directory: false },
    ],
  },
};

// Activity counted back from when the scene opens, so each row reads as hours or days ago.
const HOUR = 3_600_000;
const ago = (hours: number) => Date.now() - hours * HOUR;
const IMPORTABLE: ImportableProject[] = [
  { path: `${HOME}/api-server`, label: "~/api-server", name: "api-server", sources: ["claude", "codex"], active_at_unix_ms: ago(2) },
  { path: `${HOME}/infra`, label: "~/infra", name: "infra", sources: ["paseo", "herdr"], active_at_unix_ms: ago(26) },
  {
    path: `${HOME}/projects/clients/northwind-traders/customer-portal-redesign`,
    label: "~/projects/clients/northwind-traders/customer-portal-redesign",
    name: "customer-portal-redesign",
    sources: ["pi", "antigravity", "herdr"],
    active_at_unix_ms: ago(80),
  },
  { path: `${HOME}/projects/billing`, label: "~/projects/billing", name: "billing", sources: ["claude"], active_at_unix_ms: ago(120) },
  { path: `${HOME}/projects/landing`, label: "~/projects/landing", name: "landing", sources: ["codex", "herdr"], active_at_unix_ms: ago(200) },
  { path: `${HOME}/scratch/etl`, label: "~/scratch/etl", name: "etl", sources: ["claude"], active_at_unix_ms: ago(400) },
  { path: `${HOME}/projects/docs-site`, label: "~/projects/docs-site", name: "docs-site", sources: ["paseo"], active_at_unix_ms: ago(600) },
];

const PICKED = "/Volumes/work/recipe-api";
const URL = "https://github.com/studio-north/weather-cli.git";
const TAKEN = "recipe-api";

type Payload = Record<string, string | undefined>;

/** hided's answer to one event of the dialog, after the ask returns as a frame does. */
function answer(state: AddProjectState, kind: string, payload: Payload) {
  const machine = payload.device_id ?? LOCAL;
  const frame = (type: string, body: object) => window.setTimeout(() => useShellStore.getState().applyFrame({ type, payload: body } as never));
  // Only the device has projects to import, so this Mac's views stand as they are drawn.
  if (kind === "importable_projects") frame("importable_projects", { device_id: machine, projects: machine === BUILD ? IMPORTABLE : [], reason: null });
  if (kind === "clone_target") frame("clone_target", { device_id: machine, parent: payload.parent, name: payload.name, path: `${MAC_HOME}/projects/${payload.name}`, reason: null });
  if (kind === "project_target") {
    const name = payload.name ?? "";
    frame("project_target", { device_id: machine, parent: payload.parent, name, parent_path: `${MAC_HOME}/projects`, parent_label: "~/projects", path: name ? `${MAC_HOME}/projects/${name}` : null, leftover: false, reason: name === TAKEN ? "already_exists" : null });
  }
  if (kind === "create_workspace" && state === "outside") {
    window.setTimeout(() => useShellStore.setState({ pathRefusal: { kind: "create_workspace", path: payload.path, reason: "needs_confirmation" } } as never));
  }
  if (kind === "clone_repository") {
    const clone = { id: 1, device_id: machine, host: "github.com", path: `${MAC_HOME}/projects/${payload.name}`, phase: "cloning", stage: "Receiving objects", percent: 42, failure: null, git_line: null };
    const failed = { ...clone, phase: "failed", stage: null, percent: null, failure: "git", git_line: "error: RPC failed; curl 92 HTTP/2 stream 0 was not closed cleanly: CANCEL (err 8)" };
    window.setTimeout(() => useShellStore.setState((current) => ({ rest: { ...current.rest, repository_clone: state === "clone-failed" ? failed : clone } }) as never));
  }
  if (kind !== "home_folder_list") return;
  // Answered after the ask returns, as a frame from hided arrives.
  window.setTimeout(() =>
    useShellStore.setState((current) => {
      const seq = current.homeFolderSeq + 1;
      const listing: HomeListing | null = LISTINGS[payload.path ?? ""] ?? null;
      const request = payload.path ?? "";
      const answered = { device_id: machine, request, listing, reason: listing ? null : "not_found", seq };
      return { homeFolderSeq: seq, homeFolders: { ...current.homeFolders, [homeFolderKey(machine, request)]: answered } };
    }),
  );
}

/** Types into a field as a person does, so React's own change handler sees it. */
function type(selector: string, text: string) {
  const field = document.querySelector<HTMLInputElement>(selector);
  if (!field) return;
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, text);
  field.dispatchEvent(new Event("input", { bubbles: true }));
}

const press = (selector: string) => document.querySelector<HTMLElement>(selector)?.click();

/** The presses that bring the dialog from its first view to the state, each after the answer before it has drawn. */
const STEPS: Record<AddProjectState, (() => void)[]> = {
  start: [() => press('[data-add-project-import-check="/srv/dev/api-server"]'), () => press('[data-add-project-import-check="/srv/dev/infra"]')],
  bot: [],
  adding: [() => press("[data-add-project-browse]")],
  outside: [() => press("[data-add-project-browse]")],
  list: [() => press("[data-add-project-browse]"), () => press('[data-folder-row="infra"]')],
  clone: [() => press('[data-add-project-way="clone"]'), () => type("[data-clone-url]", URL)],
  "clone-progress": [() => press('[data-add-project-way="clone"]'), () => type("[data-clone-url]", URL), () => press("[data-clone-submit]")],
  "clone-failed": [() => press('[data-add-project-way="clone"]'), () => type("[data-clone-url]", URL), () => press("[data-clone-submit]")],
  create: [() => press('[data-add-project-way="create"]'), () => type("[data-create-project-name]", "my-app")],
  "create-taken": [() => press('[data-add-project-way="create"]'), () => type("[data-create-project-name]", TAKEN)],
};

/** How long each step waits for the one before it: past the typed-ask delay and the answer's own timer. */
const STEP_MS = 400;

export function AddProjectScene({ params }: { params: URLSearchParams }) {
  const theme = params.get("theme") === "light" ? "light" : "dark";
  const lang = params.get("lang") ?? "ko";
  if (!["en", "ko", "ja", "zh-CN"].includes(lang)) throw new Error(`Unknown add project language ${lang}`);
  const state = (params.get("state") ?? STATES[0]) as AddProjectState;
  if (!(STATES as readonly string[]).includes(state)) throw new Error(`Unknown add project state ${state}`);
  const mac = ON_THIS_MAC.includes(state);
  const actions = useMemo(
    () =>
      createActions((event) => {
        answer(state, event.kind, event.payload as Payload);
        return true;
      }),
    [state],
  );
  useLayoutEffect(() => {
    // This Mac's folder window, as the desktop app's bridge answers it: the picked folder, at once.
    if (mac) window.hideHost = { kind: "electron", pickFolder: async () => PICKED } as never;
    useShellStore.setState({
      connection: "live",
      rest: {
        navigator: { devices: DEVICES, focused_device_id: mac ? LOCAL : BUILD, workspaces: [] },
        ui_state: { interface_language: lang, workspace_registrations: [{ id: 1, device_id: BUILD, path: `${HOME}/web` }, { id: 2, device_id: LOCAL, path: `${MAC_HOME}/projects/notes-app` }], device_add_project_folders: {} },
        status: { last_error: null },
        repository_clone: null,
      },
      pathRefusal: null,
    } as never);
    if (state === "bot") actions.openAddProject(null, { purpose: "bot_start_folder", onAdded: () => {} });
    else useUiStore.getState().openOverlay("add_project");
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
    return () => {
      if (mac) delete window.hideHost;
    };
  }, [theme, lang, state]);
  useLayoutEffect(() => {
    const timers = STEPS[state].map((step, at) => window.setTimeout(step, STEP_MS * (at + 1)));
    return () => timers.forEach((timer) => window.clearTimeout(timer));
  }, [state]);
  return (
    <>
      <InterfaceLanguageBoundary />
      <TooltipProvider>
        <div className="min-h-screen w-full bg-background text-foreground" data-gallery-scene="add-project" data-scene-ready="true">
          <AddProjectDialog actions={actions} />
        </div>
      </TooltipProvider>
    </>
  );
}
