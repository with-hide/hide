// Add device › SSH 서버 over an invented Windows PC (PRD wsl-device B4;
// mission-127, Doop ⑥): its WSL distributions above an ssh config Host, each
// state a row can be in.
// It proves the rendered rows; the listing itself is the daemon's.
// `view=devices` is Settings › Devices on the same PC with its connected WSL
// distribution beside an SSH device (B5): the name and where it is.
// `view=sign-in` and `view=failures` are its SSH devices waiting on the
// operator (PRD system-ssh-device-link B4-B14) and stopped in each of the
// three failure states, sign in, server key and cannot connect, on a Mac, or
// with `system=windows` on the PC.
// `look=ready|restart|windows|password|update_there|not_running|stopped|older|sign_in` is
// what a chosen SSH Host answers the dialog (PRD device-connect-iroh B7;
// operator decision 2026-11-28): choose `studio` and the card under it says
// what it was read as, with `서버로 연결` where its own Hide runs (`restart`:
// a Mac with automatic login off, said on the card) and `SSH로만 추가` beside
// it, or the one line of why where it cannot be a server, with `연결`
// (`stopped`: a Hide no app opens that is not running, which the press
// starts; `older`: an older one no app opens, which the press updates); with
// no `look` it runs no Hide and can take one, and the card says Hide is
// installed there. `mini` and
// WSL Debian are added, each with its way to its device's
// 서버로 연결.
import { useLayoutEffect, useMemo } from "react";
import { createActions } from "../actions";
import { Dialog, DialogBody, DialogContent, DialogHeader, DialogTitle } from "../components/ui/dialog";
import { TooltipProvider } from "../components/ui/tooltip";
import { InterfaceLanguageBoundary, useInterfaceTranslation } from "../i18n/client";
import { AddDevice } from "../settings/AddDevice";
import { DevicesTab } from "../settings/DevicesTab";
import { NOTHING_UNDER_WAY, type SshLook, type SwitchCondition } from "../pairing";
import type { Device, DeviceHost, DeviceProblem, DeviceSignIn, SshHosts, WslDistribution } from "../snapshot";
import { useShellStore } from "../store";
import { EMPTY_GALLERY_SCOPE } from "./agentScopes";
import { blankDevice } from "../blankRows";

const distro = (name: string, over: Partial<WslDistribution> = {}): WslDistribution => ({ name, device_name: `WSL ${name}`, wsl_version: 2, default: false, added_as: null, problem: null, ...over });

const HOSTS: SshHosts = {
  state: "ready",
  truncated: false,
  hosts: [
    { alias: "studio", address: "you@studio.example:22", added_as: null, problem: null },
    { alias: "mini", address: "you@mini.example:22", added_as: "Mac mini", problem: null },
  ],
  wsl: [
    distro("Ubuntu-24.04", { default: true }),
    distro("Debian", { added_as: "WSL Debian" }),
    distro("Fedora", { problem: "setup_unfinished" }),
    distro("Ubuntu-20.04", { wsl_version: 1, problem: "wsl1" }),
  ], wsl_problem: null,
};

const WSL_ID = "wsl-ubuntu-24-04-5d1c2a7e";
const host = (platform: string): DeviceHost => ({ consent: "granted", helper_root: "~/.hide/host-helper", cli_dir: "~/.local/bin", contract: 1, bound_identity: null, granted_at_unix_ms: 1, state: "ready", message: null, platform, helper_path: null });
const device = (id: string, over: Partial<Device>): Device => ({ ...blankDevice(), agent_scope: EMPTY_GALLERY_SCOPE, id, label: null, kind: "remote", state: "ready", message: null, ssh_alias: null, agent_count: 0, test: null, ...over });

/** This PC, its WSL Ubuntu and an SSH studio, both connected. */
const DEVICES: Device[] = [
  device("local", { kind: "local", state: "local", host: { ...host("windows x86_64"), consent: "this_machine" } }),
  device(WSL_ID, { label: "WSL Ubuntu-24.04", wsl_distro: "Ubuntu-24.04", host: { ...host("linux x86_64"), windows_drives: "/mnt" } }),
  device("studio", { label: "studio", ssh_alias: "studio", host: host("macos aarch64") }),
];

/** The devices the added rows name, each opened from its row's 서버로 연결 › (with-hide/hide issue 3007). */
const ADDED: Device[] = [
  device("mini", { label: "Mac mini", ssh_alias: "mini", host: host("macos aarch64") }),
  device("wsl-debian-3f2a", { label: "WSL Debian", wsl_distro: "Debian", host: host("linux x86_64") }),
];

const MAC = device("local", { kind: "local", state: "local", host: { ...host("macos aarch64"), consent: "this_machine" } });
const waiting = (id: string, sign_in: DeviceSignIn | null, problem: DeviceProblem | null = null): Device =>
  device(id, { label: id, ssh_alias: id, state: "unavailable", sign_in, problem, host: { ...host("macos aarch64"), state: sign_in ? "connecting" : "unavailable" } });
const failed = (id: string, problem: DeviceProblem, message: string | null = null): Device => ({ ...waiting(id, null, problem), message });

/** What each SSH device waits on from the operator (B4, B6, B8, B9, B11, B12, B14). */
const SIGN_IN: Device[] = [
  waiting("studio", { question: 4, key_command: "ssh-add --apple-use-keychain ~/.ssh/id_ed25519", kind: "secret", prompt: "Enter passphrase for key '/Users/example/.ssh/id_ed25519':", key_file: "/Users/example/.ssh/id_ed25519" }),
  waiting("build-box", { question: 2, key_command: null, kind: "host_key", host: "[build-box.example]:2222", fingerprint: "SHA256:Jq8F2n1xR0a+e3uY7kz6m4W0cB9vT5pLhGd2sQ1oE8I" }),
  waiting("lab", { question: 3, key_command: null, kind: "browser", url: "https://login.tailscale.com/a/7f3e9c21d4" }),
  waiting("yubi-mini", { question: 5, key_command: null, kind: "touch", prompt: "Confirm user presence for key ED25519-SK SHA256:Qw3r…" }),
  waiting("pi", null, "sign_in_needed"),
];

/**
 * The failure states a device row draws: sign in (needed, refused), the
 * changed server key, cannot connect over ssh's last line or Hide's sentence
 * where ssh has none, a Hide an update replaced, which only opening Hide
 * again mends, and a Windows PC where Hide did not start.
 */
const FAILURES: Device[] = [
  failed("studio", "sign_in_needed"),
  failed("build-box", "sign_in_refused"),
  failed("lab", "host_key_changed"),
  failed("edge", "cannot_connect", "tailscale: tailnet policy does not permit you to SSH to this node"),
  failed("pi", "cannot_connect", "ssh: Could not resolve hostname pi: nodename nor servname provided, or not known"),
  failed("ci", "cannot_connect", "kex_exchange_identification: read: Connection reset by peer"),
  failed("old-box", "openssh_old"),
  failed("tower", "ssh_missing"),
  failed("mac-mini", "hide_updated"),
  // Windows refused to start Hide by a policy (Smart App Control's 4551), the code its start script answered.
  { ...failed("office-pc", "windows_not_started"), host: { consent: "granted", helper_root: "~/.hide/host-helper", cli_dir: null, contract: 3, bound_identity: null, granted_at_unix_ms: 1, state: "unavailable", message: null, platform: "windows x86_64", helper_path: null } },
];

/** What a chosen Host answers, by the scene's `look`: its own Hide, the system its account runs, why no Hide can be started there, and where one that runs Hide stands on the switch rule. */
const LOOKS: Record<string, { looked: SshLook; system: string | null; leaves: string | null; condition?: SwitchCondition }> = {
  install: { looked: { state: "absent" }, system: "linux", leaves: null },
  ready: { looked: { state: "ready" }, system: "macos", leaves: null, condition: { kind: "auto_login_on" } },
  restart: { looked: { state: "ready" }, system: "macos", leaves: null, condition: { kind: "auto_login_off", how: true } },
  windows: { looked: { state: "absent" }, system: "windows", leaves: "windows" },
  password: { looked: { state: "not_reached" }, system: null, leaves: null },
  update_there: { looked: { state: "update_there" }, system: "windows", leaves: null },
  not_running: { looked: { state: "not_running", system: "linux" }, system: "linux", leaves: null },
  stopped: { looked: { state: "not_running", system: "linux", app: false }, system: "linux", leaves: null },
  older: { looked: { state: "update_here" }, system: "linux", leaves: null },
  sign_in: { looked: { state: "not_running", system: "macos" }, system: "macos", leaves: null },
};

export function AddDeviceScene({ params }: { params: URLSearchParams }) {
  const theme = params.get("theme") === "light" ? "light" : "dark";
  const lang = params.get("lang") ?? "ko";
  if (!["en", "ko", "ja", "zh-CN"].includes(lang)) throw new Error(`Unknown add device language ${lang}`);
  const view = params.get("view") ?? "add";
  if (view !== "add" && view !== "devices" && view !== "sign-in" && view !== "failures") throw new Error(`Unknown add device view ${view}`);
  const windows = params.get("system") === "windows";
  const look = params.get("look");
  if (look !== null && !(look in LOOKS)) throw new Error(`Unknown add device look ${look}`);
  const actions = useMemo(
    () =>
      createActions((event) => {
        // The chosen Host or distribution answers the dialog's one question: its own Hide, or none there.
        if (event.kind === "pairing_look_ssh" || event.kind === "pairing_look_wsl") {
          const { request_id } = event.payload as { request_id: string };
          const said = event.kind === "pairing_look_wsl" ? { looked: { state: "absent" as const }, system: "linux", leaves: null } : LOOKS[look ?? "install"]!;
          queueMicrotask(() => useShellStore.setState({ pairingResult: { verb: event.kind.slice("pairing_".length), ok: true, request_id, ...said } }));
        }
        return true;
      }),
    [look],
  );
  useLayoutEffect(() => {
    const ssh = view === "sign-in" ? SIGN_IN : view === "failures" ? FAILURES : null;
    const local = windows ? DEVICES[0]! : MAC;
    const status = ssh
      ? { remote: ssh.map((row) => ({ target_id: row.id, state: row.sign_in ? "connecting" : "unavailable", message: null })) }
      : view === "devices" ? { remote: [WSL_ID, "studio"].map((id) => ({ target_id: id, state: "connected", message: null })) } : { ssh_hosts: HOSTS };
    const navigator = ssh ? { devices: [local, ...ssh], focused_device_id: local.id, workspaces: [] } : view === "devices" ? { devices: DEVICES, focused_device_id: WSL_ID, workspaces: [] } : undefined;
    useShellStore.setState({ connection: "live", pairing: NOTHING_UNDER_WAY, rest: { navigator, status, ui_state: { interface_language: lang as "en" | "ko" | "ja" | "zh-CN" } } } as never);
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
  }, [theme, lang, view, windows]);
  return (
    <>
      <InterfaceLanguageBoundary />
      <TooltipProvider>
        <div className="min-h-screen w-full bg-background text-foreground" data-gallery-scene="add-device" data-scene-ready="true">
          {view === "add" ? <Body actions={actions} /> : <div className="px-xl py-lg"><DevicesTab actions={actions} /></div>}
        </div>
      </TooltipProvider>
    </>
  );
}

function Body({ actions }: { actions: ReturnType<typeof createActions> }) {
  const { t } = useInterfaceTranslation();
  return (
    <Dialog open>
      <DialogContent className="w-(--size-dialog-wide)" data-add-device-dialog="ssh">
        <DialogHeader>
          <DialogTitle>{t("devices.addKind.ssh")}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <AddDevice actions={actions} devices={ADDED} helperRoot="~/.hide/host-helper" cliDir="~/.local/bin" onClose={() => {}} onShowDevice={() => {}} />
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}
