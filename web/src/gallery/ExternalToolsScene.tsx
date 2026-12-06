// Production Settings › 외부 연결 with invented connections (PRD
// external-connections B20-B27, B30; final3.html ⑤): `state=pending` (two
// requests over the lists), `line` (the 내 차례 rows of two waiting requests and
// the arrival notice, B21, B22), `connected`, `invites` (codes that wait for their
// AI, one run out), `empty`, and `off` (Hide Bot switched off). Making a
// connection, a new code, approve, refuse, cancel and disconnect move the
// invented section as the core would, with an invented code. No daemon and no keys.
import { useEffect, useLayoutEffect, useMemo, useState } from "react";
import { configureAccessCalls, receiveAccessResult, type AccessCall } from "../accessCall";
import { createActions, type Actions } from "../actions";
import { ConnectionRequestToasts } from "../components/connection-request-toasts";
import { SidebarConnectionRow } from "../components/sidebar-connection-row";
import { ToastStack } from "../components/ui/toast";
import { TooltipProvider } from "../components/ui/tooltip";
import { InterfaceLanguageBoundary } from "../i18n/client";
import { NOTHING_UNDER_WAY } from "../pairing";
import { ExternalToolsTab } from "../settings/ExternalToolsTab";
import type { AccessConnection, AccessInvite, AccessMode, AccessSection } from "../snapshot";
import { useShellStore } from "../store";

const MINUTE = 60_000;

const FULL: AccessMode = { kind: "full" };
const BOT: AccessMode = { kind: "bot", bot: "b1" };

function connection(id: string, name: string, mode: AccessMode, agents: number, missions: number, lastUsedMinutes: number, posts = 0): AccessConnection {
  const now = Date.now();
  return { id, name, mode, program: `/usr/local/bin/${name}`, created_ms: now - 20 * 86_400_000, last_used_ms: now - lastUsedMinutes * MINUTE, post_count: posts, agent_count: agents, mission_count: missions };
}

/** The Hide bots the lists name: Hide, 크리에이터 and 강의준비, as final3.html draws them. */
const BOTS = [["hide", "Hide"], ["b0", "크리에이터"], ["b1", "강의준비"]].map(([id, name], index) => ({
  id, name, default: index === 0, look: index === 0 ? null : { animal: index === 1 ? "fox" : "otter", color: index === 1 ? "coral" : "teal" }, look_picked: false, photo: null,
  agent: "claude", model: null, effort: null, selection: { agent: "claude", model: null, effort: null }, project: null, words: "", memory: false, memory_problem: null, threads: 1, running: 0,
}));

const CODE_MINUTES = 10;
const GALLERY_CODE = "K7Q4-MZ2P-X3RD";

function invite(id: string, name: string, mode: AccessMode, madeMs: number): AccessInvite {
  return { id, name, mode, created_ms: madeMs, expires_ms: madeMs + CODE_MINUTES * MINUTE };
}

/** The core's answer to Settings' call, on the invented section: a made bot with an invented code. */
function answerCall(call: AccessCall): { ok: true; value: { id: string; name: string; mode: AccessMode; code: string; expires_ms: number } } | { ok: false; code: string } {
  const current = useShellStore.getState().access;
  if (!current) return { ok: false, code: "access_unavailable" };
  const now = Date.now();
  if (call.call === "invite") {
    const taken = [...current.connections, ...current.invites, ...current.pending].some((one) => one.name.toLowerCase() === call.name.toLowerCase());
    if (taken) return { ok: false, code: "access_name_taken" };
    const made = invite(`gallery-inv-${now}`, call.name, call.mode, now);
    useShellStore.setState({ access: { ...current, invites: [...current.invites, made] } });
    return { ok: true, value: { ...made, code: GALLERY_CODE } };
  }
  const found = current.invites.find((one) => one.id === call.id);
  if (!found) return { ok: false, code: "access_invite_gone" };
  if (call.call === "renew") {
    const renewed = { ...found, created_ms: now, expires_ms: now + CODE_MINUTES * MINUTE };
    useShellStore.setState({ access: { ...current, invites: current.invites.map((one) => (one.id === found.id ? renewed : one)) } });
    return { ok: true, value: { ...renewed, code: GALLERY_CODE } };
  }
  return found.expires_ms > now ? { ok: true, value: { ...found, code: GALLERY_CODE } } : { ok: false, code: "access_invite_expired" };
}

function fixture(state: string): AccessSection {
  const now = Date.now();
  return {
    machine: "gallery", limit: 16,
    pending: state === "pending" ? [
      { id: "gallery-req-1", name: "claude-code", mode: BOT, program: "/usr/local/bin/claude", requested_ms: now - MINUTE },
      { id: "gallery-req-2", name: "nightly-script", mode: FULL, program: "/usr/local/bin/nightly", requested_ms: now - 3 * MINUTE },
    ] : [],
    invites: state === "invites" ? [invite("gallery-inv-1", "Hermes", BOT, now - 2 * MINUTE), invite("gallery-inv-2", "nightly-report", FULL, now - 12 * MINUTE)] : [],
    connections: state === "empty" ? [] : [
      connection("gallery-conn-1", "hoyeon", FULL, 4, 1, 16 * 24 * 60),
      connection("gallery-conn-2", "hyodotmouse", FULL, 0, 0, 11 * 24 * 60),
      connection("gallery-conn-3", "Hermes", BOT, 0, 0, 3, 12),
    ],
  };
}

/** The rows and the notice: the first request waits as the window opens, the second arrives after it. */
function RequestLines({ actions }: { actions: Actions }) {
  const [arrived, setArrived] = useState(false);
  const waiting = useMemo(() => {
    const since_unix_ms = Date.now() - 2 * MINUTE;
    return [
      { id: "gallery-req-1", line: "gallery-req-1", name: "orca-bot", since_unix_ms },
      { id: "gallery-req-2", line: "gallery-req-2", name: "claude-code", bot: "강의준비", since_unix_ms },
    ];
  }, []);
  useEffect(() => {
    const shown = arrived ? waiting : waiting.slice(0, 1);
    useShellStore.setState((state) => ({ rest: { ...state.rest, navigator: { devices: [{ id: "local", kind: "local", agent_scope: { connection_requests: shown } }] } } }) as never);
    setArrived(true);
  }, [arrived, waiting]);
  return (
    <div className="relative h-screen w-full bg-background">
      <ul className="w-(--size-sidebar-min) bg-sidebar py-sm">
        {waiting.map((request) => <SidebarConnectionRow key={request.id} ask={{ ...request, device_id: "local" }} inset="var(--spacing-md)" actions={actions} />)}
      </ul>
      <ToastStack><ConnectionRequestToasts actions={actions} /></ToastStack>
    </div>
  );
}

export function ExternalToolsScene({ params }: { params: URLSearchParams }) {
  const state = params.get("state") ?? "pending";
  const language = params.get("lang") ?? "ko";
  const theme = params.get("theme") ?? "dark";
  const scale = params.get("scale") === "large" ? 17 / 13 : 1;
  const actions = useMemo(() => createActions((event) => {
    const current = useShellStore.getState().access;
    if (!current) return true;
    const id = (event.payload as { id?: string }).id;
    if (event.kind === "access_refuse") useShellStore.setState({ access: { ...current, pending: current.pending.filter((one) => one.id !== id) } });
    if (event.kind === "access_approve") {
      const request = current.pending.find((one) => one.id === id);
      if (request) useShellStore.setState({ access: { ...current, pending: current.pending.filter((one) => one.id !== id), connections: [...current.connections, { ...connection(request.id, request.name, request.mode, 0, 0, 0), program: request.program }] } });
    }
    if (event.kind === "access_revoke") useShellStore.setState({ access: { ...current, connections: current.connections.filter((one) => one.id !== id) } });
    if (event.kind === "access_invite_cancel") useShellStore.setState({ access: { ...current, invites: current.invites.filter((one) => one.id !== id) } });
    return true;
  }), []);
  useLayoutEffect(() => {
    const before = configureAccessCalls((event) => {
      const { request_id, call } = event.payload as { request_id: string; call: AccessCall };
      queueMicrotask(() => receiveAccessResult({ request_id, ...answerCall(call) }));
      return true;
    });
    return () => void configureAccessCalls(before);
  }, []);
  useLayoutEffect(() => {
    // This machine's own window, which makes, approves and changes bots; another machine's view lists them only.
    useShellStore.setState({ connection: "live", access: fixture(state), pairing: NOTHING_UNDER_WAY, desk: { settings: { enabled: state !== "off" }, bots: BOTS, lane: {} }, rest: { ui_state: { interface_language: language }, navigator: { devices: [{ id: "local", kind: "local", label: null, machine_name: "studio-mac" }] } } } as never);
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
    document.documentElement.style.setProperty("--interface-scale", String(scale));
    return () => { document.documentElement.style.removeProperty("--interface-scale"); };
  }, [state, language, theme, scale]);
  return <TooltipProvider><InterfaceLanguageBoundary />
    <div className="flex bg-background" data-gallery-scene="external-tools" data-scene-ready="true">
      {state === "line" ? <RequestLines actions={actions} /> : (
        <div className="w-full max-w-[calc(var(--size-settings-sheet-w)-var(--size-settings-nav-w))] px-lg py-lg">
          <ExternalToolsTab actions={actions} />
        </div>
      )}
    </div>
  </TooltipProvider>;
}
