// The renderer's whole view of the host (B11): which host this is, the app
// menu's commands in, the stored macOS pane chords out for the menu to show,
// the host's OS, a file or folder to show in the OS file manager, a folder the operator picks to add as a project,
// the paths a terminal link names and handing one to macOS, an outside file shown in Hide, and the pages of
// browser displays (issue 155), and the Factory's and agents' notifications with their clicks,
// withdrawals, the system's permission for them and the app icon's count, the window frame the
// top row is drawn inside, the window brought forward after `hide <path>`, a folder handed to VS Code, the app's own updates, Ask with a hotkey's switch and what it learned about each app, its Quit, and the
// practice window, and where another machine's Hide screen shows.
// No Node API, no other channel. Browser pages load in their own session with no preload, so none
// of this reaches them.

import { contextBridge, ipcRenderer, type IpcRendererEvent } from "electron";
import type { BrowserCommand, BrowserHostEvent, BrowserRect, BrowserSync, RemoteScreenState } from "../../../web/src/host";
import type { AppNotesRow, AskHotkeyStatus, ExternalGrant, ExternalKind, ExternalRead, ExternalWake, FirewallAnswer, FirewallState, NotificationPermission, ProbedPath, UpdateStatus, WhatsNewState, WindowChrome } from "../../../web/src/host";
import type { DisplayPreferences } from "../../../web/src/displayPreferences";
import type { RemoteWork, RemoteWorkResult, ShownGuestPane } from "../../../web/src/remoteView";
import type { RecordUpdate } from "../../../web/src/releases";
import type { Chord } from "../../../web/src/shortcuts";
import { withdrawBatches } from "../main/notify";
import { APP_NOTES_CHANNEL, APP_NOTES_FORGET_CHANNEL, APP_NOTES_LIST_CHANNEL, ASK_HOTKEY_CHANNEL, ASK_HOTKEY_CHOOSE_CHANNEL, ASK_HOTKEY_GET_CHANNEL, ASK_HOTKEY_CONTINUE_CHANNEL, ASK_HOTKEY_PAUSE_CHANNEL, ASK_HOTKEY_SET_CHANNEL, COMPUTER_USE_CHANNEL, COMPUTER_USE_GET_CHANNEL, BINDINGS_CHANNEL, COME_FORWARD_CHANNEL, DESK_CHANNEL, BROWSER_CAPTURE_CHANNEL, BROWSER_COMMAND_CHANNEL, BROWSER_CYCLE_END_CHANNEL, BROWSER_EVENT_CHANNEL, BROWSER_SYNC_CHANNEL, COMMAND_CHANNEL, EDITOR_AVAILABLE_CHANNEL, EDITOR_OPEN_CHANNEL, FIREWALL_ALLOW_CHANNEL, FIREWALL_STATE_CHANNEL, LANGUAGE_CHANNEL, LIVE_SPEECH_CHANNELS, NOTIFY_BADGE_CHANNEL, NOTIFY_CHANNEL, NOTIFY_OPEN_CHANNEL, NOTIFY_PERMISSION_CHANNEL, NOTIFY_PEER_STATE_CHANNEL, NOTIFY_SETTINGS_CHANNEL, NOTIFY_WITHDRAW_CHANNEL, OPEN_PATH_CHANNEL, EXTERNAL_DESCRIBE_CHANNEL, EXTERNAL_FORGOT_CHANNEL, EXTERNAL_LIVE_CHANNEL, EXTERNAL_OPEN_CHANNEL, EXTERNAL_READ_CHANNEL, EXTERNAL_REFUSED_CHANNEL, EXTERNAL_WAKE_CHANNEL, PICK_FOLDER_CHANNEL, PICK_PAGE_CHANNEL, PRACTICE_OPEN_CHANNEL, PROBE_PATHS_CHANNEL, REVEAL_CHANNEL, UPDATE_CHECK_CHANNEL, UPDATE_DISMISS_CHANNEL, UPDATE_PRERELEASE_CHANNEL, UPDATE_RESTART_CHANNEL, UPDATE_STATUS_CHANNEL, UPDATE_STATUS_GET_CHANNEL, WHATS_NEW_SAVE_CHANNEL, WHATS_NEW_STATE_CHANNEL, WHATS_NEW_STATE_GET_CHANNEL, WINDOW_CHROME_CHANNEL, WINDOW_CHROME_GET_CHANNEL, REMOTE_GO_CHANNEL, REMOTE_DIAGNOSTICS_CHANNEL, REMOTE_PAIRED_CHANNEL, REMOTE_SETTINGS_CHANNEL, REMOTE_SHOW_CHANNEL, REMOTE_SHOWING_CHANNEL, REMOTE_STATE_CHANNEL, REMOTE_WORK_RESULT_CHANNEL } from "../channel";
import { createLiveSpeechBridge } from "./liveSpeech";

contextBridge.exposeInMainWorld("hideHost", {
  kind: "electron",
  platform: process.platform,
  onComputerUse(listener: (inUse: boolean) => void): () => void {
    const handler = (_event: IpcRendererEvent, value: unknown) => {
      if (typeof value === "boolean") listener(value);
    };
    ipcRenderer.on(COMPUTER_USE_CHANNEL, handler);
    // Register before requesting the current value: a transition cannot be lost.
    ipcRenderer.send(COMPUTER_USE_GET_CHANNEL);
    return () => ipcRenderer.removeListener(COMPUTER_USE_CHANNEL, handler);
  },
  onCommand(listener: (id: string) => void): () => void {
    const handler = (_event: IpcRendererEvent, id: unknown) => {
      if (typeof id === "string") listener(id);
    };
    ipcRenderer.on(COMMAND_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(COMMAND_CHANNEL, handler);
    };
  },
  reportBindings(bindings: Record<string, string>): void {
    ipcRenderer.send(BINDINGS_CHANNEL, bindings);
  },
  reportLanguage(language: string | null): void {
    ipcRenderer.send(LANGUAGE_CHANNEL, language);
  },
  reportDesk(on: boolean): void {
    ipcRenderer.send(DESK_CHANNEL, on);
  },
  revealPath(path: string): void {
    ipcRenderer.send(REVEAL_CHANNEL, path);
  },
  pickFolder(): Promise<string | null> {
    return ipcRenderer.invoke(PICK_FOLDER_CHANNEL) as Promise<string | null>;
  },
  pickPage(): Promise<string | null> {
    return ipcRenderer.invoke(PICK_PAGE_CHANNEL) as Promise<string | null>;
  },
  probePaths(paths: string[]): Promise<ProbedPath[]> {
    return ipcRenderer.invoke(PROBE_PATHS_CHANNEL, paths) as Promise<ProbedPath[]>;
  },
  openPath(path: string): void {
    ipcRenderer.send(OPEN_PATH_CHANNEL, path);
  },
  external: {
    open(path: string, mode: "auto" | "source"): Promise<ExternalGrant | null> {
      return ipcRenderer.invoke(EXTERNAL_OPEN_CHANNEL, path, mode) as Promise<ExternalGrant | null>;
    },
    read(grant: string): Promise<ExternalRead> {
      return ipcRenderer.invoke(EXTERNAL_READ_CHANNEL, grant) as Promise<ExternalRead>;
    },
    describe(grant: string): Promise<{ path: string; name: string; kind: ExternalKind } | null> {
      return ipcRenderer.invoke(EXTERNAL_DESCRIBE_CHANNEL, grant) as Promise<{ path: string; name: string; kind: ExternalKind } | null>;
    },
    wake(grant: string): Promise<ExternalWake> {
      return ipcRenderer.invoke(EXTERNAL_WAKE_CHANNEL, grant) as Promise<ExternalWake>;
    },
    live(): Promise<string[]> {
      return ipcRenderer.invoke(EXTERNAL_LIVE_CHANNEL) as Promise<string[]>;
    },
    onForgot(listener: (grants: string[]) => void): () => void {
      const handler = (_event: IpcRendererEvent, grants: unknown) => {
        if (Array.isArray(grants) && grants.every((grant) => typeof grant === "string")) listener(grants);
      };
      ipcRenderer.on(EXTERNAL_FORGOT_CHANNEL, handler);
      return () => ipcRenderer.off(EXTERNAL_FORGOT_CHANNEL, handler);
    },
    onRefused(listener: (name: string) => void): () => void {
      const handler = (_event: IpcRendererEvent, name: unknown) => {
        if (typeof name === "string") listener(name);
      };
      ipcRenderer.on(EXTERNAL_REFUSED_CHANNEL, handler);
      return () => ipcRenderer.off(EXTERNAL_REFUSED_CHANNEL, handler);
    },
  },
  notify(id: string, title: string, body: string, options?: { unlessFocused?: boolean }): void {
    ipcRenderer.send(NOTIFY_CHANNEL, { id, title, body, unlessFocused: options?.unlessFocused ?? false });
  },
  withdrawNotifications(ids: string[]): void {
    // The host refuses a request past its limit whole; however many notices leave at once, each request stays within it.
    for (const batch of withdrawBatches(ids)) ipcRenderer.send(NOTIFY_WITHDRAW_CHANNEL, batch);
  },
  reconcilePeerNotices(peer: string, kept: string[]): void {
    ipcRenderer.send(NOTIFY_PEER_STATE_CHANNEL, { peer, kept });
  },
  notificationPermission(): Promise<NotificationPermission> {
    return ipcRenderer.invoke(NOTIFY_PERMISSION_CHANNEL) as Promise<NotificationPermission>;
  },
  firewallState(): Promise<FirewallState> {
    return ipcRenderer.invoke(FIREWALL_STATE_CHANNEL) as Promise<FirewallState>;
  },
  allowFirewall(): Promise<FirewallAnswer> {
    return ipcRenderer.invoke(FIREWALL_ALLOW_CHANNEL) as Promise<FirewallAnswer>;
  },
  openNotificationSettings(): void {
    ipcRenderer.send(NOTIFY_SETTINGS_CHANNEL);
  },
  comeForward(): void {
    ipcRenderer.send(COME_FORWARD_CHANNEL);
  },
  reportBadge(count: number): void {
    ipcRenderer.send(NOTIFY_BADGE_CHANNEL, count);
  },
  onNotificationOpen(listener: (id: string) => void): () => void {
    const handler = (_event: IpcRendererEvent, id: unknown) => {
      if (typeof id === "string") listener(id);
    };
    ipcRenderer.on(NOTIFY_OPEN_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(NOTIFY_OPEN_CHANNEL, handler);
    };
  },
  onWindowChrome(listener: (chrome: WindowChrome) => void): () => void {
    // The main process is the only sender on this channel; the asked state
    // is dropped if a change has already arrived, which is newer.
    let heard = false;
    const handler = (_event: IpcRendererEvent, chrome: WindowChrome) => {
      heard = true;
      listener(chrome);
    };
    ipcRenderer.on(WINDOW_CHROME_CHANNEL, handler);
    void (ipcRenderer.invoke(WINDOW_CHROME_GET_CHANNEL) as Promise<WindowChrome | null>).then((chrome) => {
      if (chrome !== null && !heard) listener(chrome);
    });
    return () => {
      ipcRenderer.removeListener(WINDOW_CHROME_CHANNEL, handler);
    };
  },
  editorAvailable(): Promise<boolean> {
    return ipcRenderer.invoke(EDITOR_AVAILABLE_CHANNEL) as Promise<boolean>;
  },
  openInEditor(path: string): void {
    ipcRenderer.send(EDITOR_OPEN_CHANNEL, path);
  },
  openPractice(language: string, chapter?: string): void {
    ipcRenderer.send(PRACTICE_OPEN_CHANNEL, language, chapter);
  },
  updates: {
    onStatus(listener: (status: UpdateStatus) => void): () => void {
      // As onWindowChrome: the asked status is dropped if a change already arrived.
      let heard = false;
      const handler = (_event: IpcRendererEvent, status: UpdateStatus) => {
        heard = true;
        listener(status);
      };
      ipcRenderer.on(UPDATE_STATUS_CHANNEL, handler);
      void (ipcRenderer.invoke(UPDATE_STATUS_GET_CHANNEL) as Promise<UpdateStatus | null>).then((status) => {
        if (status !== null && !heard) listener(status);
      });
      return () => {
        ipcRenderer.removeListener(UPDATE_STATUS_CHANNEL, handler);
      };
    },
    check(): void {
      ipcRenderer.send(UPDATE_CHECK_CHANNEL);
    },
    restart(): void {
      ipcRenderer.send(UPDATE_RESTART_CHANNEL);
    },
    setPrerelease(on: boolean): void {
      ipcRenderer.send(UPDATE_PRERELEASE_CHANNEL, on);
    },
    dismiss(version: string): void {
      ipcRenderer.send(UPDATE_DISMISS_CHANNEL, version);
    },
  },
  askHotkey: {
    onStatus(listener: (status: AskHotkeyStatus) => void): () => void {
      // As onWindowChrome: the asked status is dropped if a change already arrived.
      let heard = false;
      const handler = (_event: IpcRendererEvent, status: AskHotkeyStatus) => {
        heard = true;
        listener(status);
      };
      ipcRenderer.on(ASK_HOTKEY_CHANNEL, handler);
      void (ipcRenderer.invoke(ASK_HOTKEY_GET_CHANNEL) as Promise<AskHotkeyStatus | null>).then((status) => {
        if (status !== null && !heard) listener(status);
      });
      return () => {
        ipcRenderer.removeListener(ASK_HOTKEY_CHANNEL, handler);
      };
    },
    set(on: boolean): void {
      ipcRenderer.send(ASK_HOTKEY_SET_CHANNEL, on);
    },
    choose(chord: Chord | null): void {
      ipcRenderer.send(ASK_HOTKEY_CHOOSE_CHANNEL, chord);
    },
    pause(paused: boolean): void {
      ipcRenderer.send(ASK_HOTKEY_PAUSE_CHANNEL, paused);
    },
    continueIn(thread: number): void {
      ipcRenderer.send(ASK_HOTKEY_CONTINUE_CHANNEL, thread);
    },
  },
  appNotes: {
    onList(listener: (apps: AppNotesRow[]) => void): () => void {
      // As onWindowChrome: the asked list is dropped if a change already arrived.
      let heard = false;
      const handler = (_event: IpcRendererEvent, apps: AppNotesRow[]) => {
        heard = true;
        listener(apps);
      };
      ipcRenderer.on(APP_NOTES_CHANNEL, handler);
      void (ipcRenderer.invoke(APP_NOTES_LIST_CHANNEL) as Promise<AppNotesRow[]>).then((apps) => {
        if (!heard) listener(apps);
      });
      return () => {
        ipcRenderer.removeListener(APP_NOTES_CHANNEL, handler);
      };
    },
    forget: (key?: string) => ipcRenderer.invoke(APP_NOTES_FORGET_CHANNEL, key) as Promise<boolean>,
  },
  whatsNew: {
    onState(listener: (state: WhatsNewState) => void): () => void {
      // As onWindowChrome: the asked state is dropped if a change already arrived.
      let heard = false;
      const handler = (_event: IpcRendererEvent, state: WhatsNewState) => {
        heard = true;
        listener(state);
      };
      ipcRenderer.on(WHATS_NEW_STATE_CHANNEL, handler);
      void (ipcRenderer.invoke(WHATS_NEW_STATE_GET_CHANNEL) as Promise<WhatsNewState | null>).then((state) => {
        if (state !== null && !heard) listener(state);
      }, () => undefined); // the host logged why it has no state (`whats_new.start_failed`)
      return () => {
        ipcRenderer.removeListener(WHATS_NEW_STATE_CHANNEL, handler);
      };
    },
    save(update: RecordUpdate): void {
      ipcRenderer.send(WHATS_NEW_SAVE_CHANNEL, update);
    },
  },
  remoteScreens: {
    // `go` carries a show's request to the page and `onWorkResult` its answer (D-55).
    showAnswers: true,
    show(view: { device: string; key: string; rect: BrowserRect; name?: string | null; display?: DisplayPreferences } | null): void {
      ipcRenderer.send(REMOTE_SHOW_CHANNEL, view);
    },
    go(request: { device: string; key: string; work: RemoteWork }): void {
      ipcRenderer.send(REMOTE_GO_CHANNEL, request);
    },
    paired(paired: { core: string; pairs: { device: string; key: string }[] }): void {
      ipcRenderer.send(REMOTE_PAIRED_CHANNEL, paired);
    },
    settings(): void {
      ipcRenderer.send(REMOTE_SETTINGS_CHANNEL);
    },
    copyDiagnostics(device: string): void {
      ipcRenderer.send(REMOTE_DIAGNOSTICS_CHANNEL, String(device));
    },
    onState(listener: (state: RemoteScreenState) => void): () => void {
      const handler = (_event: IpcRendererEvent, state: RemoteScreenState) => listener(state);
      ipcRenderer.on(REMOTE_STATE_CHANNEL, handler);
      return () => {
        ipcRenderer.removeListener(REMOTE_STATE_CHANNEL, handler);
      };
    },
    onShowing(listener: (showing: { device: string; shown: ShownGuestPane | null }) => void): () => void {
      const handler = (_event: IpcRendererEvent, showing: { device: string; shown: ShownGuestPane | null }) => listener(showing);
      ipcRenderer.on(REMOTE_SHOWING_CHANNEL, handler);
      return () => {
        ipcRenderer.removeListener(REMOTE_SHOWING_CHANNEL, handler);
      };
    },
    onWorkResult(listener: (result: RemoteWorkResult & { device: string }) => void): () => void {
      const handler = (_event: IpcRendererEvent, result: RemoteWorkResult & { device: string }) => listener(result);
      ipcRenderer.on(REMOTE_WORK_RESULT_CHANNEL, handler);
      return () => {
        ipcRenderer.removeListener(REMOTE_WORK_RESULT_CHANNEL, handler);
      };
    },
  },
  browser: {
    endCycle(cycleId: number): void {
      ipcRenderer.send(BROWSER_CYCLE_END_CHANNEL, cycleId);
    },
    sync(state: BrowserSync): void {
      ipcRenderer.send(BROWSER_SYNC_CHANNEL, state);
    },
    capture(workspace: string, id: string): Promise<string | null> {
      return ipcRenderer.invoke(BROWSER_CAPTURE_CHANNEL, { workspace, id }) as Promise<string | null>;
    },
    command(workspace: string, id: string, command: BrowserCommand): void {
      ipcRenderer.send(BROWSER_COMMAND_CHANNEL, { workspace, id }, command);
    },
    onEvent(listener: (event: BrowserHostEvent) => void): () => void {
      // The main process is the only sender on this channel.
      const handler = (_event: IpcRendererEvent, event: BrowserHostEvent) => listener(event);
      ipcRenderer.on(BROWSER_EVENT_CHANNEL, handler);
      return () => {
        ipcRenderer.removeListener(BROWSER_EVENT_CHANNEL, handler);
      };
    },
  },
  ...(process.platform === "darwin" ? { liveSpeech: createLiveSpeechBridge(LIVE_SPEECH_CHANNELS) } : {}),
});
