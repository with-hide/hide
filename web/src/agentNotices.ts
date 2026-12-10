// Notifications in the desktop app (PRD first-run-onboarding D-09 to D-11,
// B31-B39; mission-126). hided's one notifier rings each line that enters 내
// 차례 once, and sends this window an `agent_notice` frame while it asks for
// them; this window words each one in the interface language and hands it to
// the desktop host, which drops it while a Hide window has the keyboard. A
// line is a root agent's or one no agent row carries (a mission's, a Hide
// Bot question's, an automation's); several that entered together are one
// notice, "내 차례 N건 · <first> 외 N-1건". A click opens what the line opens
// as pressing its row does, and a batch opens 내 차례; a line that left 내
// 차례 takes its notification back. A notice a machine this computer may
// open handed over, because someone is here and no one is there (PRD
// device-connect-iroh D-60), is worded the same way and a click opens that
// agent on that machine's screen with its pane chosen, or selects that
// machine's tile in a window that draws no screen of it; the notice that a
// phone was paired with such a machine selects that tile (D-70). The app
// icon counts 내 차례 while its switch is on.

import { useEffect } from "react";
import type { TFunction } from "i18next";
import type { Actions } from "./actions";
import { statusText } from "./agentStatus";
import { askSubjectLead, askSubjectNotice } from "./askSubject";
import { connectionWords } from "./externalTools";
import { AGENT_NOTICE_PREFIX } from "./firstRun";
import type { AgentNotice } from "./generated/hided-ws";
import { hostBridge } from "./host";
import { useInterfaceTranslation } from "./i18n/client";
import { OWN_LINE_KINDS, type OwnLine } from "./remoteView";
import type { SnapshotRest } from "./snapshot";
import { agentsByPane, allAgents as allPaneAgents } from "./paneAgents";
import { useShellStore } from "./store";

/** How hided tags a line no agent row carries, or a batch: `hide:<kind>|<id>` (`hide_core::agent_state::push`). */
const OWN_TAG_PREFIX = "hide:";

/** What the tag of a line no agent row carries names, or null for an agent's or a kind this build does not know. */
export function ownNoticeTarget(tag: string): OwnLine | null {
  if (!tag.startsWith(OWN_TAG_PREFIX)) return null;
  const bar = tag.indexOf("|");
  if (bar < 0) return null;
  const kind = OWN_LINE_KINDS.find((known) => known === tag.slice(OWN_TAG_PREFIX.length, bar));
  return kind ? { kind, id: tag.slice(bar + 1) } : null;
}

/**
 * Opens what a line no agent row carries opens, on this window's own screen:
 * several at once open 내 차례, a mission or an automation its page, a Hide
 * Bot question its thread to reply in, a connection request Settings ›
 * 외부 연결. The same for this machine's notice and
 * for one another computer's screen is handed (`RemoteWork` `open`).
 */
export function openOwnLine(actions: Pick<Actions, "showScreen" | "setSidebarProject" | "openMission" | "openAutomation" | "openDeskThread" | "openConnectionRequest">, line: OwnLine): void {
  if (line.kind === "list") actions.showScreen(null, () => actions.setSidebarProject(null, "tasks"));
  else if (line.kind === "mission") actions.showScreen(null, () => actions.openMission(line.id));
  else if (line.kind === "automation") actions.showScreen(null, () => actions.openAutomation(line.id, null));
  else if (line.kind === "connection") actions.showScreen(null, () => actions.openConnectionRequest(line.id));
  else {
    const thread = deskThread(line.id);
    if (thread !== null) actions.showScreen(null, () => actions.openDeskThread(thread, undefined, { reply: true }));
  }
}

/** The Hide Bot thread a question's ask id (`desk:<thread>:<item>`) is in. */
function deskThread(askId: string): number | null {
  const thread = Number(askId.split(":")[1]);
  return Number.isInteger(thread) ? thread : null;
}

type Notice = AgentNotice["notices"][number];

/**
 * A notice's title and body in the interface language: a batch says how many
 * lines it stands for and its first; a line says its row's own word, the
 * sentence the core chose and its project.
 */
export function noticeWords(t: TFunction<"translation">, notice: Notice): { title: string; body: string } {
  const count = notice.count ?? 1;
  if (notice.kind === "list") {
    return {
      title: t("firstRun.notice.batchTitle", { count }),
      body: t("firstRun.notice.batchBody", { first: notice.title, rest: count - 1 }),
    };
  }
  // A connection request says what its in-window notice says (PRD external-connections B22).
  if (notice.kind === "connection") {
    const words = connectionWords(t, { name: notice.title, bot: notice.detail });
    return { title: words.arrived, body: words.line };
  }
  // The row's own word leads, as on its line (status-marks B23); the line's kind or the section name only when the core sent none.
  // A View to look at says the eye's word with the View as its sentence (status-model.md, A View to look at).
  const code = notice.status_code;
  const kindWord = lineKindWord(t, notice.kind);
  const word = askSubjectLead(t, notice.subject) ?? (code === "look" ? t("agents.mark.look") : code ? statusText(t, code) : (kindWord ?? t("firstRun.notice.needsYou")));
  const detail = notice.subject ? askSubjectNotice(t, notice.subject) : notice.detail;
  const state = notice.kind === "bot" && detail ? detail : detail ? `${word} · ${detail}` : word;
  const body = notice.place ? t("firstRun.notice.body", { state, project: notice.place }) : state;
  return { title: notice.title, body };
}

/** A mission's, a Hide Bot's or an automation's line named by its kind alone, when nothing else says why it stands; null for any other kind. */
export function lineKindWord(t: TFunction<"translation">, kind: string | null | undefined): string | null {
  return kind === "mission" ? t("kind.mission") : kind === "bot" ? t("desk.name") : kind === "automation" ? t("automationScreen.title") : null;
}

/** How hided tags a notice another machine handed over: `peer:<connection id>|<that machine's tag>`. */
const PEER_TAG_PREFIX = "peer:";

/**
 * What a handed-over notice's tag names, the prefix taken off: the
 * connection it came by and, for an agent's notice, whose tag is
 * `<device id>|<pane id>` there, the pane that machine's core knows the agent
 * by; a new phone of that machine (`phone|<name>`) names no pane. The click
 * carries the tag alone, so the word `phone` tells the two apart: a device
 * that runs an agent is named by its machine id, and only an SSH device not
 * yet connected, which runs none, goes by an id its alias makes
 * (docs/ARCHITECTURE.md, A machine has one id); a line no agent row carries
 * (`hide:<kind>|<id>`) names no pane but the line it opens there.
 */
export function peerNoticePane(tag: string): { key: string; pane: string | null; line: OwnLine | null } {
  const bar = tag.indexOf("|");
  if (bar < 0) return { key: tag, pane: null, line: null };
  const theirs = tag.slice(bar + 1);
  const line = ownNoticeTarget(theirs);
  const at = theirs.indexOf("|");
  const pane = at < 0 || theirs.startsWith("phone|") || theirs.startsWith(OWN_TAG_PREFIX) ? "" : theirs.slice(at + 1);
  return { key: tag.slice(0, bar), pane: pane || null, line };
}

type Listener = (notice: AgentNotice) => void;
const listeners = new Set<Listener>();

/** One `agent_notice` frame from hided; nothing listening is no notification, which is the answer. */
export function receiveAgentNotice(payload: AgentNotice): void {
  const state = payload.peer_notice_state;
  if (state) hostBridge()?.reconcilePeerNotices?.(state.peer, state.kept);
  for (const listener of listeners) listener(payload);
}

/** What the host may show at most (desktop `NOTIFY_LIMITS`); longer text is cut here, since the host refuses it. */
const TITLE_LIMIT = 120;
const BODY_LIMIT = 400;

function cut(text: string, limit: number): string {
  return text.length <= limit ? text : `${text.slice(0, limit - 1)}…`;
}

/**
 * What the app icon counts: 내 차례 alone, the core's one count of every
 * device's 내 차례 lines (`needs_you_lines` on the navigator's scope: the
 * root agents that are Needs You and the missions, automations and Hide Bot
 * threads that are their own Needs You item), passed on unchanged while the
 * notifications are on, so the icon says the number 내 차례 says (operator
 * decisions 2026-11-23, 2026-12-03).
 */
export function notificationBadgeCount(rest: SnapshotRest | null): number {
  if (rest?.ui_state?.desktop_notifications !== true) return 0;
  return rest.navigator?.agent_scope?.needs_you_lines ?? 0;
}

/**
 * Shows the notices of 내 차례 through the desktop host while the switch is
 * on, and a new phone of a machine this computer may open whether it is or
 * not; opens what a click names, and keeps the app icon count.
 */
export function useAgentNotifications(actions: Actions) {
  const { t } = useInterfaceTranslation();
  const bridge = hostBridge();
  const live = useShellStore((s) => s.connection === "live");
  const enabled = useShellStore((s) => s.rest?.ui_state?.desktop_notifications === true);
  const wanted = bridge !== null && live && enabled;
  // Null until the page is live: the first count is also the host's sign that a click can be opened here.
  const badge = useShellStore((s) => (s.connection !== "live" ? null : notificationBadgeCount(s.rest)));
  useEffect(() => {
    if (!live) return;
    return bridge?.onComputerUse?.((inUse) => actions.reportComputerUse(inUse));
  }, [bridge, live, actions]);
  useEffect(() => {
    if (bridge && badge !== null) bridge.reportBadge(badge);
  }, [bridge, badge]);
  // A reconnect is a new connection whose demand starts empty, so it is said again each time the page is live.
  useEffect(() => {
    if (!wanted) return;
    actions.wantAgentNotices(true);
    return () => actions.wantAgentNotices(false);
  }, [actions, wanted]);
  // hided sends every desktop window its frames; the window listens while it is live, since a new phone shows with the switch
  // off (D-70); the notices of 내 차례 show only while it is on.
  useEffect(() => {
    if (!bridge || !live) return;
    const listener: Listener = ({ notices, clear, phones }) => {
      if (clear.length > 0) bridge.withdrawNotifications(clear.map((tag) => `${AGENT_NOTICE_PREFIX}${tag}`));
      // A phone paired with a machine this computer may open shows whichever switch is on (D-70): it is how the operator sees a pairing they did not make.
      for (const paired of phones ?? []) {
        const machine = useShellStore.getState().rest?.navigator?.peers?.find((peer) => peer.key === paired.peer)?.name;
        const body = machine ? `${machine} · ${paired.phone}` : paired.phone;
        bridge.notify(`${AGENT_NOTICE_PREFIX}${paired.tag}`, t("mobile.notice.phonePaired"), cut(body, BODY_LIMIT), { unlessFocused: false });
      }
      if (!enabled) return;
      for (const notice of notices) {
        // An older machine's finished turn is never a notice here.
        if (notice.state !== "needs_you") continue;
        const { title, body } = noticeWords(t, notice);
        bridge.notify(`${AGENT_NOTICE_PREFIX}${notice.tag}`, cut(title, TITLE_LIMIT), cut(body, BODY_LIMIT), { unlessFocused: true });
      }
    };
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  }, [bridge, live, enabled, t]);
  useEffect(() => {
    if (!bridge) return undefined;
    return bridge.onNotificationOpen((id) => {
      if (!id.startsWith(AGENT_NOTICE_PREFIX)) return;
      const tag = id.slice(AGENT_NOTICE_PREFIX.length);
      // A line no agent row carries opens what its row in 내 차례 opens; several at once open 내 차례.
      const own = ownNoticeTarget(tag);
      if (own) return openOwnLine(actions, own);
      // Another machine's agent opens on that machine's screen with its pane chosen, as pressing its row does (D-50, D-78),
      // and its mission, automation, Hide Bot question or several lines at once open there as its own click opens them;
      // a new phone of it, or a window that cannot draw its screen, selects its tile.
      if (tag.startsWith(PEER_TAG_PREFIX)) {
        const handed = peerNoticePane(tag.slice(PEER_TAG_PREFIX.length));
        const machine = useShellStore.getState().rest?.navigator?.peers?.find((peer) => peer.key === handed.key);
        if (!machine) return;
        if (handed.pane) actions.openComputerAgent(machine.device_id, handed.pane);
        else if (handed.line) actions.openComputerLine(machine.device_id, handed.line);
        else actions.focusDevice(machine.device_id);
        return;
      }
      // The tag is `<device id>|<pane id>`; the pane id names the agent wherever it runs.
      const paneId = tag.slice(tag.indexOf("|") + 1);
      if (!paneId) return;
      // A 볼 것 notice names the View, so it opens that View as the row's chip does; every other notice goes to the agent
      // (operator decision 2026-11-23). A row's notice is its newest, so the row's mark now says which one was clicked.
      // It is this machine's work, so a window on another computer's screen shows its own again, told after the open.
      const state = useShellStore.getState();
      const agent = agentsByPane(allPaneAgents(state.agents, state.rest?.status?.remote)).get(paneId);
      actions.showScreen(null, () => {
        if (agent?.mark === "look" && agent.look) actions.openLook(paneId, agent.look);
        else actions.openListedAgent(paneId);
      });
    });
  }, [bridge, actions]);
}
