// The desktop host's entry: one instance per profile, one host, one menu.

import fs from "node:fs";
import path from "node:path";
import { app, BrowserWindow, globalShortcut, Menu, screen, session } from "electron";
import { loadEnv } from "./env";
import { DesktopHost } from "./host";
import { keepBehind } from "./keepBehind";
import { HostLog } from "./log";
import { ASK_PRESS_SWITCH, SHOW_INACTIVE_SWITCH } from "./launchSwitches";
import { keySystemOf, systemRegistry, type Command } from "../../../web/src/shortcuts";
import { menuBindings, menuTemplate } from "./menu";
import { HostLanguage, languageFile } from "./language";
import { recordUncaught } from "./uncaught";
import { APP_ID } from "./notificationPermission";
import { registerRemoteScheme } from "./remoteScreens";
import { pageUserAgent } from "./pageIdentity";
import { type AdRect, type AdWindow, AgentDesktop, locateAgentDesktop, readerEnvironment, readerHome } from "./ask/agentDesktop";
import { ACT_PATH, ActHost, actHostCall, WinMsaaFallback } from "./ask/act";
import { AskHost } from "./ask/askHost";
import { AskPlaces, placesFile } from "./ask/places";
import { AppNotes, appNotesFile } from "./ask/notes/appNotes";
import { MiniWindow } from "./ask/mini/miniWindow";
import { confirmWords, FinalJournal, HeadedAgentDesktop, runScreenStep, screenLine, SCREEN_PATH, Takeover } from "./ask/physical";
import { coordsFor } from "./ask/coords";
import { AskHotkey, AskSwitch, askHotkeyFile, askSupported } from "./ask/hotkey";
import type { DeskPose } from "./ask/deskHide";
import { HostTray, hasTray, peekItems, trayIconFile, trayTemplate, type PeekMenu, type TrayDot } from "./tray";
import { staysWithoutWindow, watchLastWindow } from "./resident";
import { WindowFrames } from "./ask/winFrames";
import { MacStack } from "./ask/stack";
import { MacWindowCapture, macAppIcon, readerPicture, windowPicture } from "./ask/capture";
import { MacAppender, WinAppender } from "./ask/act/append";
import { MacHitTester, WinHitTester } from "./ask/act/hit";
import { Shots } from "./ask/act/shots";
import { ProcessInstances } from "./ask/physical/instance";
import type { AskArrowItem, AskHotkeyItem } from "./menu";
import { arrowFile, makeArrowWindow, PressArrow } from "./ask/act/arrowWindow";

const env = loadEnv(process.env);
// Pinned before anything reads it: the single-instance lock, web storage and
// the log live here, apart from the folders the removed native app used.
app.setPath("userData", env.userDataDir ?? path.join(app.getPath("appData"), "hide-desktop"));
app.setAppLogsPath(path.join(app.getPath("userData"), "logs"));

// Windows groups and attributes the app's notifications by this identifier (PRD first-run-onboarding D-13).
if (process.platform === "win32") app.setAppUserModelId(APP_ID);

// Chromium lists Linux's system voices, speech-dispatcher's, only with this switch; talk mode reads its answers with
// them (docs/ui-behavior/voice-input.md, Talk mode). macOS's and Windows's voices need none.
if (process.platform === "linux") app.commandLine.appendSwitch("enable-speech-dispatcher");

// Another machine's Hide screen loads on its own scheme, which must be named before the app is ready.
registerRemoteScheme();

if (!app.requestSingleInstanceLock()) {
  // B6: the running instance brings its window forward instead.
  app.quit();
} else {
  const log = new HostLog(app.getPath("logs"));
  recordUncaught(log);
  // A web page's user agent has no `Electron/` token (`pageIdentity.ts`). It
  // is the app's default, which every page session and the contents Chromium
  // makes for a page on its own (a popup, a worker) take, so it is set before
  // any session is made; Hide's own pages say Electron's whole one, set on the
  // default session once the app is ready and on each other computer's screen.
  const ownAgent = app.userAgentFallback;
  app.userAgentFallback = pageUserAgent(ownAgent);
  const showInactive = app.commandLine.hasSwitch(SHOW_INACTIVE_SWITCH);
  // The system's language is asked when a word is drawn: the app must be ready first.
  const language = new HostLanguage(
    languageFile(app.getPath("userData")),
    () => env.systemLanguage ?? app.getPreferredSystemLanguages()[0],
    log,
  );
  const host = new DesktopHost(env, log, showInactive, language, ownAgent);
  log.event("host.start", { packaged: app.isPackaged, version: app.getVersion(), electron: process.versions.electron, show_inactive: showInactive });

  app.on("second-instance", (_event, argv) => {
    // An unpackaged build's live check presses the hotkey from a second launch; a packaged app takes only the chord.
    if (!app.isPackaged && argv.includes(`--${ASK_PRESS_SWITCH}`)) {
      log.event("ask.press_switch", {});
      if (askOn()) void ask?.press();
      return;
    }
    host.reopen("second-instance");
  });
  app.on("activate", () => host.reopen("activate"));
  // B7, D4: closing the last window leaves the app running on macOS, and on
  // Windows and Linux while Ask with a hotkey is on, so its chord answers with
  // no window open; there the tray reopens and quits, and with the hotkey off
  // the app quits as it did before. A ready update is installed by quitting
  // then (macOS and Windows), and the core and its agents keep running.
  // Ask with a hotkey's own windows waiting hidden do not count, so they never keep a ready update from installing (`resident.ts`).
  let ask: AskHost | null = null;
  let act: ActHost | null = null;
  let mini: MiniWindow | null = null;
  /** Reads which run of an app a process is, for the real mouse's leave (`ask/physical/instance.ts`). */
  let instances: ProcessInstances | null = null;
  let headed: HeadedAgentDesktop | null = null;
  let screenControl: Takeover | null = null;
  let hotkey: AskHotkey | null = null;
  let arrow: PressArrow | null = null;
  // Settings › Labs' switch, and the app menu's and the tray's while it is on; null on a system without the feature. Every part of the feature asks this one whether it is on.
  let askSwitch: AskSwitch | null = null;
  const askOn = () => askSwitch?.on ?? false;
  // A window of Hide's own that is none of Hide & Peek's took the keyboard: the small window folds into the desk Hide.
  app.on("browser-window-focus", (_event, window) => {
    if (ask && !ask.owns(window) && !ask.isSmall(window) && !(mini?.owns(window) ?? false) && !(arrow?.owns(window) ?? false)) ask.otherWindowFocused();
  });
  const lastWindowCheck = watchLastWindow(app, () => BrowserWindow.getAllWindows(), (window) => (ask?.owns(window) ?? false) || (mini?.owns(window) ?? false) || (arrow?.owns(window) ?? false), () => staysWithoutWindow(process.platform, askOn()), () => host.installOnWindowClose(), () => app.quit());

  // Ask with a hotkey (D1, D5): the reader the app ships, the switch, and the session they drive; none on a system without the feature.
  const readerFile = askSupported(process.platform)
    ? locateAgentDesktop({ override: env.agentDesktopPath, packaged: app.isPackaged, resourcesPath: process.resourcesPath, desktopDir: path.resolve(__dirname, ".."), platform: process.platform, arch: process.arch, exists: (file) => fs.existsSync(file) })
    : null;
  if (askSupported(process.platform) && !readerFile) log.event("ask.reader_missing", { packaged: app.isPackaged });
  let tray: HostTray | null = null;
  // The tray is there while Hide & Peek is on, on every system: macOS's menu bar face, and on Windows and Linux the way
  // back to a window while the app stays with no window (`staysWithoutWindow`).
  const syncTray = () => {
    const wanted = hasTray(askOn());
    if (wanted && !tray) {
      tray = new HostTray(trayIconFile(__dirname), () => host.reopen("tray"));
      tray.says(trayDot(peek.pose));
      showTray();
    } else if (!wanted && tray) {
      tray.destroy();
      tray = null;
    }
  };
  // What Hide & Peek does now, as the desk Hide's pose says it, which the tray's dot and status follow.
  let peek: { pose: DeskPose; doing: string | null } = { pose: "rest", doing: null };
  const trayDot = (pose: DeskPose): TrayDot => (pose === "working" || pose === "using" ? "working" : pose === "asking" ? "asking" : pose === "done" ? "done" : null);
  const peekStatus = (): string => {
    const t = language.t;
    if (peek.pose === "working") return peek.doing ?? t("native.deskHide.working");
    if (peek.pose === "asking") return t("native.deskHide.asking");
    if (peek.pose === "done") return t("native.deskHide.done");
    if (peek.pose === "using") return t("native.peek.using");
    if (peek.pose === "picking") return t("native.peek.picking");
    return t("native.peek.rest");
  };
  const peekMenu = (): PeekMenu | undefined =>
    ask && askSwitch && askOn()
      ? { status: peekStatus(), chord: askSwitch.chord, openSmall: () => ask?.openSmall(), openHide: () => host.openHideBot(), desk: ask.deskShown, setDesk: (on) => (ask?.setDeskShown(on), showTray()) }
      : undefined;
  // In the menus only while it is on, to turn it off there too: off, only Settings › Labs names it (operator, 2026-12-15).
  const arrowItem = (): AskArrowItem | undefined => (arrow && askOn() ? { on: arrow.on, toggle: (on) => (arrow?.set(on), showMenu(current, true)) } : undefined);
  const askItem = (): AskHotkeyItem | undefined => (askSwitch && askOn() ? { on: true, chord: askSwitch.chord, toggle: (on) => askSwitch?.set(on) } : undefined);
  app.on("before-quit", () => {
    hotkey?.stop();
    arrow?.stop();
    // The quit waits (bounded) for the pick's children to exit and the reader's state to go; the host's own hold carries it.
    if (act) host.holdQuitFor(act.stop());
    // A running screen step puts the window and the pointer back before its headed child ends (review O4).
    const restored = screenControl?.quit() ?? Promise.resolve();
    mini?.destroy();
    const stopping = headed;
    if (stopping) host.holdQuitFor(restored.then(() => stopping.stop()));
    if (ask) host.holdQuitFor(ask.stop());
    if (instances) host.holdQuitFor(instances.stop());
    tray?.destroy();
    globalShortcut.unregisterAll();
    host.quit();
  });

  // The menu is rebuilt only when the chords it shows or its language change.
  const system = keySystemOf(process.platform);
  let shown: string | null = null;
  let current: readonly Command[] = systemRegistry(system);
  // Desk is off until the page reports otherwise (D-76): its command is then left out.
  let desk = false;
  // A menu command goes to Hide's main window, but the small window holding the keyboard takes its own close (⌘W).
  const menuSend = (id: Parameters<typeof host.sendCommand>[0]) => {
    if (!ask?.menuCommand(id)) host.sendCommand(id);
  };
  const showMenu = (registry: readonly Command[], force = false) => {
    current = registry;
    const key = JSON.stringify([language.language, desk, registry.map((command) => command.electron), askOn(), arrow?.on]);
    if (key === shown && !force) return;
    shown = key;
    Menu.setApplicationMenu(
      Menu.buildFromTemplate(menuTemplate({ appName: app.getName(), send: menuSend, developer: !app.isPackaged, system, registry, desk, t: language.t, askHotkey: askItem(), askArrow: arrowItem() })),
    );
    showTray(true);
  };
  // The tray's menu is built again only when what it shows changes: its status, the desk Hide's switch, the app menu's.
  let trayShown: string | null = null;
  const showTray = (force = false) => {
    const menu = peekMenu();
    const key = JSON.stringify([language.language, menu?.status, menu?.desk, askOn(), arrow?.on, askSwitch?.chord]);
    if (!tray || (key === trayShown && !force)) return;
    trayShown = key;
    tray.show(trayTemplate({ t: language.t, platform: process.platform, open: () => host.reopen("tray"), quit: () => app.quit(), peek: menu, askHotkey: askItem(), askArrow: arrowItem() }));
  };
  host.listenDesk((on) => {
    desk = on;
    showMenu(current);
  });
  host.listenLanguage(() => {
    showMenu(current);
    host.languageChanged();
  });
  host.listenBindings((reported) => {
    const resolved = menuBindings(reported, system);
    if ("refused" in resolved) {
      log.event("bindings.refused", { reason: resolved.refused });
      return;
    }
    if (resolved.diagnostic) log.event("bindings.defaults", { detail: resolved.diagnostic });
    host.setBindings(resolved.stored, resolved.registry);
    showMenu(resolved.registry);
  });

  // Settings asks on every system; one without the feature has no switch, so it answers none and the page is not there.
  const shell = host.serveAskHotkey(() => askSwitch?.status() ?? null, (on) => askSwitch?.set(on), (chord) => askSwitch?.choose(chord), (paused) => askSwitch?.pause(paused), (thread) => ask?.continueIn(thread));

  app.whenReady().then(
    () => {
      // Before any window of the app's own: one made earlier keeps the user agent its session had then.
      session.defaultSession.setUserAgent(ownAgent);
      // `hide app` reaches the act module through the host's gateway on every system; with none it refuses `unsupported_os`.
      // A step that comes back `needs_physical` asks for the screen first (`ask/physical/`), where the reader runs.
      const actCall = actHostCall(() => act);
      host.setHostCall(ACT_PATH, { ...actCall, run: (body) => screenControl?.handle(body) ?? actCall.run(body) });
      // Where a screen request was asked and how its thread's question settled, from `hided` (`ask/physical/takeover.ts`).
      host.setHostCall(SCREEN_PATH, { maxBodyBytes: 4 * 1024, timeoutMs: 4_000, run: async (body) => screenControl?.note(body) ?? { known: false } });
      if (readerFile) {
        const reader = new AgentDesktop(readerFile, () => readerEnvironment(env.inherited), readerHome(app.getPath("userData")), {
          cleanupFailed: (fields) => log.event("ask.reader_cleanup_failed", fields),
        });
        const stack = process.platform === "darwin" ? new MacStack() : null;
        const displays = () => {
          const coords = coordsFor(process.platform, screen);
          return screen.getAllDisplays().map((display) => coords.toNative(display.bounds));
        };
        arrow = new PressArrow(arrowFile(app.getPath("userData")), makeArrowWindow, (point) => (process.platform === "win32" ? screen.screenToDipPoint(point) : point));
        const notes = new AppNotes({ file: appNotesFile(app.getPath("userData")), on: askOn, log, changed: () => learned.tell() });
        const learned = host.serveAppNotes(notes);
        const passThrough = (window: AdWindow) => ask?.passesMouse(window) ?? false;
        // The pictures `hide app screenshot` keeps, for this run alone: the folder is emptied as it starts.
        const shots = new Shots(path.join(app.getPath("userData"), "ask-screenshots"));
        const macCapture = process.platform === "darwin" ? new MacWindowCapture(path.join(app.getPath("userData"), "ask-capture")) : null;
        // A window's own pixels per unit: 1 on Windows, whose unit is the pixel; its display's scale on macOS, whose unit is the point.
        const pixelsOf = (frame: AdRect) => (process.platform === "win32" ? 1 : screen.getDisplayMatching(frame).scaleFactor);
        const hitFailed = (fields: { code: number | null; timed_out: boolean }) => log.event("ask.act_hit_failed", fields);
        const appendFailed = (fields: { code: number | null; timed_out: boolean }) => log.event("ask.act_append_failed", fields);
        // The reader's id of one of Hide's own windows: its window number on macOS, its handle on Windows.
        const readerId = (window: BrowserWindow): string => `w-${process.platform === "win32" ? window.getNativeWindowHandle().readBigUInt64LE() : window.getMediaSourceId().split(":")[1]}`;
        // Hide's small windows a background press goes through: the idle pick overlay, the small window, the desk Hide and the mini; its main window covers as any window does.
        const seeThrough = (window: AdWindow) => passThrough(window) || BrowserWindow.getAllWindows().some((own) => !own.isDestroyed() && (ask?.isSmall(own) || mini?.owns(own)) && readerId(own) === window.id);
        act = new ActHost({
          passThrough,
          seeThrough,
          on: askOn,
          platform: process.platform,
          ownPid: process.pid,
          reader,
          stack,
          winFallback: process.platform === "win32" ? new WinMsaaFallback(() => readerEnvironment(env.inherited), (fields) => log.event("ask.act_fallback_failed", fields)) : null,
          displays,
          log,
          marker: arrow,
          notes,
          // macOS takes the window alone with the system's capture; Windows the reader's picture first, else the app's capture of every window (the reader's picture on macOS carries the window's shadow, which is not mapped).
          shots: macCapture
            ? { store: shots, take: (window) => macCapture.take(window, pixelsOf(window.bounds)), stop: () => macCapture.stop() }
            : {
                store: shots,
                take: (window) => windowPicture(window, pixelsOf(window.bounds)),
                fromFile: (file, window) => readerPicture(file, window.bounds, pixelsOf(window.bounds)),
              },
          hits: process.platform === "darwin" ? new MacHitTester(hitFailed) : process.platform === "win32" ? new WinHitTester(path.join(app.getPath("userData"), "ask-helpers"), () => readerEnvironment(env.inherited), hitFailed) : null,
          appender: process.platform === "darwin" ? new MacAppender(appendFailed) : process.platform === "win32" ? new WinAppender(() => readerEnvironment(env.inherited), appendFailed) : null,
        });
        // Screen control (mission-156 takeover): a click or a scroll that needs the real mouse asks first, in the mini and as the thread's question.
        const tool = new HeadedAgentDesktop(readerFile, () => readerEnvironment(env.inherited), `${readerHome(app.getPath("userData"))}-headed`, process.platform === "darwin" ? new MacStack() : null, displays, passThrough);
        headed = tool;
        const actHost = act;
        let takeover: Takeover | null = null;
        // A press on the mini, the small window, the desk Hide or the overlay never brings Hide in front (macOS).
        const behind = keepBehind(process.platform, __dirname, log);
        mini = new MiniWindow({
          daemonUrl: () => host.daemonUrl(),
          language: () => language.language,
          distDir: __dirname,
          log,
          keepBehind: behind,
          settle: (id, allow) => takeover?.settleFromMini(id, allow),
          stop: () => takeover?.stop(),
          expand: () => host.openHideBot(),
          // While the desk Hide sits on the screen, the mini pops out over it (Doop `Hide & Peek 책상 위 Hide · 시나리오`).
          anchor: () => ask?.miniAnchor() ?? null,
          small: () => ask?.unfoldBesideHide(),
          // A mini gone while a step runs takes its 멈추기 with it: the step stops (review S8).
          gone: () => takeover?.stop(),
          // A question the small window shows stands there alone: the mini steps aside for it (`shownInSmall`).
          smallThread: () => ask?.shownThread() ?? null,
          toDip: (point) => (process.platform === "win32" ? screen.screenToDipPoint(point) : point),
        });
        const shownMini = mini;
        instances = new ProcessInstances(process.platform, () => readerEnvironment(env.inherited));
        const started = instances;
        takeover = new Takeover({
          ownPid: process.pid,
          instanceOf: (pid) => started.of(pid),
          conversationGone: (conversationId) => actHost.ended(conversationId),
          act: actHost,
          miniShowing: (id, ms) => shownMini.showing(id, "using", ms),
          run: (action, stop) =>
            runScreenStep(action, tool, {
              stop,
              hardToUndo: (window, snapshot, target, point, ask) => actHost.hardToUndo(window, snapshot, target, point, ask),
              pictured: (held) => actHost.pictured(held),
              avoid: (point) => shownMini.avoid(point),
              cursor: () => {
                const at = screen.getCursorScreenPoint();
                const native = process.platform === "win32" ? screen.dipToScreenPoint(at) : at;
                return { x: native.x, y: native.y, unit: process.platform === "win32" ? "pixel" : "point" };
              },
            }),
          cancel: () => tool.cancel(),
          line: (action) => ({ line: screenLine(action, language.t), language: language.language }),
          confirmWords: (confirm) => confirmWords(confirm, language.t, language.language),
          journal: new FinalJournal(path.join(app.getPath("userData"), "ask-final.json"), (code) => log.event("ask.final_journal_failed", { code })),
          ended: (ids) => host.endScreenAsks(ids),
          show: (view) => {
            shownMini.show(view);
            ask?.screenShown(view.kind);
          },
          log,
        });
        screenControl = takeover;
        // Its own, so a press never waits behind an act's read, and its end never cancels one.
        const standing = process.platform === "darwin" ? new MacStack() : null;
        ask = new AskHost({
          log,
          reader,
          frames: process.platform === "win32" ? new WindowFrames(() => readerEnvironment(env.inherited)) : null,
          stack: standing,
          notes,
          places: new AskPlaces(placesFile(app.getPath("userData")), log),
          appIcon: standing && (async (pid) => {
            const file = await standing.appPath(pid);
            return file === null ? null : macAppIcon(file);
          }),
          daemonUrl: () => host.daemonUrl(),
          openHide: () => host.openHideBot(),
          openExternal: (url) => host.openExternal(url),
          probePaths: (reported) => host.probeLocalPaths(reported),
          openPath: (reported) => host.openLocalPath(reported),
          language: () => ({ code: language.language, t: language.t }),
          notify: (id, title, body) => host.notifyHost(id, title, body),
          windowsChanged: lastWindowCheck,
          smallMoved: () => mini?.smallMoved(),
          distDir: __dirname,
          chord: () => {
            if (!askSwitch) throw new Error("the ask host speaks of the chord before the switch is made");
            return askSwitch.chord;
          },
          showInactive,
          keepBehind: behind,
          // A right press on the desk Hide shows the tray's menu of Hide & Peek, at the pointer.
          menu: () => {
            const menu = peekMenu();
            if (menu) Menu.buildFromTemplate(peekItems(menu, language.t)).popup();
          },
          trayAnchor: () => tray?.bounds() ?? null,
          said: (pose, doing) => {
            peek = { pose, doing };
            tray?.says(trayDot(pose));
            showTray();
          },
          liveSpeech: host.liveSpeechHost(),
        });
        hotkey = new AskHotkey(globalShortcut, system, askHotkeyFile(app.getPath("userData")), log, () => ask?.chordPressed());
        // The small window's page is loaded from the core before a press needs it.
        host.listenAttached(() => ask?.attached());
        askSwitch = new AskSwitch(hotkey, system, {
          // The overlay and the small window are kept ready only while the chord can open them.
          on: () => {
            ask?.warm();
            syncTray();
          },
          off: () => {
            ask?.turnOff();
            act?.off();
            // What waited for the operator's word goes with it, its question taken off its thread, and so does the press's arrow.
            host.endScreenAsks(screenControl?.off() ?? []);
            arrow?.stop();
            syncTray();
            // With no window open, nothing keeps the app on Windows and Linux.
            lastWindowCheck();
          },
          changed: (status) => {
            showMenu(current, true);
            shell.tell(status);
          },
        });
        // Only someone who had turned it on is told at launch that another app holds the chord; Settings says it on the switch's own row.
        if (askSwitch.start() === "taken") {
          const chord = askSwitch.chord;
          host.notifyHost("ask-hotkey-taken", language.t("native.ask.hotkeyTakenTitle", { chord }), language.t("native.ask.hotkeyTaken", { chord }));
        }
      }
      showMenu(current, true);
      host.start();
    },
    (error: unknown) => {
      log.event("host.start_failed", { detail: String(error) });
      app.exit(1);
    },
  );
}
