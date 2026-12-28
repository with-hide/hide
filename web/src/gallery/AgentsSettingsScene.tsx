// Settings › Agents over invented wire values, for review captures: every
// installed agent on one line, a broken one with its one problem line, Codex
// on 직접 입력, Grok with the 일부 기능 chip and Pi with no permission
// question; `state=added` adds 직접 추가 as frame ① draws it (an agent that
// talks, one that cannot, one whose test failed), `state=empty` frame ①-b,
// `state=info` frame ①-c with the ⓘ open, `state=add` the 에이전트 추가 dialog
// (frame ②) with a name typed, `state=definitions` a file Hide left out, and
// `state=copies` the copies of a built-in agent: one that is ready, one whose
// program is not here, one with no folder of its own and one of an agent
// whose copies Hide cannot start.
// The page takes the window's width up to the sheet's, so a narrow
// window draws it as a phone or a narrow sheet would. Which pieces
// are broken and what each start runs is the core's and is tested there.
import { useEffect, useLayoutEffect, useMemo } from "react";
import { createActions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import { InterfaceLanguageBoundary } from "../i18n/client";
import { AgentsTab } from "../settings/AgentsTab";
import type { AgentCopy, KitAgent, KitFeatureId, KitPiece } from "../snapshot";
import { setAgentCopies } from "../agentAdapters";
import { useShellStore } from "../store";

const FEATURES: KitFeatureId[] = ["skill", "guidance", "letters", "bell", "memory", "sleep", "fork", "start", "titles"];
const ok: KitPiece = { state: "installed", why: null, location: null, repairs: false };

const agent = (id: string, label: string, over: Partial<KitAgent> = {}): KitAgent => ({
  id,
  label,
  availability: "available",
  enabled: true,
  chosen: true,
  skill: ok,
  hook: ok,
  partial: false,
  features: FEATURES.map((feature) => ({ id: feature, supported: true })),
  sessions: 0,
  doc_url: "",
  update: null, ...over,
});

function agents(state: string): KitAgent[] {
  const broken = state === "broken";
  return [
    agent("claude-code", "Claude Code", { sessions: 12 }),
    agent("codex", "Codex", { sessions: 3, ...(broken ? { hook: { state: "removed", why: { cause: "taken_out" }, location: "/Users/me/.codex/hooks.json", repairs: true } } : {}) }),
    agent("grok", "Grok", { partial: true, sessions: null, features: FEATURES.map((feature) => ({ id: feature, supported: !["letters", "memory"].includes(feature) })) }),
    agent("pi", "Pi", broken ? { hook: { state: "failed", why: { cause: "not_changed" }, location: "/Users/me/.pi/agent/extensions/hide.ts", repairs: true } } : {}),
    agent("omp", "omp", { availability: "not_installed", enabled: false, chosen: false }),
    agent("antigravity", "Antigravity", { availability: "not_installed", enabled: false, chosen: false }),
  ];
}

const LEFT_OUT = {
  rejected: [
    { file: "mypi.toml", path: "/Users/me/.hide/agents/mypi.toml", reason: "mypi.toml: based_on foo is not a built-in agent" },
    { file: "tool.toml", path: "/Users/me/.hide/agents/tool.toml", reason: "tool.toml: program pi is taken by pi" },
  ],
  unreadable: null,
  added: [],
};

// Invented agents a definition file adds, with no picture: each wears the neutral mark (design 10).
const ADDED = {
  rejected: [],
  unreadable: null,
  added: [
    { id: "openclaw", name: "OpenClaw", file: "openclaw.toml", path: "/Users/me/.hide/agents/openclaw.toml", talk: { test: "passed", reason: null }, on: true },
    { id: "muser", name: "Muser", file: "muser.toml", path: "/Users/me/.hide/agents/muser.toml", talk: null, on: true },
    { id: "pickle", name: "Pickle", file: "pickle.toml", path: "/Users/me/.hide/agents/pickle.toml", talk: { test: "untested", reason: "pickle-cli", cause: "program_missing" }, on: true },
  ],
};

// Invented copies of built-in agents; the machine lists the ones Hide starts as profiles of their own.
const copy = (id: string, name: string, based_on: string, start: AgentCopy["start"]) => ({ id, name, based_on, start });
const COPIED = [copy("mytool", "My Tool", "pi", "starts"), copy("other", "Other", "codex", "starts"), copy("plain", "Plain", "claude-code", "no_folder"), copy("fixed", "Fixed", "omp", "base_unsupported")];
const COPIES = {
  rejected: [{ file: "twice.toml", path: "/Users/me/.hide/agents/twice.toml", reason: "twice.toml: home ~/.mytool is taken by mytool; each agent needs a folder of its own" }],
  unreadable: null,
  copies: COPIED,
  added: COPIED.map(({ id, name }) => ({ id, name, file: `${id}.toml`, path: `/Users/me/.hide/agents/${id}.toml`, talk: null, on: true })),
};
const COPY_PROFILES = {
  state: "listed",
  version: 1,
  defaults: {},
  profiles: [
    { id: "file-mytool", kind: "mytool", name: "My Tool", hook: ok },
    { id: "file-other", kind: "other", name: "Other", hook: { state: "absent", why: { cause: "program_missing", value: "other-cli" }, location: null, repairs: false } },
  ],
};

const DEFINITIONS: Record<string, unknown> = { copies: COPIES, definitions: LEFT_OUT, added: ADDED, info: ADDED, add: ADDED, empty: { rejected: [], unreadable: null, added: [] } };

export function AgentsSettingsScene({ params }: { params: URLSearchParams }) {
  const theme = params.get("theme") === "light" ? "light" : "dark";
  const state = params.get("state") ?? "healthy";
  if (!["healthy", "broken", "definitions", "added", "empty", "info", "add", "copies"].includes(state)) throw new Error(`Unknown Agents settings scene state ${state}`);
  const lang = params.get("lang") ?? "ko";
  if (!["en", "ko", "ja", "zh-CN"].includes(lang)) throw new Error(`Unknown Agents settings language ${lang}`);
  const actions = useMemo(() => createActions(() => true), []);
  useLayoutEffect(() => {
    setAgentCopies(state === "copies" ? COPIED : undefined);
    useShellStore.setState({
      connection: "live",
      rest: {
        status: DEFINITIONS[state] ? { agent_definitions: DEFINITIONS[state] } : {},
        navigator: {
          siblings_shown: 5,
          focused_device_id: "local",
          devices: [{ id: "local", kind: "local", label: null, machine_name: "Mac", state: "local", kit: { unavailable: null, busy: false, components: [{ id: "cli", state: "installed" }], agents: agents(state), offers_reinstall: false, problems: [], shares_account_with: null, ...(state === "copies" ? { profiles: COPY_PROFILES } : {}) } }],
        },
        ui_state: {
          interface_language: lang,
          agent_permissions: { codex: { mode: "custom", text: "--full-auto", options: ["--full-auto"] } },
          device_agent_permissions: {},
          agent_usage_limit_ignored: ["claude-code"],
        },
      },
    } as never);
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
  }, [state, theme, lang]);
  // The ⓘ and the dialog open as the operator opens them, by their buttons.
  useEffect(() => {
    if (state === "info") document.querySelector<HTMLElement>("[data-agents-added-info]")?.click();
    if (state !== "add") return;
    document.querySelector<HTMLElement>("[data-agents-add]")?.click();
    requestAnimationFrame(() => {
      const field = document.querySelector<HTMLInputElement>("[data-agents-add-name]");
      if (!field) return;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, "Hermes");
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
  }, [state]);
  return (
    <TooltipProvider>
      <InterfaceLanguageBoundary />
      <div
        className="w-full max-w-[calc(var(--size-settings-sheet-w)-var(--size-settings-nav-w))] bg-background px-lg py-lg"
        data-gallery-scene="agents-settings"
        data-scene-ready="true"
      >
        <AgentsTab actions={actions} />
      </div>
    </TooltipProvider>
  );
}
