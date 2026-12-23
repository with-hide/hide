// Settings of a Windows PC's Hide, opened in two windows (docs/UI_BEHAVIOR.md,
// Settings: each machine's install kit): `window=remote` is the PC's screen
// that a Mac shows, whose desktop app calls the PC `window`, and
// `window=own` is the PC's own window. The PC's own row carries no system in
// the remote case, as a core that has not told one, so the title comes from
// what the showing window says alone. The bridge here is a stand-in for the
// desktop's remote preload: it says only who shows the screen.
// `copy=<state>` draws mockup v3 of mission-121's settings copy on the PC's
// screen: the window's MacBook Pro copying its settings there, in one of the
// copy's states (asking, offered, failed, applying, applied). The result
// shows Skills & MCP failed for the one skill the server's git could not
// read, and the MCP server whose key is left to type there. `tab=skills`
// opens Skills & MCP with a connected Mac mini beside the PC, each with a
// store, where a device's store offers no copy of its own any more: the
// settings copy carries it.
import { ACCENT_STORED_HEX } from "../generated/accents";
import { useEffect, useLayoutEffect, useMemo } from "react";
import { createActions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import { InterfaceLanguageBoundary } from "../i18n/client";
import { NOTHING_UNDER_WAY, type Peer } from "../pairing";
import type { SettingsCopy } from "../settingsCopy";
import { SettingsGate } from "../SettingsSheet";
import type { Device, DeviceHost } from "../snapshot";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import { EMPTY_GALLERY_SCOPE } from "./agentScopes";
import { blankPeer } from "../blankRows";

/** What the showing Mac calls the PC in the remote case. */
const SHOWN_AS = "window";

/** The PC's own window knows its system, as its desktop app tells it. */
const PC_HOST: DeviceHost = { consent: "this_machine", helper_root: null, cli_dir: null, contract: 1, bound_identity: null, granted_at_unix_ms: null, state: "ready", message: null, platform: "windows x86_64", helper_path: null };

/** The window's computer, as the PC's core lists it. */
const MAC_KEY = "ab".repeat(32);
const MAC: Peer = { ...blankPeer(), key: MAC_KEY, device_id: "macbook", name: "MacBook Pro", opened_by: "active", connected: true, settings_copy: true };

/** The MacBook Pro's store as the copy carries it: twelve skills, two from git and the rest from folders, and three MCP servers. */
const STORE = [
  { kind: "skill", name: "archify", source: { kind: "git", url: "https://github.com/acme/archify", commit: "4f2a9c1", path: "" }, on: true, digest: "a1" },
  { kind: "skill", name: "release-notes", source: { kind: "git", url: "https://github.com/acme/release-notes", commit: "9b31e07" }, on: true, digest: "a2" },
  ...["review", "plan", "explain", "ship", "triage", "pdf", "slides", "notes", "sql", "deploy"].map((name, index) => ({ kind: "skill", name, source: { kind: "folder", path: `~/skills/${name}` }, on: true, digest: `b${index}` })),
  ...["github", "linear", "postgres"].map((name, index) => ({ kind: "mcp", name, source: { kind: "pasted" }, on: true, digest: `c${index}` })),
] as NonNullable<SettingsCopy["from"]>["skills"];

/** Mockup v3's copy: the PC has its defaults, so every item but Sleep after differs. */
function mockCopy(state: SettingsCopy["state"]): SettingsCopy {
  const applied = state === "applied";
  return {
    state,
    from:
      state === "asking" || state === "failed"
        ? null
        : {
            appearance: { color_theme: "hide", theme: "dark", accent_hex: ACCENT_STORED_HEX.lime, font_size: 13, terminal_font_size: 14, terminal_font_family: "JetBrains Mono", rail_counts_shown: true },
            mission: { concurrency: 4, default_scope: "merge", clean_merged: true, default_strength: "thorough" },
            models: [{ agent: "claude-code", model: "opus", purpose: "" }, { agent: "codex", model: "gpt-6", purpose: "" }, { agent: "claude-code", profile: "work", purpose: "" }],
            hide_ai: { enabled: true, runs_on: { agent: "claude", model: "sonnet" }, fallback: [{ agent: "codex", model: "" }] },
            sleep_after: { hours: 12 },
            labs: { desk: true },
            skills: STORE,
            agents: [{ agent: "claude-code", on: true }, { agent: "codex", on: true }, { agent: "grok", on: true }],
            profiles: [{ agent: "claude-code", name: "work", account: "~/.claude-work", variables: [] }, { agent: "codex", name: "opengateway", variables: ["OPENAI_API_KEY"] }],
          },
    rows:
      state === "asking" || state === "failed"
        ? []
        : [
            { item: "appearance", same: false, outcome: applied ? "copied" : null },
            { item: "mission", same: false, outcome: applied ? "copied" : null },
            { item: "models", same: false, outcome: applied ? "copied" : null },
            { item: "hide_ai", same: false, outcome: applied ? "copied" : null },
            { item: "sleep_after", same: true, outcome: null },
            { item: "labs", same: false, outcome: applied ? "copied" : null },
            { item: "skills", same: false, outcome: applied ? "failed" : null, ...(applied ? { not_copied: [{ kind: "skill" as const, name: "release-notes", cause: "no_access" as const }] } : {}) },
            { item: "agents", same: false, outcome: applied ? "copied" : null, not_installed: ["grok"] },
            { item: "profiles", same: false, outcome: applied ? "copied" : null },
          ],
    follow_ups: applied
      ? [
          { kind: "agent_sign_in", agent: "claude-code" },
          { kind: "agent_sign_in", agent: "codex" },
          { kind: "profile_variable", agent: "codex", profile: "opengateway", variable: "OPENAI_API_KEY" },
          { kind: "code_host_sign_in", host: "github", command: "gh auth login" },
          { kind: "mcp_key", server: "github", key: "GITHUB_PERSONAL_ACCESS_TOKEN" },
        ]
      : [],
  };
}

const COPY_STATES: readonly SettingsCopy["state"][] = ["asking", "offered", "failed", "applying", "applied"];

/** Puts the stand-in bridge on the page before anything hears the viewer. */
function standInBridge(lang: string, name: string): void {
  (window as unknown as { hideRemote?: unknown }).hideRemote = {
    bridge: 1,
    socket: { events: () => undefined, open: () => undefined, send: () => undefined, close: () => undefined },
    clipboardWrite: async () => false,
    onMenuCommand: () => undefined,
    onVisible: () => undefined,
    onViewer: (listener: (viewer: { language: string; name: string | null }) => void) => listener({ language: lang, name }),
  };
}

/** A machine's agents and store, as its kit reports them. */
function kitWithStore(names: readonly string[]) {
  const agents = [{ id: "claude-code", label: "Claude Code", availability: "available", enabled: true, chosen: false, skill: { state: "installed", why: null, location: null }, hook: null, doc_url: "https://example.test" }];
  const items = names.map((name) => ({ id: `skill:${name}`, kind: "skill", name, source: { kind: "folder", path: `/Users/al/skills/${name}` }, version: { kind: "folder" }, on: true, cells: [{ column: "claude", state: "on" }] }));
  const store = { columns: { skill: [{ id: "claude", agents: ["claude-code"] }], mcp: [{ id: "claude", agents: ["claude-code"] }] }, items, unmanaged: [], trash: [], previews: [], diffs: [], home: "/Users/al" };
  return { unavailable: null, busy: false, components: [{ id: "cli", state: "installed" }], agents, offers_reinstall: false, problems: [], shares_account_with: null, store };
}

export function RemoteSettingsScene({ params }: { params: URLSearchParams }) {
  const theme = params.get("theme") === "light" ? "light" : "dark";
  const lang = params.get("lang") ?? "ko";
  if (!["en", "ko", "ja", "zh-CN"].includes(lang)) throw new Error(`Unknown language ${lang}`);
  const shown = params.get("window") ?? "remote";
  if (shown !== "remote" && shown !== "own") throw new Error(`Unknown settings window ${shown}`);
  const copy = params.get("copy") as SettingsCopy["state"] | null;
  if (copy !== null && (!COPY_STATES.includes(copy) || shown !== "remote")) throw new Error(`Unknown settings copy ${copy}`);
  const tab = params.get("tab") ?? "general";
  if (tab !== "general" && tab !== "skills") throw new Error(`Unknown settings tab ${tab}`);
  // The copy's sentences name the server, so its states call it as the mockup does.
  if (shown === "remote") standInBridge(lang, copy ? "Mac mini" : SHOWN_AS);
  const actions = useMemo(() => createActions(() => true), []);
  useLayoutEffect(() => {
    const pc: Device = { agent_scope: EMPTY_GALLERY_SCOPE, id: "windows-pc", label: null, machine_name: "DESKTOP-7Q2", kind: "local", state: "local", message: null, ssh_alias: null, agent_count: 0, test: null, ...(shown === "own" ? { host: PC_HOST } : {}), ...(tab === "skills" ? { kit: kitWithStore(["archify", "review"]) } : {}) } as unknown as Device;
    const mini = { ...pc, id: "mac-mini", machine_name: "Mac mini", kind: "remote", state: "ready", host: undefined, kit: kitWithStore(["archify", "review", "plan", "notes"]) } as unknown as Device;
    useShellStore.setState({
      connection: "live",
      pairing: NOTHING_UNDER_WAY,
      viewerKey: copy ? MAC_KEY : null,
      rest: {
        navigator: { devices: tab === "skills" ? [pc, mini] : [pc], peers: copy ? [MAC] : [], focused_device_id: "windows-pc", workspaces: [] },
        // The preview is drawn before the result: the copy's state moves on once its dialog is open (below).
        status: { remote: [], ...(copy ? { settings_copy: { [MAC_KEY]: mockCopy(copy === "applying" || copy === "applied" ? "offered" : copy) } } : {}) },
        ui_state: { interface_language: lang as "en" | "ko" | "ja" | "zh-CN" },
      },
    } as never);
    useUiStore.setState({ overlay: "settings", settingsTab: tab });
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
  }, [theme, lang, shown, copy, tab]);
  // The dialog opens as the operator opens it: the header's button, then for a result the preview's Copy.
  useEffect(() => {
    if (!copy) return;
    // Each press waits for the frame that draws its button.
    const press = (selector: string, then: () => void) => {
      const button = document.querySelector<HTMLButtonElement>(selector);
      if (!button) return void requestAnimationFrame(() => press(selector, then));
      button.click();
      then();
    };
    press("[data-settings-copy-open]", () => {
      if (copy !== "applying" && copy !== "applied") return;
      press("[data-settings-copy-apply]", () => {
        const rest = useShellStore.getState().rest as unknown as { status: { settings_copy: Record<string, SettingsCopy> } };
        const result = copy === "applying" ? { ...mockCopy("applied"), state: "applying" as const, follow_ups: [], rows: mockCopy("applied").rows.map((row) => ({ ...row, outcome: null })) } : mockCopy("applied");
        useShellStore.setState({ rest: { ...rest, status: { ...rest.status, settings_copy: { [MAC_KEY]: result } } } } as never);
      });
    });
  }, [copy]);
  return (
    <TooltipProvider>
      <InterfaceLanguageBoundary />
      <div className="h-screen w-full bg-background" data-gallery-scene="remote-settings" data-scene-window={shown} data-scene-ready="true" />
      <SettingsGate actions={actions} />
    </TooltipProvider>
  );
}
