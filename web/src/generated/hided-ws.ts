/* Generated from contracts/hided-ws.schema.json. */

export type HidedWs =
  | Handshake
  | ServerFrame
  | ClientEvent
  | WorkspaceQuery
  | WorkspaceAction
  | LinksQuery
  | MemoryHookAsk
  | ProjectOpen
  | WorkspaceResult;
/**
 * One value's change. {to} replaces it, or adds it where it was not. {in, drop} changes an object: the named fields, then the ones that went. {key, rows, order} changes a list whose rows each carry their own id in the field key: the changed and new rows by id, and, only when rows came, went or moved, the whole list's ids in order. A row or field not named is unchanged.
 */
export type RestPatchStep =
  | {
      to: unknown;
    }
  | {
      key: string;
      rows?: {
        [k: string]: RestPatchStep;
      };
      order?: string[];
    }
  | {
      in?: {
        [k: string]: RestPatchStep;
      };
      drop?: string[];
    };
export type LimitCell =
  | {
      state: "unsupported";
    }
  | {
      state: "loading";
    }
  | {
      state: "unavailable";
      cause: UsageCause;
      last_checked_at_ms: number | null;
    }
  | {
      state: "reading";
      value: LimitReading;
      freshness: "fresh" | "stale" | "fallback";
      observed_at_ms: number;
    };
export type UsageCause =
  | "signed_out"
  | "not_installed"
  | "offline"
  | "timed_out"
  | "rate_limited"
  | "format_changed"
  | "capped"
  | "no_records";
export type WindowKind = "five_hour" | "weekly" | "monthly";
export type WindowOutcome =
  | {
      state: "not_started";
    }
  | {
      state: "open";
      used_percent: number;
      resets_at_s: number;
    }
  | {
      state: "expired";
      reset_at_s: number;
    }
  | {
      state: "not_offered";
    }
  | {
      state: "unreadable";
      cause: UsageCause;
    };
export type ConsumptionCell =
  | {
      state: "unsupported";
    }
  | {
      state: "loading";
    }
  | {
      state: "unavailable";
      cause: UsageCause;
      last_checked_at_ms: number | null;
    }
  | {
      state: "reading";
      value: ConsumptionReading;
      freshness: "fresh" | "stale" | "fallback";
      observed_at_ms: number;
    };
export type WorkspaceRequestId = string;
/**
 * The coding agent's background session the command ran in, as its own environment names it. It decides whose the command's Views are and nothing else: the credential alone says which Workspace the command acts on.
 */
export type BackgroundSession = string;
export type WorkspaceCommand =
  | {
      action: "open_file";
      path: string;
      beside: boolean;
    }
  | {
      action: "open_diff";
      path: string;
      beside: boolean;
    }
  | {
      action: "open_browser";
      url: string;
      beside?: boolean;
    }
  | {
      action: "select";
      view_id: string;
    }
  | {
      action: "close";
      view_id: string;
    }
  | {
      action: "split";
      view_id: string;
      area_id: string;
      edge: "left" | "right" | "up" | "down";
    }
  | {
      action: "move";
      view_id: string;
      area_id: string;
      index: number;
    };
export type SnapshotSections =
  | UsageSnapshot1
  | UsagePreferences
  | UsagePinSetPayload
  | UsageHiddenSetPayload
  | UiStateUsageHints
  | FocusCheckoutPayload
  | InterfaceLanguageSetPayload
  | AgentLogoMode
  | AgentLogoModeSetPayload
  | PaneTurnRowMode
  | PaneTurnRowModeSetPayload
  | ColorThemeSetPayload
  | LinkOpen
  | LinkOpenSetPayload
  | HtmlForm
  | ViewShowAsPayload
  | TerminalFrame
  | AgentNotice
  | DesktopNoticesPayload
  | DesktopActivityPayload
  | HumanTurnDonePayload
  | AutomationCall
  | AutomationResult
  | AccessCall
  | AccessResult
  | AccessSnapshot
  | DeskThreadOpener
  | DeskThreadHeadFlags
  | DeskThreadPlace
  | DeskThreadStart
  | DeskThreadOrigin
  | DeskBotConversation
  | WindowThread
  | AccessIdPayload
  | BotStarter
  | GuestPaneClosePayload
  | DeskTypingPayload
  | ThreadSource
  | DeskMentionThread
  | DeskThreadsRead
  | DeskThreadsPage
  | DeskOutsidePlace
  | VoiceStart
  | VoiceSession
  | VoiceAudioHeader
  | VoiceModel
  | VoicePhrase
  | VoiceUtteranceEnd
  | VoiceFinal
  | VoiceError;
/**
 * The core's shared explicit interface language. Null follows each client's primary system language, with English for unsupported languages. Invalid stored values publish en with a diagnostic and remain stored until an explicit edit.
 */
export type InterfaceLanguage = null | "en" | "ko" | "zh-CN" | "ja";
/**
 * Whether the sidebar, the Sessions list and the tab bar draw an agent's provider logo before its title. Hidden is the default and what a store without the field, or with a value this build does not know, publishes.
 */
export type AgentLogoMode = "shown" | "hidden";
/**
 * How an agent pane draws its turn row, the operator's last request and the agent's answer, over the terminal: one_line keeps every turn and ask on one line and is the default, what a store without the field or with a value this build does not know publishes (with the diagnostic ui_state.pane_turn_row_mode_unknown); two_lines gives the request its own line above the answer; off draws no turn row, an ask rides the pane head as a mark, and a pane with live children keeps its children button.
 */
export type PaneTurnRowMode = "one_line" | "two_lines" | "off";
/**
 * The palette every window draws in, `ui_state.color_theme`: hide is the landing page's Owl Field colors and the default (a store without the field opens hide), neutral the grey chrome. Independent of `ui_state.theme`, which picks light, dark or system. A stored value the core does not know opens hide with the diagnostic ui_state.color_theme_unknown.
 */
export type ColorTheme = "hide" | "neutral";
/**
 * Where a plain click on a web link opens, `ui_state.link_open`: hide as a browser display (in the Workspace in front, or on Hide Bot's desk in a bot's room) and the default (a store without the field opens hide), browser in the default browser. Cmd-click (Ctrl off macOS) always opens the other way. Files and folders are not covered. A stored value the core does not know opens hide with the diagnostic ui_state.link_open_unknown.
 */
export type LinkOpen = "hide" | "browser";
/**
 * What a View of an HTML file shows: its page or its source text.
 */
export type HtmlForm = "page" | "source";
/**
 * A bot connection talks with one bot by id. Readers also accept full from an older core.
 */
export type AccessMode =
  | {
      kind: "bot";
      bot: string;
    }
  | {
      kind: "full";
    };
/**
 * The opener of a bot thread and the author of posts, queued replies and answers. An absent author is the operator. A local program is optional attribution on that same operator.
 */
export type DeskThreadOpener =
  | {
      kind: "operator";
      from?: string;
    }
  | {
      kind: "automation";
      id: string;
      name: string;
      /**
       * The day its run wrote (`MM-DD`); empty on the first post of an automation's one thread, which is titled by the automation's name (ADR 0070).
       */
      day: string;
      /**
       * The run whose message this is in the automation's one thread, and how it ended as its agent reported (`hide automation report`); no `outcome` once a reply follows is a run that ended without reporting, which counts as found. Absent on a post from before one thread per automation.
       */
      run?: {
        number: number;
        outcome?: "found" | "nothing" | "unchecked" | "done";
        note?: string;
      };
    }
  | {
      kind: "connection";
      id: string;
      name: string;
    }
  | {
      kind: "bot";
      id: string;
      name: string;
    };
/**
 * The centre conversation and hotkey each have one row per bot. Outside posts are grouped by opener.id (connection), opener.from (program) or terminal.
 */
export type DeskThreadPlace = "conversation" | "hotkey" | "connection" | "program" | "terminal";
/**
 * A shortcut places the new message and opens its thread in one send. A draft names an existing message. Repeat the draft's intent to retrieve the same thread.
 */
export type DeskThreadStart =
  | "new"
  | {
      conversation: number;
      item: number;
    };

export interface HideWireTypes {
  frame?: HidedWs;
  sections?: SnapshotSections;
  [k: string]: unknown;
}
export interface Handshake {
  token: string;
  schema_version: 2;
  /**
   * `web` and `desktop` are the shell's windows. `cli` is `hide <path>` on the core's own machine: the connection carries one projectOpen request and its workspace_result, and is never a screen.
   */
  client_kind?: "web" | "desktop" | "cli";
  have_revision?: number;
  /**
   * Explicitly requests independently retained rest fields, with nested navigator, terminal and status omissions. Missing keeps schema-2 complete-rest replacement. Unknown formats close with schema_mismatch (4003).
   */
  snapshot_format?: "semantic-rest-v1";
  /**
   * With snapshot_format, asks for the changed rows of the long lists in place of each whole list (see restPatch). A field of its own because a daemon from before it refuses a format it does not know and ignores this.
   */
  rest_patch?: boolean;
  /**
   * The `core_instance` of the daemon frame that came before the snapshot `have_revision` was read from. A core started since (a move, a rollback or an update) answers a whole snapshot whatever `have_revision` says, since each core numbers its own revisions.
   */
  have_core?: string;
  /**
   * The `terminal_sequence` of the last terminal frame a reconnecting client applied. With a delta and the `have_terminal_epoch` of the hub that gave it, it resumes every pane from there (a pane the hub's ring no longer reaches is drawn again from a full frame); a client that kept its terminals and names none, or names it without this hub's epoch, has every pane drawn again; a client given a whole snapshot ignores it.
   */
  have_terminal_sequence?: number;
  /**
   * The `terminal_epoch` of the terminal frame `have_terminal_sequence` came from. Each daemon's hub draws its own, so a page that outlived its daemon names an epoch the new hub does not have and is drawn again whole.
   */
  have_terminal_epoch?: string;
  /**
   * Sent by another computer's view of this one whose desktop app draws this computer's browser displays in it (docs/BROWSER_DISPLAYS.md, A page in another computer's screen): the daemon counts it among what draws pages, so an agent here may open one with no desktop window of this computer. A window of this computer, and an older guest's view, send none.
   */
  draws_pages?: boolean;
}
/**
 * snapshot/delta carry the core state; terminal carries pane output beside them, never through the core (see terminalFrame); clipboard {pane_id, text_base64} is what a pane's program wrote to the clipboard (OSC 52), at most 192 KiB of text, sent once to each desktop or web window connected when it was written and kept for none that connects, resumes or redraws later, so a window in front writes it to its clipboard once; error answers a malformed client event; directory_list answers a `file_list`, and path_refused answers any event whose path failed its boundary - the $HOME line for `create_workspace` and `clone_repository`, the checkout-root line for `file_list`, `file_open`, `reveal_path`, `file_save`, `file_create`, `dir_create`, `path_rename`, `path_move`, `path_copy`, `path_import`, `path_trash` and `file_bytes` (see directoryList and pathRefused). A `file_list`, `file_open`, `reveal_path`, `file_save`, `file_create`, `dir_create`, `path_rename`, `path_move`, `path_copy`, `path_import` or `path_trash` that names an SSH device in `device_id` never meets this machine's checkout roots: the core accepts it only for the checkout in front on that device and the device's helper confines every path to that checkout's opened root. file_bytes_error answers a `file_bytes` read the daemon could not serve as bytes (see fileBytes). directory_unavailable answers a `file_list` for a checkout on an SSH device that its helper could not list (see directoryUnavailable). directory_changed announces that a watched folder changed, so the client re-reads that one folder (see directoryChanged). file_changed announces that a file the View areas of the Workspace in front show changed on disk, so each View showing it reads it again (see fileChanged). attachment_refused answers an `attachment_stage` or `attachment_commit` that could not be staged (see attachments). file_index_result answers a `file_index` query with the ranked checkout paths (see fileIndex), and file_index_all_result a `file_index_all` query with the ranked paths of every registered project (see fileIndexAll). pane_ask and pane_choice_result answer a window's `pane_ask` and `pane_choice`, to that connection alone (see paneAsk and paneChoice). project_target answers a `project_target` probe (see projectTarget and projectTargetResult). automation_result answers an `automation_call` to the window that sent it (see automationCall and automationResult). desk_thread_result answers a `desk_thread_call` to the window that sent it (see deskThreadCall and deskThreadResult). access_result answers an `access_call` to this machine's own window that sent it, the only frame that carries a made bot's code (see accessCall and accessResult). guest_pane_close_result answers a `guest_pane_close` to the window that sent it (see guestPaneClosePayload and guestPaneCloseResult). clone_target answers a `clone_target` question about where a clone would land (see cloneTarget). daemon is the first frame after a valid handshake and describes the daemon itself (see daemonInfo). agent_notice reaches only a desktop window, and only while one has asked for it with `desktop_notices` (see agentNotice and desktopNoticesPayload). core_link is where a node's link to its core stands, sent to a screen the node holds while the core cannot draw it: `phase` `connecting`, `updating`, `waiting`, `stopped` or `disconnected`, `machine`, the core machine's name when its hello gave it, else null, `alias`, the SSH alias the node dials its core by, which a screen that has not drawn the core names instead of an empty machine, `problem`, the ssh failure as the device row groups it (`sign_in_needed`, `sign_in_refused`, `host_key_changed`, `cannot_connect`, ...) while `stopped`, else null, `splits`, whether this machine becomes a Hide of its own once it reaches its core, which only a build that offers connections between two Hides does, so a `waiting` screen says the migration waits and any other that it reconnects, and `sign_in`, what ssh asks the dial a held screen's Retry started, in the device row's shape (`question`, `kind` and its fields, `key_command`), sent to that screen only, else null; that screen answers it with a `core_link` event {action: `sign_in`, question, reply: `text` with `text`, `accept` or `cancel`}, another screen's answer reaches nothing, and a `cancel`, that screen's end, or five minutes on a browser check or a key touch ends the attempt, whether or not a question showed yet; a connect no screen made (`hide connect`, a launch) asks nobody; one press asks at most one sign-in. `stopped` is a failure only the operator can fix: nothing dials again until a window connects (`hide connect`) or a screen's `core_link` event {action: `retry`}. `disconnected` is the operator's own end of the link: a screen's `core_link` event {action: `disconnect`} ends it from that machine's node daemon, which records it so a restart keeps it, and {action: `reconnect`} restores it; the node takes that event even while it holds the screen, and answers a change it could not make with an error frame whose payload is {kind: `core_link`, reason: `not_changed`}. Once the core draws a node's screen, the node's daemon sends one more before the core's snapshot, `phase` `live` with `split_failed`: why this machine was not made a Hide of its own, paired with its core's machine, on this connection (`split_not_reached`, `split_refused`, `split_not_connected` or `split_not_saved`), else null; a screen's {action: `retry`} then ends the link and tries once more. browser_comment answers a window's `browser_comment` event, which turns Comment mode on a browser View on or off: {workspace, display_id, on, reason} names the View in its checkout, since display ids repeat across checkouts, and on: false says the mode ended, with `reason` null when the operator ended it, or why it could not start or went on (`display_busy`, `comment_limit`, `comment_unavailable_here`, or the page's lease failure); while it is on, a frame with `pick` {id, anchor, at} is a place the operator picked in the page, whose screenshot hided holds, one with `open` {id, at} a pin they pressed, `at` being where it shows as fractions of the page's viewport, and one with `dropped` true says the page navigated, to another document or within the same one, and the held pick is gone; the window writes the note itself and adds it with a `browser_comment` event carrying `add` {pick, note}; only this machine's own window (a desktop or web window whose connection its token proved, never a pane's scoped connection) may send it, and only a window, this machine's or another machine's view of it, `view_comment` and `view_feedback_send`. A `file_bytes` read that succeeds is answered with one or more binary frames on the same socket, not a text frame (see fileBytes). window_call reaches every window of the core's machine after a `hide <path>` brought a project in front (see projectOpen), its payload {device_id, path, checkout_id} naming that project's checkout, `checkout_id` null while a device's new project is not listed yet: a desktop window comes forward, and every window shows that project once the core has it in front; or after a `desk_thread_call` `send` with `open` was taken, its payload {desk_thread: {thread, bot}}: a window that opens bot rooms comes forward on that thread, and the small window of Ask with a hotkey, which opens none, does nothing. pairing is the pairings under way between this machine and another Hide (see pairingView), sent first and on every change to this machine's own windows only, never to a phone or to another machine's view of this one, so a screen without it offers no pairing; pairing_result answers one `pairing_*` event to the window that sent it (see pairingResult). refused answers, to that connection alone, an event it may not send or a kind no one classified (see refused): every client event kind declares which connections may send it (`hided/src/server/event_class.rs`), another machine's view of this one sends only the kinds that work a screen, the core never sees a refused event and no screen's `status.last_error` names it; the page ignores the frame and the daemon logs an `event.refused` diagnostic. viewer {key} is sent once, as it opens, to a view another machine shows of this one and to no other screen (see viewerFrame): the key of the machine whose view it is, by which its Settings find that machine's copy of its settings (`status.settings_copy`) and whether it may copy (`navigator.peers[].settings_copy`). voice_model, voice_phrase, voice_utterance_end, voice_final and voice_error carry dictation: speech a window records goes to this machine's daemon and comes back as text, phrase by phrase (see voice).
 */
export interface ServerFrame {
  type:
    | "daemon"
    | "snapshot"
    | "delta"
    | "terminal"
    | "error"
    | "directory_list"
    | "directory_unavailable"
    | "path_refused"
    | "project_target"
    | "file_bytes_error"
    | "directory_changed"
    | "file_changed"
    | "file_index_result"
    | "file_index_all_result"
    | "pane_ask"
    | "pane_choice_result"
    | "attachment_refused"
    | "start_words"
    | "thread_input_result"
    | "open_external_result"
    | "clone_target"
    | "home_folder_list"
    | "importable_projects"
    | "core_link"
    | "agent_notice"
    | "browser_comment"
    | "window_call"
    | "clipboard"
    | "automation_result"
    | "desk_thread_result"
    | "access_result"
    | "guest_pane_close_result"
    | "viewer"
    | "pairing"
    | "pairing_result"
    | "refused"
    | "voice_model"
    | "voice_phrase"
    | "voice_utterance_end"
    | "voice_final"
    | "voice_error";
  payload: {
    /**
     * Present only after snapshot_format negotiation. Each rest field replaces one semantic value; omissions retain, explicit null/empty values clear. Navigator, terminal and status merge their independently revisioned fields. Cursor zero/reset carries all fields.
     */
    rest_format?: "semantic-rest-v1";
    rest_patch?: RestPatch;
    usage?: UsageSnapshot;
    [k: string]: unknown;
  };
  message?: string;
}
/**
 * The changed rows of navigator.workspaces, agents, devices and agent_scope and of status.remote, only on a connection that asked for them; rest beside it leaves those fields out. A snapshot, and the first delta after a reconnect, carry them whole in rest and no patch.
 */
export interface RestPatch {
  base: number;
  navigator?: {
    [k: string]: RestPatchStep;
  };
  status?: {
    [k: string]: RestPatchStep;
  };
}
/**
 * The independently revisioned top-level usage section in a snapshot or delta. Delta omission preserves the previous value; an empty nodes array clears it. A fresh snapshot, including a future-cursor reset, always carries the complete section. Usage-only changes do not resend rest.
 */
export interface UsageSnapshot {
  nodes: NodeUsage[];
}
export interface NodeUsage {
  node: string;
  agents: AgentUsage[];
  history: UsageHistory | null;
  /**
   * Each of the node's projects' last seven days of cost and tasks (PRD lane-two-columns B31, project-panel-results B21-B34): absent until the first build succeeds, so a cost not read yet is not drawn as zero (B33); a project that ran no call is not listed. Amounts are millionths of a dollar.
   */
  projects?: ProjectCost[];
  /**
   * The latest build of projects failed; the last built list stays. Absent otherwise.
   */
  projects_failed?: boolean;
  /**
   * What Hide AI's own calls cost in the seven days, kept apart from every task (PRD project-panel-results D-10, B24); absent until a build succeeded.
   */
  hide_ai_week_micro_usd?: number;
  /**
   * Each bot's last seven days on this machine (mission-134): every session its threads started, the thread's own agent's, the ones its line keeps and every session under them by the recorded parents, each once. Absent until the first build succeeds, so a week not read yet is not drawn as zero; a build that fails is said by projects_failed. A bot with no kept thread is not listed. A thread keeps one session of its own agent, so the calls of a session that could not be loaded and was replaced leave the week unmarked. Amounts are millionths of a dollar.
   */
  bots?: BotWeek[];
}
export interface AgentUsage {
  agent: string;
  limits: LimitCell;
  consumption: ConsumptionCell;
  /**
   * The limits of each of this machine's profiles of the agent, in the list's order (PRD agent-profiles B23); absent with none.
   */
  profiles?: ProfileUsage[];
}
export interface LimitReading {
  /**
   * @maxItems 16
   */
  windows: WindowReading[];
}
export interface WindowReading {
  kind: WindowKind;
  scope:
    | {
        kind: "all";
      }
    | {
        kind: "model";
        label: string;
      };
  outcome: WindowOutcome;
}
export interface ConsumptionReading {
  popover: UsageRange;
  year: UsageRange;
  retained: {
    since: string | null;
    amount: UsageAmount;
    /**
     * @maxItems 32
     */
    providers: string[];
  } | null;
}
export interface UsageRange {
  /**
   * Inclusive civil-date calendar bound owned by the core.
   */
  calendar_start: string;
  /**
   * Inclusive civil-date calendar bound owned by the core.
   */
  calendar_end: string;
  /**
   * Sparse recorded days, including calls with zero new tokens. The shell fills omitted dates inside the inclusive calendar bounds.
   *
   * @maxItems 371
   */
  days: UsageDay[];
  amount: UsageAmount;
  since: string | null;
  active_days: number;
  observed_days: number;
  peak: {
    date: string;
    new_tokens: number;
  } | null;
  current_streak: number;
  longest_streak: number;
  reading: boolean;
  limited: boolean;
  files_done: number;
  files_total: number;
  /**
   * The first retained day Hide AI was counted on; no earlier day is. Only the all-agents range carries it.
   */
  hide_ai_since: string | null;
}
export interface UsageDay {
  date: string;
  week: number;
  weekday: number;
  today: boolean;
  recent_week: boolean;
  level: number;
  pending: boolean;
  amount: UsageAmount;
  /**
   * @maxItems 3
   */
  top_agents: UsageContribution[];
  /**
   * @maxItems 6
   */
  agents: UsageContribution[];
  other_agents: number;
  /**
   * Only the all-agents range carries it, on a day Hide AI was counted; an agent's own range is that agent's sessions.
   */
  hide_ai: UsageHideAiDay | null;
  /**
   * What each machine used that day, its sessions and Hide AI together, most first. Only the all-agents range carries it, and only once the ledger counts more than one machine; absent otherwise.
   *
   * @maxItems 64
   */
  devices?: UsageDeviceAmount[];
}
export interface UsageAmount {
  calls: number;
  new_tokens: number;
  tokens: UsageTokens;
  cost: UsageCost;
}
export interface UsageTokens {
  input: number;
  output: number;
  cache_read: number;
  cache_write: number;
  cache_write_1h: number;
  reasoning: number | null;
}
export interface UsageCost {
  micro_usd: number;
  partial: boolean;
  waiting: boolean;
  stale: boolean;
  incomplete: boolean;
  /**
   * @maxItems 8
   */
  unpriced_models: string[];
  other_unpriced_models: number;
}
export interface UsageContribution {
  agent: string;
  new_tokens: number;
  share_basis_points: number;
}
/**
 * Hide's own background AI on one day. Its known part is already inside the day's amount.
 */
export interface UsageHideAiDay {
  amount: UsageAmount1;
  /**
   * The known Hide AI new tokens over the day's new tokens.
   */
  share_basis_points: number;
  /**
   * @maxItems 5
   */
  features: UsageHideAiFeature[];
  /**
   * Attempts that were submitted and reported no usage. A count of calls, never tokens, so it is in no amount.
   */
  unknown_calls: number;
}
/**
 * The sum of features. A lower bound (cost.partial) when unknown_calls is not zero.
 */
export interface UsageAmount1 {
  calls: number;
  new_tokens: number;
  tokens: UsageTokens;
  cost: UsageCost;
}
export interface UsageHideAiFeature {
  /**
   * The closed group a router request's feature id falls into; an id outside the list is other.
   */
  feature: "labels" | "memory" | "factory" | "issue" | "other";
  amount: UsageAmount;
  /**
   * Provider ids of the models that answered, for the row's marks.
   *
   * @maxItems 8
   */
  providers: string[];
}
export interface UsageDeviceAmount {
  /**
   * The machine's device id: this one's own node, a device read here, or a paired machine whose days it handed over.
   */
  device: string;
  amount: UsageAmount;
}
export interface ProfileUsage {
  id: string;
  /**
   * Another profile listed before it, or the agent's default account, runs in the same account: Settings > Agents draws a dash for it.
   */
  shared?: boolean;
  limits?: LimitCell;
}
export interface UsageHistory {
  /**
   * Newest recorded model/day contributions inside the year calendar. Absent on older daemons; unknown model names are null. No model is inferred from aggregate totals.
   *
   * @maxItems 4096
   */
  models?: UsageModelDay[];
  /**
   * Model detail exceeded 4096 rows. Listed contributions are partial; the independent daily and period totals are unchanged.
   */
  models_limited?: boolean;
  /**
   * Each other machine the ledger counts that Hide still knows (connected, or registered and offline), and how current its days are; a machine removed from Hide is not listed, though its kept days still count. Absent while there is none.
   *
   * @maxItems 64
   */
  devices?: UsageDeviceState[];
  popover: UsageHistorySurface;
  year: UsageHistorySurface;
}
/**
 * One recorded day/agent/model contribution on the core node. Hide AI is already in all-agent totals. Per-model call counts are reports, not backend attempts.
 */
export interface UsageModelDay {
  date: string;
  agent: string;
  model: string | null;
  hide_ai: boolean;
  amount: UsageAmount;
}
export interface UsageDeviceState {
  device: string;
  /**
   * When its usage was last read or handed whole; absent before the first time.
   */
  as_of_ms?: number;
  /**
   * Its last read or ask failed; the cause is in the diagnostic log. Absent when false.
   */
  failed?: boolean;
  /**
   * Hide still knows it but reaches it neither to read nor to ask (offline): its kept days still count, as of as_of_ms. Absent when false.
   */
  away?: boolean;
}
export interface UsageHistorySurface {
  range: UsageRange;
  /**
   * @maxItems 6
   */
  shares: UsageShare[];
}
export interface UsageShare {
  contribution: UsageContribution;
  since: string | null;
  lifetime: UsageAmount;
  /**
   * @maxItems 32
   */
  providers: string[];
}
export interface ProjectCost {
  workspace_id: string;
  micro_usd: number;
  /**
   * New tokens of the seven days' calls: input, output and cache writes.
   */
  tokens: number;
  /**
   * @maxItems 7
   */
  days: {
    date: string;
    micro_usd: number;
  }[];
  /**
   * @maxItems 16
   */
  models: {
    agent: string;
    model: string | null;
    micro_usd: number;
  }[];
  agents: {
    agent: string;
    micro_usd: number;
  }[];
  unpriced_agents: string[];
  partial: boolean;
  waiting: boolean;
  stale: boolean;
  limited: boolean;
  /**
   * The seven days' tasks, costliest first, at most 200 (PRD project-panel-results D-09, B27-B34): a top-level session with its children and grandchildren, a child that opened its own pull request standing as its own task, and a mission as one task.
   *
   * @maxItems 200
   */
  tasks: TaskCost[];
  /**
   * Every task of the seven days, the ones past the cap included (B34).
   */
  tasks_total: number;
  week: ProjectWeek;
}
export interface TaskCost {
  id: string;
  kind: "task" | "mission";
  root: {
    agent: string;
    session_id: string;
  };
  mission?: TaskMission;
  micro_usd: number;
  tokens: number;
  /**
   * Some of its calls had no price, so its amount is a lower bound.
   */
  unpriced: boolean;
  started_at_unix_ms: number;
  ended_at_unix_ms: number;
  /**
   * From its first session's first call to its pull request's merge, else to its last call (D-11).
   */
  elapsed_ms: number;
  /**
   * Every session's working time added up, parallel ones included (D-11).
   */
  worked_ms: number;
  /**
   * Its sessions, the root first and each child under its parent, at most 32.
   *
   * @maxItems 32
   */
  sessions: {
    agent: string;
    session_id: string;
    depth: number;
    micro_usd: number;
    tokens: number;
    worked_ms: number;
    unpriced: boolean;
  }[];
  sessions_total: number;
  result: TaskResult;
  /**
   * What it said last, for a task with no result (B32, D-21): the line the record kept for its root session's last judged turn, else the first line of its live row's last words; absent when neither is left.
   */
  last_line?: string | null;
}
export interface TaskMission {
  id: string;
  title: string;
  prs: number;
  merged: number;
  reopened: number;
  /**
   * @maxItems 64
   */
  nodes: {
    key: string;
    title: string;
    pr: number | null;
    attempts: number;
    reopened: number;
    micro_usd: number;
    tokens: number;
    worked_ms: number;
  }[];
  /**
   * Every node of the mission; `nodes` lists the first 64.
   */
  nodes_total: number;
}
/**
 * What a task left (B30): `working` while one of its sessions works, else the pull request it made, else changes left in the checkout it ran in last, else a `git commit` its record kept in a checkout whose commits are in the default branch, else none.
 */
export interface TaskResult {
  kind: "working" | "pr" | "changes" | "commit" | "none";
  number?: number;
  state?: "open" | "merged" | "closed";
}
/**
 * The seven days' results (PRD project-panel-results B21, B22): pull requests merged and open, missions and how often they were opened again, merged pull requests per day under the day bars, the averages over the tasks whose pull request merged, and the tasks that ended with no result.
 */
export interface ProjectWeek {
  merged_prs: number;
  open_prs: number;
  missions: number;
  mission_reopened: number;
  /**
   * @maxItems 7
   */
  merged_by_day: number[];
  per_pr: {
    micro_usd: number;
    tokens: number;
    elapsed_ms: number;
    worked_ms: number;
    /**
     * A task in the average had calls with no price, so the cost is a lower bound (B23).
     */
    unpriced: boolean;
  } | null;
  no_result_tasks: number;
  no_result_micro_usd: number;
  /**
   * A task with no result had calls with no price, so its cost is a lower bound (B23).
   */
  no_result_unpriced: boolean;
}
export interface BotWeek {
  bot: string;
  micro_usd: number;
  /**
   * New tokens of the seven days' calls: input, output and cache writes.
   */
  tokens: number;
  /**
   * @maxItems 7
   */
  days: {
    date: string;
    micro_usd: number;
  }[];
  /**
   * @maxItems 16
   */
  models: {
    agent: string;
    model: string | null;
    micro_usd: number;
  }[];
  /**
   * The priced models past the sixteen models names.
   */
  models_more: number;
  /**
   * The priced projects past the sixteen projects names.
   */
  projects_more: number;
  /**
   * Each project's priced amount, largest first; workspace_id null is the calls outside every project.
   *
   * @maxItems 16
   */
  projects: {
    workspace_id: string | null;
    micro_usd: number;
  }[];
  /**
   * The costliest threads, at most three.
   *
   * @maxItems 3
   */
  costly: {
    number: number;
    title: string;
    micro_usd: number;
    /**
     * Some of its calls had no price, so its amount is a lower bound.
     */
    unpriced: boolean;
  }[];
  /**
   * The bot's threads that moved in the seven days.
   */
  threads: number;
  /**
   * Those threads' replies.
   */
  replies: number;
  /**
   * The bot's sessions that made a call in the seven days.
   */
  sessions: number;
  /**
   * Their working time added up: the gaps between a session's calls up to five minutes.
   */
  worked_ms: number;
  /**
   * The missions whose Conductor is among those sessions.
   */
  missions: number;
  missions_ended: number;
  unpriced_agents: string[];
  partial: boolean;
  waiting: boolean;
  stale: boolean;
  limited: boolean;
}
export interface ClientEvent {
  schema_version: 2;
  kind: string;
  payload: {
    [k: string]: unknown;
  };
  [k: string]: unknown;
}
/**
 * A pane-scoped query on a capability-authenticated WebSocket. The daemon derives device, pane, and Workspace from the credential and current core projection.
 */
export interface WorkspaceQuery {
  type: "workspace_query";
  request_id: WorkspaceRequestId;
  query: "info" | "view_list";
  background_session?: BackgroundSession;
}
/**
 * One pane-scoped document or View transition. Repeating the same request ID and command returns its recorded result within the ten-minute retry window.
 */
export interface WorkspaceAction {
  type: "workspace_action";
  request_id: WorkspaceRequestId;
  command: WorkspaceCommand;
  background_session?: BackgroundSession;
}
/**
 * `hide links`: a read of the link record on a capability-authenticated WebSocket, answered as a workspace_result without a shell. The caller checkout's Project is the scope unless all_projects is set; a target only another Project holds is refused with other_project, and one the record never saw with not_found.
 */
export interface LinksQuery {
  type: "links";
  request_id: WorkspaceRequestId;
  query: {
    all_projects?: boolean;
    target:
      | {
          kind: "pr";
          number: number;
        }
      | {
          kind: "issue";
          number: number;
        }
      | {
          kind: "branch";
          name: string;
        }
      | {
          kind: "session";
          id: string;
        };
  };
}
/**
 * The `Memory` hook request: an agent hook's Project Memory, answered by the core from the one store it owns whichever machine the agent runs on, as a workspace_result without a shell. The Project is the one holding the caller pane's attested checkout, read by that checkout's own node; the request never names it. The core's own node and any registered linked device have Memory through that device's node, regardless of connection direction; a link that is down or a helper without a Memory reader refuses immediately with a diagnostic reason, and a disconnected node refuses its callers with hide_unavailable. No store is copied to the device. result is {context, outcome, count?}: context is the Memory text or null, a prompt's cards with their signed receipt and a session start's card index without one, and outcome one of provided (with count), empty, disabled, unavailable, deadline, project_unresolved. The prompt is at most its first 8 KiB, and the core spends at most 1 s on the answer.
 */
export interface MemoryHookAsk {
  type: "memory_hook";
  request_id: WorkspaceRequestId;
  event: "SessionStart" | "UserPromptSubmit";
  runtime: "claude" | "codex" | "pi" | "omp" | "antigravity" | "hermes" | "opencode";
  session: string;
  prompt?: string;
}
/**
 * `hide <path>`: a folder of the caller's machine opened as a project, answered as a workspace_result with {label, path, added, window}: the checkout that came forward, whether this request registered it, and whether a window of the core's machine was open to be called forward (a `window_call` frame). Sent on a `cli` connection with the daemon's token, the folder is the core's machine's; sent with a pane capability, it is the capability's machine's, never a field of the request. A folder no registered checkout holds is registered by the same `create_workspace` Add a project sends, judged on hided's $HOME line or by the device's helper, with no confirmation, so a folder outside home is refused needs_confirmation; a refusal's reason is that line's code or the core's error kind with `_` for `.`.
 */
export interface ProjectOpen {
  type: "project_open";
  request_id: WorkspaceRequestId;
  path: string;
}
/**
 * A pane-scoped request outcome. A successful action result includes context, request_id, changed, view_id, and optionally area_id; a refusal names reason and next_action.
 */
export interface WorkspaceResult {
  type: "workspace_result";
  request_id?: WorkspaceRequestId;
  ok: boolean;
  result?: {
    [k: string]: unknown;
  };
  reason?: string;
  next_action?: string;
  [k: string]: unknown;
}
export interface UsageSnapshot1 {
  nodes: NodeUsage[];
}
export interface UsagePreferences {
  /**
   * @maxItems 3
   */
  pinned: {
    agent: string;
    window: WindowKind;
  }[];
  /**
   * @maxItems 7
   */
  hidden: string[];
}
export interface UsagePinSetPayload {
  agent: string;
  window: WindowKind;
  enabled: boolean;
}
export interface UsageHiddenSetPayload {
  agent: string;
  hidden: boolean;
}
/**
 * Two fields a `ui_state_update` payload may carry beside the UI state it replaces; the core never persists or echoes them, and an absent field keeps the core's value. usage_window_visible: a shell window is on screen, so the core reads each provider every five minutes. usage_popover_open: the Weekly Usage popover is open; its change from false to true reads again any provider last read more than a minute ago.
 */
export interface UiStateUsageHints {
  usage_window_visible?: boolean;
  usage_popover_open?: boolean;
  [k: string]: unknown;
}
/**
 * focus_checkout: one admitted focus and optional sidebar disclosure transition. Unknown workspace/checkout refuses the disclosure intent before either value changes.
 */
export interface FocusCheckoutPayload {
  workspace_id: string;
  checkout_id: string;
  focus_device?: boolean;
  display_id?: string;
  expanded?: boolean;
  project_expanded?: boolean;
}
/**
 * Payload of interface_language_set. This event alone edits the core preference; ui_state_update never changes it.
 */
export interface InterfaceLanguageSetPayload {
  language: InterfaceLanguage;
}
/**
 * Payload of agent_logo_mode_set. This event alone edits the core preference; ui_state_update never changes it, and a mode the event does not name is refused and changes nothing.
 */
export interface AgentLogoModeSetPayload {
  mode: AgentLogoMode;
}
/**
 * Payload of pane_turn_row_mode_set. This event alone edits the core preference; ui_state_update never changes it, a mode outside paneTurnRowMode is refused and changes nothing, and the current mode again saves nothing.
 */
export interface PaneTurnRowModeSetPayload {
  mode: PaneTurnRowMode;
}
/**
 * Payload of color_theme_set. This event alone edits the color theme; ui_state_update never changes it, a value outside colorTheme is refused, and the current value again saves nothing.
 */
export interface ColorThemeSetPayload {
  color_theme: ColorTheme;
}
/**
 * Payload of link_open_set. This event alone edits where a web link opens; ui_state_update never changes it, a value outside linkOpen is refused, and the current value again saves nothing.
 */
export interface LinkOpenSetPayload {
  link_open: LinkOpen;
}
/**
 * Payload of view_show_as. The View display_id of workspace, which shows a checkout's HTML file as its page or its source, turns into the other form in place: the same tab, where it stands. A source with unsaved work does not turn into its page.
 */
export interface ViewShowAsPayload {
  workspace: {
    device_id: string;
    path: string;
  };
  display_id: string;
  form: HtmlForm;
}
/**
 * Payload of a terminal frame: pane output from the screen-side hub (PRD core-host-node-terminal D-11, D-22), in the order the panes' nodes produced it. One sequence numbers every pane's chunks; terminal_sequence is the client's cursor after this frame, which it names as have_terminal_sequence, with terminal_epoch as have_terminal_epoch, when it reconnects; each daemon's hub has its own epoch, so a cursor resumes only on the hub that gave it. After a whole snapshot the client resets every terminal and is sent a terminal frame with no chunks that gives its new cursor. A pane whose output a client left unsent past 1 MiB, or that a resume cannot reach, sends that client nothing more until a full frame redraws it. Keys go the other way as the `key` event {pane_id or pending_request, bytes_base64, paste?}, where `paste: true` marks text the screen pasted, its line breaks carriage returns, which the pane's holder wraps in bracketed paste only when the program turned that mode on (the screen cannot know: the fragments it draws never carry the mode), a wheel as `terminal_scroll` {pane_id, direction, lines, column?, row?, modifiers?}, a pointer event as `terminal_mouse` {pane_id, action, button?, column, row, modifiers?, outside?}, and a view's grid as `terminal_viewport` {pane_id, cols, rows, new_view}; all reach the pane's node directly and never the core.
 */
export interface TerminalFrame {
  chunks: {
    pane_id: string;
    bytes_base64: string;
  }[];
  terminal_epoch: string;
  terminal_sequence: number;
}
/**
 * Payload of an agent_notice frame (PRD first-run-onboarding D-09, mission-126): the daemon's one notifier rings each line that enters 내 차례 once, and nothing else. Each notice is one line, a root agent or a line no agent row carries (`kind`), or several lines that entered together as one (`kind` `list`, `count` lines, worded by its first); clear lists the tags of notifications to withdraw because their lines left 내 차례. Whether a notification shows, and its words, is the window's and the host's to decide. A notice goes to one place (PRD device-connect-iroh D-60): the frame carries this machine's own only while someone uses this computer, and one a machine this computer may open handed over because no one is at that machine, which carries `peer` and a tag of the form `peer:<connection id>|<that machine's tag>`; opening it shows that agent's pane on that machine's screen, or selects that machine's tile where the window draws no screen of it. `phones` says a phone was paired with a machine this computer may open (PRD device-connect-iroh D-70): the window shows it whichever notification switch is on and whoever is at this computer, named by that machine and the phone.
 */
export interface AgentNotice {
  notices: {
    tag: string;
    /**
     * Present on a notice another machine handed over: that machine's connection id, `navigator.peers[].key`. `device_id` and `pane_id` are then that machine's own names for the work.
     */
    peer?: string;
    device_id: string;
    pane_id: string;
    title: string;
    /**
     * `needs_you`; `done` only on a notice an older machine handed over, which the window does not show.
     */
    state: "needs_you" | "done";
    /**
     * What the line is: an agent's (`agent`, tag `<device id>|<pane id>`), a mission's (`mission`, tag `hide:mission|<mission id>`), a Hide Bot question's (`bot`, tag `hide:bot|<ask id>`, the ask id `desk:<thread>:<item>`), an automation's (`automation`, tag `hide:automation|<automation id>`), a legacy request (`connection` on an older core), or several lines at once (`list`, tag `hide:list|<id>`), which opens 내 차례. Absent on a notice an older machine handed over, which is an agent's.
     */
    kind?: "agent" | "mission" | "bot" | "automation" | "connection" | "list";
    /**
     * How many lines a `list` notice stands for, at least 2; 1 otherwise. Absent on a notice an older machine handed over.
     */
    count?: number;
    place: string;
    /**
     * The root row's status word code, or `look` for a View the operator has not looked at, worded as the eye mark (`To look at`, `볼 것`) with the View's name as detail. Optional for older frames.
     */
    status_code?:
      | "error"
      | "question"
      | "approval"
      | "working"
      | "done"
      | "idle"
      | "unknown"
      | "starting"
      | "waiting"
      | "unfinished"
      | "stopped"
      | "attached"
      | "sleeping"
      | "waking"
      | "sleep_failed"
      | "look"
      | null;
    /**
     * The core's chosen row detail, untranslated; absent or null means the original state-and-project body.
     */
    detail?: string | null;
    /**
     * A question the core asks on the row for the agent, which the window words in the interface language in place of detail: `plan_review` is a proposed plan of `steps` steps waiting for the operator's review, `mission_decision` is the decision `line` the Conductor's mission waits on with the count of open Views linked to it (`views`, absent at 0), `mission_attention` is a node (its title `node`) of the mission waiting on the operator to look and why (`reason`, `MissionAttentionReason`; `unmet`, for a refused close, is how many finished nodes have a line empty, absent otherwise), `input_unconfirmed` is a spawn's brief or a letter (`input`) Hide typed that the agent has not recorded, `held` when its composer was read still showing the text (not received rather than not confirmed), `spent` once its typings are used up, `human_turn` is a step only a person can take that the agent declared with `hide agent ask-human`: its declaration `id`, `kind` (`auth`, `permission`, or `install` for a `hide skill` / `hide mcp` install or update waiting on the operator's confirm, `HumanKind`), the `place` the person acts at and the `device` it runs on, absent for the core's own machine, `open_ask` is a question the agent put to the operator that still waits, as the session record's 나를 기다리는 것 lists it: the record's `id` for it, its words `line` and the sentence `quote` of the agent's answer that asks it, absent on one recorded before Hide kept it, `child_unanswered` is the agent resting without answering the question a child it delegated (its title `child`) waits on: who did not do what, and the operator opens the agent to have it answer, or, with `answer_here`, opens the child whose raised question the ask is, to answer it there, `screen` is a screen only a person ends that the agent stopped on, as the rule its screen matched names it (`asks`: `another_account`, `refused_send`, `usage_limit`, `sign_in` or `folder_trust`, `ScreenAsks`). A window that does not know the cause draws detail.
     */
    subject?:
      | null
      | {
          cause: "plan_review";
          steps: number;
        }
      | {
          cause: "mission_decision";
          line: string;
          views?: number;
        }
      | {
          cause: "mission_attention";
          node: string;
          reason:
            | "merged_unproven"
            | "worker_ended"
            | "pr_closed"
            | "unplanned_pr"
            | "conductor_failed"
            | "wake_refused"
            | "close_refused"
            | "human_gate"
            | "not_started"
            | "warning_stood"
            | "wait_stood"
            | "ci_failed"
            | "mission_cancelled"
            | "node_dropped"
            | "wait_expired"
            | "work_unlinked"
            | "work_unread";
          unmet?: number;
        }
      | {
          cause: "input_unconfirmed";
          input: "brief" | "letter";
          spent: boolean;
          held: boolean;
        }
      | {
          cause: "human_turn";
          id: string;
          kind: "auth" | "permission" | "install";
          place: string;
          device?: string;
        }
      | {
          cause: "open_ask";
          id: string;
          line: string;
          quote?: string;
        }
      | {
          cause: "child_unanswered";
          child: string;
          answer_here?: boolean;
        }
      | {
          cause: "screen";
          asks: "folder_trust" | "sign_in" | "another_account" | "refused_send" | "usage_limit";
        };
  }[];
  clear: string[];
  /**
   * A complete set of turn notification tags that stand for one connected computer. The desktop host closes only that computer's other turn notifications.
   */
  peer_notice_state?: {
    peer: string;
    kept: string[];
  };
  /**
   * Phones newly paired with a machine this computer may open, each told once: `peer` is that machine's connection id (`navigator.peers[].key`), `phone` the name it gave the phone (at most 64 characters), and `tag` the notification's tag, of the form `peer:<connection id>|phone|<name>`. Absent when there are none.
   */
  phones?: {
    tag: string;
    peer: string;
    phone: string;
  }[];
}
/**
 * Payload of the `desktop_notices` client event, accepted only from a desktop window and never sent to the core: wanted says whether this window shows the notices of 내 차례. The daemon rings this computer while any window wants them, and a window's closing withdraws its wish; turning on announces nothing that was already waiting.
 */
export interface DesktopNoticesPayload {
  wanted: boolean;
  /**
   * Sent by a window from before the Done notice was removed, whose Needs You switch it was; the window wants notices only when both are true. Absent means wanted.
   */
  needs_you?: boolean;
}
/**
 * Desktop-only desktop_activity event, of which hided tells the core only whether anyone sits at the computer, each time that changes. The main host reports system use on connection, use transitions and input resumed after a five-second pause; disconnect withdraws it. A true report counts as computer input. hided rests phone pushes only while any desktop reports in_use, at least one wants Needs You notifications and no later accepted phone action has taken over.
 */
export interface DesktopActivityPayload {
  in_use: boolean;
  /**
   * How long the computer had no input, as the host reads it: what a window showed since then was seen by nobody once the computer is out of use. Absent from an older host, whose windows then only stop looking from now on.
   */
  idle_seconds?: number;
}
/**
 * Payload of the `human_turn_done` client event (PRD ask-human B18): the operator's Done on the person's turn whose declaration is `declaration` (a row's `human_turn.id`). The core sends the declaring agent one letter and takes the declaration down; a declaration that no longer stands is ignored, so a repeat from any surface sends nothing more.
 */
export interface HumanTurnDonePayload {
  declaration: string;
}
/**
 * A client `automation_call` event is a call on this core's automations whose answer the window waits for (PRD automations B6-B8): the form's preview of a schedule and a name, its make and its edit. `call` is the same call the CLI's `hide automation` sends, tagged by `call` (`add`, `edit`, `pause`, `resume`, `run`, `remove`, `run_stop`, `run_open`, `run_viewing`, `run_result_open`, `seen`, `list`, `show`, `preview`; `hide_core::automations::Call`). hided asks the core on a blocking task and answers this window alone with an automation_result frame under the same `request_id`; a call it cannot read is answered `automation_call_invalid` without asking the core. A press whose result the snapshot shows is the window event of the same name (`automation_run`, `automation_pause`, ...) instead.
 */
export interface AutomationCall {
  request_id: string;
  call: {
    call: string;
    [k: string]: unknown;
  };
  [k: string]: unknown;
}
/**
 * Payload of an automation_result frame: the core's answer to the `automation_call` with this `request_id`, its value when it was done (`preview`: {reads_as, next_run_at_unix_ms, zone, own_folder}; `add`: {id, name, folder for an agent automation or bot, the bot a bot automation writes to (PRD bot-automation B1), next_run_at_unix_ms, run?, paused?}; `edit`: {id, next_run_at_unix_ms}), or the code it was refused with (`schedule_too_often`, `automation_name_taken`, `automation_call_invalid`, `automations_unavailable`, ...), which the window words.
 */
export interface AutomationResult {
  request_id: string;
  ok: boolean;
  value?: unknown;
  code?: string;
}
/**
 * A client `access_call` event, taken only from this machine's own window: a call on the connections the operator makes whose answer carries a one-time code. `call` is tagged by `call`: `invite` {name, mode} makes a bot connection (`mode` names the bot by id or name) that a program joins with `hide bot join <code>` for ten minutes; `renew` {id} gives made connection `id` a new code and ten minutes; `code` {id} answers the live code again, for the sentence the window copies. hided draws the id and the code, asks the core on a blocking task and answers this window alone with an access_result frame under the same `request_id`; a call it cannot read is answered `access_call_invalid` without asking the core. Cancelling a made connection is the window event access_invite_cancel.
 */
export interface AccessCall {
  request_id: string;
  call: {
    call: "invite" | "renew" | "code";
    name?: string;
    mode?: AccessMode;
    id?: string;
    [k: string]: unknown;
  };
  [k: string]: unknown;
}
/**
 * Payload of an access_result frame: the core's answer to the `access_call` with this `request_id`, its value when it was done ({id, name, mode, code, expires_ms}, `code` wrapped by hided in a copyable `hb1-…` invite), or the code it was refused with (`access_name_taken`, `access_limit`, `access_invite_limit`, `access_invite_gone`, `access_invite_expired`, `access_bot_unknown`, `access_bot_off`, `access_call_invalid`, `access_unavailable`), which the window words.
 */
export interface AccessResult {
  request_id: string;
  ok: boolean;
  value?: {
    id: string;
    name: string;
    mode: AccessMode;
    code: string;
    expires_ms: number;
  };
  code?: string;
}
/**
 * The core publishes bot invites and bot connections only. Older readers still get an empty pending list. A reader of an older core ignores requests and full connections.
 */
export interface AccessSnapshot {
  /**
   * The core's machine, where every bot runs.
   */
  machine: string;
  /**
   * How many bots may connect.
   */
  limit: number;
  /**
   * Empty on current cores. Kept for older screens.
   *
   * @maxItems 0
   */
  pending: AccessPending[];
  /**
   * Connections the operator made that wait for a program to join with their one-time code (`hide bot join`), oldest first, four at most; memory only, so a restart drops them. Never the code, which only an access_result frame carries.
   */
  invites: AccessInvite[];
  /**
   * Joined bot connections in join order.
   */
  connections: AccessConnection[];
}
export interface AccessPending {
  id: string;
  name: string;
  /**
   * A bot connection talks with one bot by id. Readers also accept full from an older core.
   */
  mode:
    | {
        kind: "bot";
        bot: string;
      }
    | {
        kind: "full";
      };
  /**
   * The program that asked, as the kernel named it; null when the system did not say.
   */
  program: string | null;
  requested_ms: number;
}
export interface AccessInvite {
  /**
   * The connection's id once a program joins.
   */
  id: string;
  name: string;
  mode: AccessMode;
  /**
   * When its code was drawn: made, or given a new code.
   */
  created_ms: number;
  /**
   * When its code stops joining, ten minutes after it was made or renewed. Before it the connection holds one of the seats; past it the row stays, holds no seat, and its code joins nothing until the window asks a new one.
   */
  expires_ms: number;
}
export interface AccessConnection {
  id: string;
  name: string;
  mode: AccessMode;
  program: string | null;
  created_ms: number;
  /**
   * Moved at most once a minute.
   */
  last_used_ms: number;
  /**
   * The posts and replies its bot's threads took from it (`글 n개`).
   */
  post_count: number;
  /**
   * Live agents this connection started, which are the operator's work.
   */
  agent_count: number;
  /**
   * Open missions those agents conduct.
   */
  mission_count: number;
}
/**
 * is_start is true only when the opening post is the starting message. A bot author is identified independently of the agent that spoke.
 */
export interface DeskThreadHeadFlags {
  is_start?: true;
  author?: DeskThreadOpener;
}
export interface DeskThreadOrigin {
  conversation: number;
  item: number;
  opened_by: "operator" | "bot" | "automation";
  asked_in: "conversation" | "thread";
}
/**
 * On desk_threads.bots the conversation is its row, on the phone number and rev, with its phone row as row while the frame has room for it. Null until the first message, absent on older hosts. The conversation never enters the post list.
 */
export interface DeskBotConversation {
  number: number;
  rev: number;
  row?: {
    [k: string]: unknown;
  };
  [k: string]: unknown;
}
/**
 * A window reports both visible places together. Null or absent conversation while the room is covered or in the background.
 */
export interface WindowThread {
  thread: number | null;
  conversation?: number | null;
}
/**
 * Payload of access_revoke (a connection `id`, whose next command is refused and whose waiting read ends) and access_invite_cancel (a made connection `id` no program joined yet, whose code then joins nothing), taken only from this machine's own window.
 */
export interface AccessIdPayload {
  id: string;
}
/**
 * The connection that started a row's root, on an agent row (`navigator.agents[].tool`, a device session's agents alike) and a mission (`missions.items[].tool`), absent for work no connection started. Set from the coordination ledger for every connection-started root, and shown, not an owner: every connection's work is the operator's (PRD external-connections D-12).
 */
export interface BotStarter {
  /**
   * The bot's connection id (`accessConnection.id`); a new connection of the same name is another id.
   */
  connection: string;
  /**
   * The name the bot connected with.
   */
  name: string;
}
/**
 * Payload of the `guest_pane_close` client event, taken from a window, this machine's or the screen another machine shows of it, and never sent to the core: the window ends a pane another machine's work runs in on this computer, named by its address here (`guest:<device>:pane:<pane>`), which that window can already type into. The daemon ends it through that machine's node on this computer whether or not the machine is connected and answers that window alone with a guest_pane_close_result frame under the same `request_id`. A page loaded before its machine updated sends `{pane_id}` alone; the daemon still closes that pane and answers it as before, with nothing, or an error frame naming the refusal. PRD device-connect-iroh B10, D-74.
 */
export interface GuestPaneClosePayload {
  request_id: string;
  call: {
    pane_id: string;
  };
}
/**
 * Payload of the `desk_typing` client event (mission-132): the operator started writing in a Hide Bot box (`typing` true) or cleared it or left it (false). `thread` names a thread's reply box; without it the box is bot `bot`'s for a new post, none being the default bot `hide`. The daemon keeps each connection's boxes, at most sixteen, the oldest let go past it, and tells the core every box some connection writes in, the sixteen started last; a connection that closes lets go of its boxes. The core opens each box's seat process ahead of its post while the seats leave one empty seat for a post sent meanwhile and no thread waits for a seat; a send from the box hands that seat to its message, and the box let go by every connection, its thread's profile switched, its bot's pick moved or its bot edited (closed and opened again as it would now), its thread or bot deleted, Hide Bot turned off or a failed open closes it; a thread's model or effort switch reaches that process. A box a message was sent from, or whose open failed, opens nothing again until every connection let it go. The daemon refuses a payload naming both `thread` and `bot`, or one of the wrong type, with its reason.
 */
export interface DeskTypingPayload {
  thread?: number;
  bot?: string;
  typing: boolean;
}
/**
 * The Hide Bot thread a record line came from (`ThreadSource` in `hide-core/src/links/ledger.rs`, PRD bot-thread-analysis D-09, D-10, D-14): the chip that names it in place of a session's (the bot's face and `<bot_name> #<number>`) and where a press goes. A thread is one conversation of the record, `session` `{device_id, agent: "hide-bot", session_id: "<number>"}` whichever agent session its bot ran it in. It rides `link_summaries.projects[].work[].thread`, whose missed lines name their item as `turn_offset`, `issue_work.origins[].thread` and `suggestions` evidence's `thread`, which name it as `item`. A gone thread was deleted or let go: the chip is dimmed and opens nothing.
 */
export interface ThreadSource {
  /**
   * The bot's id, whose face the chip draws.
   */
  bot: string;
  /**
   * The bot's name as the thread's record last read it.
   */
  bot_name: string;
  number: number;
  /**
   * The thread item the line names: the message the turn answered, whose reply follows it.
   */
  item?: number;
  gone?: true;
}
/**
 * A thread in the `@` menu (`desk_mentions.threads[]`, `DeskMentionThread` in `hide-core/src/model/desk.rs`): the menu matches a word typed against `title` and `text`, so a word only its first post has still finds it once Hide AI named it (PRD bot-thread-analysis D-06, B4).
 */
export interface DeskMentionThread {
  number: number;
  bot: string;
  /**
   * The title its row shows (`deskThreadRowLabel.title`).
   */
  title: string;
  /**
   * Its first post as its row holds it (`deskThreadRowLabel.text`).
   */
  text: string;
  /**
   * `DeskThreadState`.
   */
  state: "asking" | "thinking" | "waiting" | "stopped" | "working" | "done";
}
/**
 * One bot's threads, the one that moved last first, at most 50 a page. `place` is `room` (every thread started in Hide, the default), `outside` (those a connection, a program or a terminal wrote) or `all` (the 스레드 tab: every one, the hotkey's conversations among them); the room's lasting conversation stands in `desk_threads.bots[].conversation`, never here, and the hotkey's in `desk_threads.sources`, here only for `all`. `filter` keeps one project's threads or those of none, and `opened` those opened in one way: `room` (by the operator or the bot), `automation`, `outside`, or one `place` outside as `deskOutsidePlace` names it. `ongoing` keeps only the threads in 내 차례, 읽을 것 or 작업 중 (`true`) or only the others (`false`). `find` finds words in a title, a first post, the line under a title or anything written in a thread, in either case, or a number (`#12` finds 12 and 120). `from` is the `next` of the page before. A thread that moves can stand ahead of every `from`, so a list catches up with `since`, the `rev` of a page it read before: only the threads that changed after it. `unread` keeps those of `desk_threads.reads`. `search` names the list that asks and its turn: its next read, or a `threads_stop` of that turn, ends what it still has reading, answered `desk_threads_stopped`. A core that takes this call sends `desk_threads.bots[].listed`.
 */
export interface DeskThreadsRead {
  bot: string;
  place?: "room" | "outside" | "all";
  filter?:
    | null
    | {
        kind: "project";
        id: string;
      }
    | {
        kind: "no_project";
      };
  opened?:
    | null
    | {
        kind: "room" | "automation" | "outside";
      }
    | {
        kind: "place";
        place: "hotkey" | "connection" | "program" | "terminal";
        id?: string;
        name?: string;
      };
  find?: string | null;
  from?: null | DeskThreadSpot;
  since?: number | null;
  unread?: boolean;
  ongoing?: boolean | null;
  search?: DeskThreadsSearch;
}
/**
 * A place in a bot's threads by when each last moved. A read goes on after it; with `part`, a find goes on inside that same thread.
 */
export interface DeskThreadSpot {
  at_unix_ms: number;
  thread: number;
  part?: number;
}
/**
 * One turn of one list on one screen: `list` is a name no other list has, and `turn` grows each time it is asked for something else. Calls are answered side by side, so a later one can come first: a turn that ended or was passed never reads again, and a stop never reaches a later turn. The lists a socket named end with it.
 */
export interface DeskThreadsSearch {
  list: string;
  turn: number;
}
/**
 * The answer to `threads`. `rows` are `desk_threads` rows (`DeskThreadRow`). A find reads a bounded part of the record at a time, so a page can hold few rows or none and still name a `next`, the place to go on from; null once every thread was read. `rev` is how far the threads had changed when this was answered, counted anew by each core that starts, `unreadable` the threads a find could not read whole and found nothing in, so the words may still be there, and `total` how many threads the read takes, its words aside, absent for a find.
 */
export interface DeskThreadsPage {
  rows: DeskThreadRowLabel[];
  hits: DeskThreadHit[];
  next: null | DeskThreadSpot;
  rev: number;
  unreadable: number[];
  total?: number;
}
/**
 * The fields of a `desk_threads` row (`DeskThreadRow` in `hide-core/src/model/desk.rs`) that name the thread and say what its turn does now (PRD bot-thread-analysis D-05 to D-07); the row's other fields are outside this contract. The phone's row (`PhoneThreadRow`) carries the same `title` and `working_line`.
 */
export interface DeskThreadRowLabel {
  number: number;
  /**
   * Hide AI's short title, the goal of its conversation as a session's title is, renamed when its flow changes; its first post's first line (at most 120 characters) before Hide AI named it, while Hide AI is off, and for an automation's thread, which its name and day title.
   */
  title: string;
  /**
   * Its first post, cut at 400 bytes, chips read as their names: the title's hover shows it and the searches match it.
   */
  text: string;
  text_cut: boolean;
  source?: DeskThreadPlace;
  origin?: DeskThreadOrigin;
  /**
   * Hide AI's line for the turn its bot runs now, its turn start's as a session's working line is; absent before that line came, once the turn ended, and with Hide AI off.
   */
  working_line?: string;
  [k: string]: unknown;
}
/**
 * Where the words of a find stand in a thread when that is neither its title nor its number: the message to open it at (absent for a first post from before its item was kept) and the line as it was written, cut around the words.
 */
export interface DeskThreadHit {
  thread: number;
  item?: number;
  text: string;
}
/**
 * One place a bot's talk from outside came from (`desk_threads.bots[].outside`, the hotkey first, then the one that moved last first, at most 32 with `outside_more` counting the rest, the quietest, never a connection that stands; their threads are still read by `threads`): `id` is a connection's, the one its threads' `opener` names, and `name` a connection's or a program's. A connection that was cut stays while it has a thread. `last_words` is its newest thread's title.
 */
export interface DeskOutsidePlace {
  place: DeskThreadPlace;
  id?: string;
  name?: string;
  threads: number;
  last_at_unix_ms: number;
  /**
   * The title of the newest thread that came from this place, which 개요's row shows under its name (mission-168, frame 17); absent from a core before it.
   */
  last_words?: string;
}
/**
 * Payload of a `voice_start` event: the session id the window chose, which every later frame of this session names, and the language spoken, an ISO 639-1 code such as `ko` or `en`, or null to have each phrase's language detected.
 */
export interface VoiceStart {
  session: string;
  language?: string | null;
}
/**
 * Payload of a `voice_stop` or `voice_cancel` event: the session it ends. One naming a session this connection does not hold is answered with voice_error `unknown_session`, except the session that just ended, whose late stop or cancel changes nothing. A window may start a new session under an id it used before; the daemon tells the two apart itself, and nothing of the earlier one reaches the later.
 */
export interface VoiceSession {
  session: string;
}
/**
 * Header of a binary audio frame of a session (see voice). Audio for the session that just ended, sent before the window read its voice_final, is dropped.
 */
export interface VoiceAudioHeader {
  type: "voice_audio";
  session: string;
}
/**
 * Payload of a voice_model frame: where the speech model stands on this machine. `missing` until it is downloaded, `downloading` with `percent` while it is fetched, `ready` once its file is whole and its SHA-256 matched, `loading` while a warm-up or session loads the model into memory (after the daemon started or after 45 idle minutes; a session started meanwhile takes its audio all the while and joins the load), then `ready` again, `failed` with `reason` when a download stopped: `network` (nothing arrived, or the server refused; what arrived is kept and the next download resumes from it), `checksum` (the file was not the pinned model; it was removed), `disk` (the file could not be written). `size_bytes` is the model's whole size.
 */
export interface VoiceModel {
  state: "missing" | "downloading" | "ready" | "loading" | "failed";
  percent: number | null;
  reason: "network" | "checksum" | "disk" | null;
  size_bytes: number;
}
/**
 * Payload of a voice_phrase frame: one phrase's text, `index` counting the session's phrases from 0. A pause with no words in it sends nothing. `start_ms` and `end_ms` are its audio's span, in milliseconds of the session's audio from the first sample the session took (from 300 ms before its first sound to 200 ms after its last): when it was said, however late the engine writes it down, which talk mode's echo test judges by. A daemon from before them sends neither, and its phrase is taken as said when it arrives.
 */
export interface VoicePhrase {
  session: string;
  index: number;
  text: string;
  start_ms?: number;
  end_ms?: number;
}
/**
 * Payload of a voice_utterance_end frame: the person stopped talking for a while after speech, so a window in talk mode may send what it has. The session goes on listening.
 */
export interface VoiceUtteranceEnd {
  session: string;
}
/**
 * Payload of a voice_final frame, the last of a session that ended by `voice_stop` or at the two-minute cap: every phrase's text joined with a space, empty when nothing was said, and `capped` true when the cap ended it.
 */
export interface VoiceFinal {
  session: string;
  text: string;
  capped: boolean;
}
/**
 * Payload of a voice_error frame: why a voice event failed, none of it about the microphone, which is the window's. `busy` refuses a start while another session runs on this machine, or while this connection's own waits for its final; `model_missing` a start before the model is ready; `model_failed` a model that could not be loaded; `cpu_unsupported` a processor without the instructions the speech engine needs (AVX2, FMA and F16C on x86-64); `invalid_request` a payload or audio frame this contract does not allow; `unknown_session` a stop, cancel or audio frame naming no session of this connection; `transcribe_failed` a phrase the engine could not transcribe, or an engine that ended on a failure, which ends the session; `audio_stalled` a session that got no audio for 15 seconds, which it ends. `session` is null for an event that names none.
 */
export interface VoiceError {
  session: string | null;
  reason:
    | "busy"
    | "model_missing"
    | "model_failed"
    | "cpu_unsupported"
    | "invalid_request"
    | "unknown_session"
    | "transcribe_failed"
    | "audio_stalled";
}
