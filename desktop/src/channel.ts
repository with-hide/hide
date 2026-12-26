/** App-menu command ids, main -> renderer (B11). */
export const COMMAND_CHANNEL = "hide:command";

/** The stored macOS pane chords the menu is built from, renderer -> main. */
export const BINDINGS_CHANNEL = "hide:bindings";

/** The core's explicit interface language (a language code or null for the system's), renderer -> main. */
export const LANGUAGE_CHANNEL = "hide:language";

/** Whether Settings › 봇 has Desk on (a boolean), renderer -> main; the menu carries Desk's command only then. */
export const DESK_CHANNEL = "hide:desk";

/** A file or folder the shell asks the OS file manager to show (a menu's `reveal_external`), renderer -> main. */
export const REVEAL_CHANNEL = "hide:reveal";

/**
 * Terminal links (docs/ARCHITECTURE.md, A clicked path is one event): which
 * paths a link names exist on this Mac and what they are (invoke), and a
 * path handed to macOS, opened in its default application or revealed in
 * Finder when opening would run it (renderer -> main).
 */
export const PROBE_PATHS_CHANNEL = "hide:probe-paths";
export const OPEN_PATH_CHANNEL = "hide:open-path";

/**
 * Files outside every checkout shown in Hide (PRD outside-path-in-hide): a
 * clicked file granted to this window or handed to the system (invoke), the
 * granted file's bytes for its viewer, what a grant names for its tab's badge,
 * a shown tab's file woken from its sleep, and every file remembered, which
 * the core is told when the window attaches; and, main -> renderer, that
 * files were forgotten, so the core is told again, and the name of a file an
 * agent's open of was refused, for the window's notice.
 */
export const EXTERNAL_OPEN_CHANNEL = "hide:external-open";
export const EXTERNAL_READ_CHANNEL = "hide:external-read";
export const EXTERNAL_DESCRIBE_CHANNEL = "hide:external-describe";
export const EXTERNAL_WAKE_CHANNEL = "hide:external-wake";
export const EXTERNAL_LIVE_CHANNEL = "hide:external-live";
export const EXTERNAL_FORGOT_CHANNEL = "hide:external-forgot";
export const EXTERNAL_REFUSED_CHANNEL = "hide:external-refused";

/**
 * System notifications (PRD first-run-onboarding D-10): the shell asks
 * for a notification about one agent
 * (renderer -> main), and a click on it hands that id back (main -> renderer).
 */
export const NOTIFY_CHANNEL = "hide:notify";
export const NOTIFY_OPEN_CHANNEL = "hide:notify-open";

/**
 * Agent notifications (PRD first-run-onboarding D-10, D-12): the shell
 * withdraws notifications about agents the operator has seen
 * (renderer -> main), asks whether macOS lets Hide show any (invoke), and
 * opens Hide's page of the system's notification settings (renderer -> main).
 */
export const NOTIFY_WITHDRAW_CHANNEL = "hide:notify-withdraw";
export const NOTIFY_PEER_STATE_CHANNEL = "hide:notify-peer-state";
export const NOTIFY_PERMISSION_CHANNEL = "hide:notify-permission";
export const NOTIFY_SETTINGS_CHANNEL = "hide:notify-settings";

/**
 * The Windows firewall rules for same-network machines (PRD
 * device-connect-iroh D-38, B32): whether they are in place, and the one
 * ask of Windows for them when the operator shares this PC or allows its
 * first pairing (both invoke).
 */
export const FIREWALL_STATE_CHANNEL = "hide:firewall-state";
export const FIREWALL_ALLOW_CHANNEL = "hide:firewall-allow";

/**
 * The app icon's badge: the 내 차례 number, which the shell reports once it
 * holds a live snapshot and again only when the number changes
 * (renderer -> main).
 */
export const NOTIFY_BADGE_CHANNEL = "hide:notify-badge";

/** `hide <path>` brought a project in front: the window comes forward (renderer -> main). */
export const COME_FORWARD_CHANNEL = "hide:come-forward";

/** Add a project's Browse folder: the native folder picker, answered with the chosen folder or null (invoke). */
export const PICK_FOLDER_CHANNEL = "hide:pick-folder";
export const PICK_PAGE_CHANNEL = "hide:pick-page";

/**
 * Browser displays (issue 155): the shell reports where each browser display
 * of the front Workspace sits (renderer -> main), asks for a still of one
 * (invoke), sends toolbar commands, and hears each page's state back
 * (main -> renderer). Nothing else crosses between the shell and a page.
 */
export const BROWSER_SYNC_CHANNEL = "hide:browser-sync";
export const BROWSER_CAPTURE_CHANNEL = "hide:browser-capture";
export const BROWSER_COMMAND_CHANNEL = "hide:browser-command";
export const BROWSER_EVENT_CHANNEL = "hide:browser-event";
export const BROWSER_CYCLE_END_CHANNEL = "hide:browser-cycle-end";

/**
 * The window frame the shell's top row is drawn inside (PRD
 * sidebar-titlebar-refresh D-15, D-17): whether macOS draws its window
 * buttons over the row and whether the window fills the screen. The shell
 * asks once (invoke) and hears every change (main -> renderer).
 */
export const WINDOW_CHROME_GET_CHANNEL = "hide:window-chrome-get";
export const WINDOW_CHROME_CHANNEL = "hide:window-chrome";

/**
 * Open in VS Code (PRD sidebar-titlebar-refresh D-13, D-14): whether VS Code
 * is installed on this computer (invoke), and a folder handed to it
 * (renderer -> main).
 */
export const EDITOR_AVAILABLE_CHANNEL = "hide:editor-available";
export const EDITOR_OPEN_CHANNEL = "hide:editor-open";

/**
 * This app's own updates (PRD auto-update): the shell asks for the status
 * once (invoke) and hears every change (main -> renderer); it asks for a
 * check, a Restart into the ready update, preview releases on or off, and
 * the close of the ready card for one version (renderer -> main).
 */
export const UPDATE_STATUS_GET_CHANNEL = "hide:update-status-get";
export const UPDATE_STATUS_CHANNEL = "hide:update-status";
export const UPDATE_CHECK_CHANNEL = "hide:update-check";
export const UPDATE_RESTART_CHANNEL = "hide:update-restart";
export const UPDATE_PRERELEASE_CHANNEL = "hide:update-prerelease";
export const UPDATE_DISMISS_CHANNEL = "hide:update-dismiss";

/** What Ask with a hotkey learned about each app (`ask/notes/`): Settings › Labs asks for the list once (invoke), hears every change (main -> renderer), and forgets one app or all (invoke, answering whether it was deleted). */
export const APP_NOTES_LIST_CHANNEL = "hide:app-notes-list";
export const APP_NOTES_CHANNEL = "hide:app-notes";
export const APP_NOTES_FORGET_CHANNEL = "hide:app-notes-forget";

/**
 * Ask with a hotkey's switch (`ask/hotkey.ts`), which Settings › Labs shows:
 * the shell asks for the status once (invoke; null where this app has no
 * such feature) and hears every change (main -> renderer); it turns the
 * switch on or off (renderer -> main).
 */
export const ASK_HOTKEY_GET_CHANNEL = "hide:ask-hotkey-get";
export const ASK_HOTKEY_CHANNEL = "hide:ask-hotkey";
export const ASK_HOTKEY_SET_CHANNEL = "hide:ask-hotkey-set";
export const ASK_HOTKEY_CHOOSE_CHANNEL = "hide:ask-hotkey-choose";
export const ASK_HOTKEY_PAUSE_CHANNEL = "hide:ask-hotkey-pause";
/** A Hide & Peek conversation open in the main window, continued in the small window (`작은 창에서 이어가기`). */
export const ASK_HOTKEY_CONTINUE_CHANNEL = "hide:ask-hotkey-continue";

/**
 * What each released version brought (docs/UI_BEHAVIOR.md, What's new and
 * Update history): the shell asks for the state once (invoke) and hears every
 * change (main -> renderer); it asks for a fetch when the history opens and
 * saves which version's window closed and which version it opened
 * (renderer -> main).
 */
export const WHATS_NEW_STATE_GET_CHANNEL = "hide:whats-new-state-get";
export const WHATS_NEW_STATE_CHANNEL = "hide:whats-new-state";
export const WHATS_NEW_SAVE_CHANNEL = "hide:whats-new-save";

/** Help > Practice Hide and the empty Home: open the practice window, or bring it forward (renderer -> main). */
export const PRACTICE_OPEN_CHANNEL = "hide:practice-open";

/** System use, observed by the main host and replayed to its own shell. */
export const COMPUTER_USE_CHANNEL = "hide:computer-use";
export const COMPUTER_USE_GET_CHANNEL = "hide:computer-use-get";

/**
 * Another machine's own Hide screen in this window (PRD device-connect-iroh
 * D-67): the shell says which machine's screen shows where, or none
 * (renderer -> main), and hears how its page loaded (main -> renderer).
 */
export const REMOTE_SHOW_CHANNEL = "hide:remote-show";
export const REMOTE_STATE_CHANNEL = "hide:remote-state";
/**
 * The operator's ask of that screen from this window (D-73, D-78): one of
 * its works to show, or a start to make there (renderer -> main); the page
 * hears it once it loaded (`REMOTE_WORK_CHANNEL`).
 */
export const REMOTE_GO_CHANNEL = "hide:remote-go";
/**
 * Settings asked from this window's own chrome, the rail's gear (renderer ->
 * main): it opens as ⌘, does, the Settings of the paired machine's screen in
 * front (B20), else this window's own.
 */
export const REMOTE_SETTINGS_CHANNEL = "hide:remote-settings";
/** Copy diagnostics of a machine's screen, from the shell's `?` Help over it (issue 3786). */
export const REMOTE_DIAGNOSTICS_CHANNEL = "hide:remote-diagnostics";
/** How a start the shell handed to a screen ended, by its request id (main -> renderer). */
export const REMOTE_WORK_RESULT_CHANNEL = "hide:remote-work-result";
/** Which pane of another machine's work a screen's page shows now, or none (main -> renderer, D-55). */
export const REMOTE_SHOWING_CHANNEL = "hide:remote-showing";

/**
 * The remote screen's own bridge, version 1, between its sandboxed page and
 * the main process and nothing else: its one screen socket (open, send,
 * close, and its events back), a clipboard write, the app menu's commands,
 * whether its tile shows, the work this window's operator asked of it, and
 * how a start it was handed ended.
 */
export const REMOTE_SOCKET_OPEN_CHANNEL = "hide-remote:socket-open";
export const REMOTE_SOCKET_SEND_CHANNEL = "hide-remote:socket-send";
export const REMOTE_SOCKET_CLOSE_CHANNEL = "hide-remote:socket-close";
export const REMOTE_SOCKET_EVENT_CHANNEL = "hide-remote:socket-event";
export const REMOTE_CLIPBOARD_CHANNEL = "hide-remote:clipboard";
export const REMOTE_MENU_CHANNEL = "hide-remote:menu";
export const REMOTE_VISIBLE_CHANNEL = "hide-remote:visible";
/**
 * What the window that shows the screen calls it and the language it is in:
 * its page names its own machine so, and says its words in that language
 * while its own machine chose none.
 */
export const REMOTE_VIEWER_CHANNEL = "hide-remote:viewer";
export const REMOTE_WORK_CHANNEL = "hide-remote:work";
export const REMOTE_WORK_DONE_CHANNEL = "hide-remote:work-done";
/** The pane of another machine's work the page shows now, or none (D-55), which the window that shows it counts as looked at when it is that window's own. */
export const REMOTE_PAGE_SHOWING_CHANNEL = "hide-remote:showing";

/**
 * The browser displays of that screen (docs/BROWSER_DISPLAYS.md, A page in
 * another computer's screen): the same five calls this window's shell makes
 * of its own pages (`BROWSER_*_CHANNEL`), on names of their own, so the
 * screen's page reaches only the pages it placed, and the main process
 * answers each only from that screen's top frame (`RemoteScreens.screenOf`).
 */
export const REMOTE_BROWSER_SYNC_CHANNEL = "hide-remote:browser-sync";
export const REMOTE_BROWSER_CAPTURE_CHANNEL = "hide-remote:browser-capture";
export const REMOTE_BROWSER_COMMAND_CHANNEL = "hide-remote:browser-command";
export const REMOTE_BROWSER_EVENT_CHANNEL = "hide-remote:browser-event";
export const REMOTE_BROWSER_CYCLE_END_CHANNEL = "hide-remote:browser-cycle-end";

/**
 * The machines this window's operator has paired with, each by its device
 * and the key it was paired under, as the shell's snapshot lists them
 * (renderer -> main): the login storage of a screen's pages lives while its
 * pair does and is cleared once the pair leaves the list.
 */
export const REMOTE_PAIRED_CHANNEL = "hide:remote-paired";

/**
 * Ask with a hotkey's small window (`web/src/hostAsk.ts`): the pick's state,
 * main -> renderer on every change and once more when the page asks
 * (`ASK_GET_CHANNEL`); that it drew a press, the page's end of the pick after it sent, its close, its fold into the desk Hide,
 * the height its content needs, `앱 붙이기` turning picking on or off, its ask for Hide's own window, a press on its handle
 * or an edge beginning and ending, whether its conversation works or asks now, and a path its conversation names, probed
 * or handed to the system, renderer -> main. The main process hears them only from the small window's own top frame on the
 * daemon origin.
 */
export const ASK_UPDATE_CHANNEL = "hide-ask:update";
export const ASK_GET_CHANNEL = "hide-ask:get";
export const ASK_END_PICKING_CHANNEL = "hide-ask:end-picking";
export const ASK_PICK_CHANNEL = "hide-ask:pick";
export const ASK_CLOSE_CHANNEL = "hide-ask:close";
export const ASK_FOLD_CHANNEL = "hide-ask:fold";
export const ASK_HEIGHT_CHANNEL = "hide-ask:height";
export const ASK_OPEN_HIDE_CHANNEL = "hide-ask:open-hide";
export const ASK_OPEN_SETTINGS_CHANNEL = "hide-ask:open-settings";
export const ASK_CARD_CHANNEL = "hide-ask:card";
export const ASK_DRAWN_CHANNEL = "hide-ask:drawn";
export const ASK_MOVE_CHANNEL = "hide-ask:move";
export const ASK_RESIZE_CHANNEL = "hide-ask:resize";
export const ASK_ACTIVITY_CHANNEL = "hide-ask:activity";
/** The host tells the small window which Hide & Peek conversation to show, one the main window asked it to continue. */
export const ASK_CONTINUE_CHANNEL = "hide-ask:continue";
export const ASK_PROBE_PATHS_CHANNEL = "hide-ask:probe-paths";
export const ASK_OPEN_PATH_CHANNEL = "hide-ask:open-path";

/**
 * The desk Hide (`desktop/static/desk-hide.html`): its pose, its bubble and where its eyes look, main -> renderer; where
 * its body and bubble stand in its window, a press on it beginning and ending, its bubble's action and a right press for
 * its menu, renderer -> main.
 */
export const DESK_HIDE_STATE_CHANNEL = "hide-desk-hide:state";
export const DESK_HIDE_CARD_CHANNEL = "hide-desk-hide:card";
export const DESK_HIDE_PRESS_CHANNEL = "hide-desk-hide:press";
export const DESK_HIDE_BUBBLE_CHANNEL = "hide-desk-hide:bubble";
export const DESK_HIDE_MENU_CHANNEL = "hide-desk-hide:menu";

/**
 * The screen mini (`web/src/ask/hostMini.ts`, mission-156 takeover): what it
 * shows, main -> renderer on every change and once more when the page asks
 * (`MINI_GET_CHANNEL`); the operator's answer to a screen request, 멈추기,
 * the expand arrow and that a request is drawn (`MINI_SHOWN_CHANNEL`), renderer -> main, heard only from the mini's own top
 * frame on the daemon origin.
 */
export const MINI_VIEW_CHANNEL = "hide-mini:view";
export const MINI_GET_CHANNEL = "hide-mini:get";
export const MINI_SETTLE_CHANNEL = "hide-mini:settle";
export const MINI_STOP_CHANNEL = "hide-mini:stop";
export const MINI_CARD_CHANNEL = "hide-mini:card";
export const MINI_EXPAND_CHANNEL = "hide-mini:expand";
export const MINI_SMALL_CHANNEL = "hide-mini:small";
export const MINI_SHOWN_CHANNEL = "hide-mini:shown";

/**
 * The pick overlay (`desktop/static/pick.html`), one per display: what it
 * draws (Hide's face, the windows it can pick, the picked target), main -> renderer; what
 * it outlines under the pointer, and the pointer's click and drag in screen coordinates, renderer -> main.
 */
export const PICK_STATE_CHANNEL = "hide-pick:state";
export const PICK_POINTER_CHANNEL = "hide-pick:pointer";

/**
 * On-device live speech while dictating or talking (macOS, docs/ui-behavior/voice-input.md):
 * each desktop web surface (main shell, Hide & Peek small window, remote screen) uses its own
 * channel prefix gated by that surface's origin and frame guard.
 */
export type LiveSpeechChannels = {
  prewarm: string;
  start: string;
  audio: string;
  confirm: string;
  reset: string;
  stop: string;
  event: string;
};

export function liveSpeechChannels(prefix: "hide" | "hide-ask" | "hide-remote"): LiveSpeechChannels {
  return {
    prewarm: `${prefix}:live-speech-prewarm`,
    start: `${prefix}:live-speech-start`,
    audio: `${prefix}:live-speech-audio`,
    confirm: `${prefix}:live-speech-confirm`,
    reset: `${prefix}:live-speech-reset`,
    stop: `${prefix}:live-speech-stop`,
    event: `${prefix}:live-speech-event`,
  };
}

export const LIVE_SPEECH_CHANNELS = liveSpeechChannels("hide");
export const ASK_LIVE_SPEECH_CHANNELS = liveSpeechChannels("hide-ask");
export const REMOTE_LIVE_SPEECH_CHANNELS = liveSpeechChannels("hide-remote");
