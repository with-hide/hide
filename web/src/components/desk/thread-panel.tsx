import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { agentAdapter, agentShortName, builtinAgentAdapter, startAdapter } from "../../agentAdapters";
import { catalogFor, type ProviderKind } from "../../agentPicker";
import { startCatalog } from "../../agentProfiles";
import type { Actions } from "../../actions";
import { refusalText, submitThreadInput, submitThreadLeftover } from "../../attachments";
import { signedOutOnCore } from "../../hideAi";
import type { DeskJob, DeskMention } from "../../desk";
import { rowBotFace } from "../../deskBots";
import { threadRow } from "../../deskThreads";
import { useInterfaceTranslation } from "../../i18n/client";
import type { MessageKey } from "../../i18n/catalogs";
import { allAgents } from "../../paneAgents";
import { fileWords, keepSent, mentionAt, pickCommand, pickWords, sessionTrayKey, useComposerTray } from "../../deskComposer";
import { sessionBarSlots, sessionMentions, sessionWords, switchCommand, useMentionFiles } from "../../sessionInput";
import { checkoutOfPane, localDeviceId, type DeskAgentId, type SessionThreadSection, type SleepingSession } from "../../snapshot";
import { threadRowReference } from "../../agentReference";
import { conversationSleep } from "../../sleep";
import { SleepCard } from "../sleep-card";
import { SignInCommand } from "../../settings/SignInCommand";
import { useSessionThread } from "../../sessionThread";
import { sessionAnswers } from "../../deskQuote";
import { AnswerBand } from "./post-menu";
import { answerInSession, sessionDraft, visitSessionTerminal } from "../../sessionDrafts";
import { remoteTargetOfPane } from "../../remote";
import "../../sessionDraftSends";
import { useShellStore } from "../../store";
import { useUiStore } from "../../ui";
import { threadFound, threadInputHeld, threadScreen } from "../../threadView";
import type { ReactNode } from "react";
import type { AskLine } from "../open-asks";
import type { TrayViews } from "./output-shelf";
import { useComposerMenus } from "./composer-menus";
import { SessionAgentBar } from "./desk-composer";
import { FileDropZone } from "./file-drop";
import { LeftoverStrip } from "./leftover-strip";
import { QueueGroup } from "./queue-group";
import { SessionThreadAsk } from "./session-ask";
import { ThreadView, type ThreadPartActions } from "./thread-view";
import type { SessionBots } from "../conversation/writers";

import { Button } from "../ui/button";
import { Hint } from "../ui/tooltip";

const NO_CHOICE: SessionThreadSection["choice"] = {};

/** The refusals a thread's input words itself; any other is an attachment's, worded as a terminal attachment's is. */
// Refusals the strip over the box says itself, words left in the terminal's input: no notice repeats them.
const STRIP_REASONS = new Set(["terminal_holds", "terminal_empty"]);
const INPUT_WORDS = new Set(["pane_changed", "pane_gone", "closed", "asleep", "uncertain", "unavailable", "device_unreachable", "too_long", "control_characters", "attachment_failed", "input_refused", "switch_unsupported", "needs_model", "invalid_model", "invalid_effort", "invalid_request", "agent_asking", "agent_busy", "draft", "agent_not_working", "interrupt_unsupported", "composer_unreadable", "composer_unconfirmed"]);

/**
 * A session's conversation on screen, connected to the core (PRD desk-2-ui
 * D-01, D-20, B2, B15, B30): it opens the session thread of the pane while
 * it is shown and closes it after, draws the record as the core reads it
 * on, reads the page before when the conversation is scrolled to its top,
 * and types the input box's words and files into that pane. The box has
 * Desk's `/` and `@` menus and, under it, the session's model and effort
 * with its agent fixed (mission-106). While the session sleeps the
 * conversation stays readable, dimmed, with the sleep card in its middle
 * and no box (`conversationSleep`, `SleepCard`). Its head (with the outputs
 * shelf under it), the agent's choice card, the questions Hide found and
 * what stands in an ended session's box's place are the caller's.
 */
export function ThreadPanel({ paneConversation = false, job, paneId = job?.pane_id ?? null, actions, handedBy = null, focused = false, answer = false, onAnswered, head = null, asks, onAsk, views, foot = null, asleep = null, onSessionWake, onTerminal, ...parts }: {
  /** The session's card; a session that is no job of Desk's opens before its card arrives, by its pane (D-87). */
  job: DeskJob | null;
  paneConversation?: boolean;
  /** The pane whose thread this is; its card's when not given. */
  paneId?: string | null;
  actions: Pick<Actions, "openThread" | "openDeskThread" | "closeThread" | "readOlderThread" | "readNewerThread" | "readLatestThread" | "switchThread" | "observeCatalog" | "requestFileIndex" | "deskCommandsCheck" | "inputQueue" | "interruptThread" | "wakeAgent" | "wakeSleepingSession" | "askPane" | "answerPane" | "deskTerminal" | "copyText">;
  /** What names the bot whose thread handed the session its task (`handingCard`): that bot writes the record's first message. */
  handedBy?: Pick<DeskJob, "bot"> | null;
  focused?: boolean;
  /** A press asks for this session's input box and no box has taken it yet (`답하기`, B29, or opening the conversation over its pane): the box takes the keyboard. */
  answer?: boolean;
  /** The box took the keyboard for that press, which is spent. */
  onAnswered?: () => void;
  /** The panel's head, drawn once the card is here. */
  head?: ReactNode;
  asks?: readonly AskLine[];
  /** 무시하기 and 되돌리기 on one of `asks`, for the session they wait in; without it a question has no `×`. */
  onAsk?: (id: string, status: "open" | "dismissed") => void;
  /** The Views to look at the tray over the box lists (`ThreadAsks`' `views`): the ones the panel's head chip lists, null with none. */
  views: TrayViews | null;
  foot?: ReactNode;
  /** The sleeping session this one is while its sleep closed its pane (Grok, Pi, omp), which wakes in a new pane; read only while the pane has no agent row. */
  asleep?: SleepingSession | null;
  /** Its wake was asked for, so the caller can follow the new pane. */
  onSessionWake?: () => void;
  /** The session's terminal; none for a session whose pane is gone. */
  onTerminal?: () => void;
} & ThreadPartActions) {
  const { t } = useInterfaceTranslation();
  const { thread, history, taken, reclaim } = useSessionThread(actions, paneId, paneConversation);
  const toTerminal = onTerminal ? () => {
    if (paneId) useUiStore.setState((s) => ({ sessionDrafts: visitSessionTerminal(s.sessionDrafts, paneId) }));
    onTerminal();
  } : undefined;
  const plans = useShellStore((s) => s.rest?.plans);
  const missions = useShellStore((s) => s.rest?.missions);
  const notices = useShellStore((s) => s.rest?.navigator?.notices);
  const rows = useShellStore((s) => allAgents(s.agents, s.rest?.status?.remote));
  const screen = useMemo(() => threadScreen(thread, history, { plans, missions, notices }, rows), [thread, history, plans, missions, notices, rows]);
  // The message a find over the record shows now, once the page it is on is held (`session_thread_find`).
  const threadFind = useShellStore((s) => s.sessionThreadFind);
  const found = useMemo(() => threadFound(thread, history, screen.lines, threadFind), [thread, history, screen.lines, threadFind]);
  // The bots its input came from: the one whose thread handed it its task, only while the window holds the record's
  // start (its newest page or a page a find opened begins later, with the operator's words), and the one of the thread
  // a letter came from, its card's thread or one the room lists.
  const desk = useShellStore((s) => s.desk);
  const deskThreads = useShellStore((s) => s.deskThreads);
  const atStart = thread?.has_older === false;
  const bots = useMemo<SessionBots>(() => ({
    handed: handedBy && atStart ? rowBotFace(handedBy, desk) : null,
    ofThread: (number) => {
      const row = job?.thread === number ? job : threadRow(number, deskThreads);
      return row ? rowBotFace(row, desk) : null;
    },
  }), [handedBy, atStart, job, desk, deskThreads]);

  // The words are the pane's draft, kept while another session is open or Desk is left, and cleared once sent.
  // An edit that would make the words longer past one send is not taken, and the line says so; the words stay.
  const text = useUiStore((s) => (paneId ? sessionDraft(s.sessionDrafts, paneId) : ""));
  const setText = (value: string) => {
    if (!paneId) return;
    const device = remoteTargetOfPane(useShellStore.getState().rest, paneId);
    if (!useUiStore.getState().setSessionDraft(paneId, device, value)) setNotice(words("too_long"));
  };
  // The question of the tray the box's next message answers (`답하기`), kept with the pane's words.
  const answers = useUiStore((s) => (paneId ? s.sessionDrafts.find((draft) => draft.pane === paneId)?.answers : undefined) ?? null);
  const answerQuestion = (question: AskLine | null) => {
    if (!paneId) return;
    const device = remoteTargetOfPane(useShellStore.getState().rest, paneId);
    useUiStore.setState((s) => ({ sessionDrafts: answerInSession(s.sessionDrafts, paneId, device, question ? { id: question.id, text: question.text } : null) }));
    box.current?.focus();
  };
  const [caret, setCaret] = useState(0);
  const box = useRef<HTMLTextAreaElement>(null);
  // The files are the pane's too, kept as the words are (`keptTrays`): they stay while the operator is at the terminal
  // or another session, and a send's answer takes them out wherever the panel is (`sessionDraftSends.ts`).
  const tray = useComposerTray(paneId ? sessionTrayKey(paneId) : null, paneId ? remoteTargetOfPane(useShellStore.getState().rest, paneId) : null);
  // The request a send is waiting on, while this panel stands; its words and files wait beside the pane's draft
  // (`sessionDraftSends.ts`), so a send still unanswered when the panel closed holds the next one too.
  const [sent, setSent] = useState<{ request: string } | null>(null);
  const pending = useRef<typeof sent>(null);
  const holdSent = (next: typeof sent) => { pending.current = next; setSent(next); };
  const waiting = useUiStore((s) => (paneId ? s.sessionDrafts.some((draft) => draft.pane === paneId && draft.sending) : false));
  const uncertain = useUiStore((s) => (paneId ? s.sessionDrafts.some((draft) => draft.pane === paneId && draft.uncertain) : false));
  const [notice, setNotice] = useState<string | null>(null);
  const words = (reason: string) => (INPUT_WORDS.has(reason) ? t(`desk.thread.input.${reason}` as MessageKey) : refusalText(reason, t));

  // A send takes the words out of the box at once, and `sessionDraftSends.ts` gives them back on a refusal or lets
  // them go once the pane took them, whether this panel still stands or not, as the files it carried do; here only
  // the line follows its direct completion. Subscribe to every frame: React may batch two answers into one
  // render, and another request's last result must never hide this request's result.
  useEffect(() => useShellStore.subscribe((state, previous) => {
    const input = state.threadInputResult;
    const refusal = state.composerRefusal;
    const current = pending.current;
    if (!current) return;
    if (input && input !== previous.threadInputResult && input.request_id === current.request && input.state !== "sending") {
      pending.current = null;
      setSent(null);
      setNotice(input.state === "refused" && input.reason && !STRIP_REASONS.has(input.reason) ? words(input.reason) : null);
    } else if (refusal && refusal !== previous.composerRefusal && refusal.request_id === current.request) {
      pending.current = null;
      setSent(null);
      setNotice(words(refusal.reason));
    }
  }), [t]);
  useEffect(() => {
    if (uncertain) { holdSent(null); setNotice(words("uncertain")); }
  }, [uncertain]);

  const held = taken ? "closed" : threadInputHeld(thread);
  const canSend = () => {
    if (useShellStore.getState().connection === "live") return true;
    setNotice(words("forward_failed"));
    return false;
  };
  const send = () => {
    const files = tray.outgoing();
    if (!thread?.pane_id || !paneId || held !== null || sent || waiting || uncertain || !files) return;
    if (!canSend()) return;
    const request = submitThreadInput(thread.generation, thread.pane_id, answers ? sessionAnswers([{ question: answers.text, words: text }], t("desk.asks.answered")) : text, files.map(({ name, bytes }) => ({ name, bytes })));
    if (request && typeof request === "object") {
      setNotice(words(request.refused));
    } else if (request) {
      // The bubble the record will show names these files by their stages, here and on a device.
      files.forEach((file, index) => keepSent(`${request}-${index}`, file.name, file.image));
      holdSent({ request });
      useUiStore.getState().sendSessionDraft(paneId, remoteTargetOfPane(useShellStore.getState().rest, paneId), request, text, false, files.map((file) => file.id));
      setNotice(null);
    } else {
      setNotice(words("forward_failed"));
    }
  };
  // The `/` and `@` menus Desk's composer has: the session's agent's own commands, and the session's project's
  // files above Desk's sessions. A pick is written as the agent reads it in its terminal.
  const row = rows.find((one) => one.pane_id === paneId);
  // The rows by pane, which the tray over the box names the session's children from.
  const childRows = useMemo(() => new Map(rows.map((one) => [one.pane_id, one])), [rows]);
  // Asleep: the conversation stays to read, dimmed, and the card in its middle wakes it; nothing is typed into it.
  const sleep = paneId ? conversationSleep(paneId, { row: row ?? null, job, session: asleep }, actions, onSessionWake) : null;
  // What the agent does is its sidebar row's, beside Desk and over its pane alike, whatever its card says of its place
  // (moved out of Desk's group, or no card of Desk's at all). The working line, ■ and Escape follow the agent's turn, the
  // one the core stops it by (`turn.phase`): a turn that rests waiting on a background task, its children or a reply is
  // not at work. A core that predates the turn sends none, and its row's own working value stands.
  const asking = row?.state.asking === true;
  const working = (row?.turn ? row.turn.phase === "working" : row?.state.working === true) && !asking;
  // The line counts from the turn's one start, the core's answer for a turn it did not see begin too; an older core's
  // row time stands in for it.
  const workingSince = (row?.turn ? row.turn.started_at_unix_ms : row?.last_prompt_at_unix_ms) ?? null;
  // The agent's own question, read from its screen and answered in place, stands while its row asks.
  const ask = asking && row && paneId && !sleep && !foot ? (
    <SessionThreadAsk paneId={paneId} deviceId={row.device_id} job={job} row={row} actions={actions} onTerminal={toTerminal} onWrite={() => box.current?.focus()} />
  ) : null;
  const kind = row?.agent_kind ?? null;
  const adapter = kind ? agentAdapter(kind) : undefined;
  // An agent of its own that a definition file starts (`startedCopies`): it speaks its base's adapter under its own name and model list.
  const copy = kind && startAdapter(kind) && !builtinAgentAdapter(kind) ? kind : null;
  const agentName = kind ? agentShortName(kind) : "";
  const commandSection = useShellStore((s) => s.deskCommands);
  const deskMentions = useShellStore((s) => s.deskMentions);
  const rest = useShellStore((s) => s.rest);
  const named = useMemo(() => sessionMentions(deskMentions, rest, paneId), [deskMentions, rest, paneId]);
  const checkout = paneId ? checkoutOfPane(rest, paneId) : null;
  const place = useMemo(() => (checkout ? { device: checkout.device, root: checkout.checkout.path } : null), [checkout?.device, checkout?.checkout.path]);
  const here = localDeviceId(rest);
  // A thread picked from the `@` goes in as its reference, as the pane head's `@` types it (mission-132).
  const threadWords = (mention: DeskMention) => {
    const number = Number(mention.id);
    return threadRowReference(deskMentions?.threads?.find((one) => one.number === number) ?? { number, title: mention.name }, desk, here);
  };
  const at = mentionAt(text, caret);
  const files = useMentionFiles(actions.requestFileIndex, place, at?.query ?? null);
  // A pick's words land on the next render, and the caret is placed after them in that render's layout pass.
  const placed = useRef<number | null>(null);
  useLayoutEffect(() => {
    const at = placed.current;
    if (at === null) return;
    placed.current = null;
    // A text box scrolls to its caret when it takes the keyboard, not when a caret is set from code, so it takes it anew.
    box.current?.blur();
    box.current?.setSelectionRange(at, at);
    box.current?.focus();
  }, [text]);
  const write = (next: { text: string; caret: number }) => {
    placed.current = next.caret;
    setText(next.text);
    setCaret(next.caret);
  };
  const menus = useComposerMenus({
    text,
    caret,
    commands: adapter ? { agent: agentName, list: commandSection?.lists[adapter.agent_cli as DeskAgentId] ?? null, unread: commandSection?.unread[adapter.agent_cli as DeskAgentId] ?? null } : null,
    // Only an agent Desk reads lists for: one the section names, with its list or why it has none.
    onCommandsOpen: adapter && commandSection && (adapter.agent_cli in commandSection.lists || adapter.agent_cli in commandSection.unread) ? () => actions.deskCommandsCheck(adapter.agent_cli as DeskAgentId) : undefined,
    mentions: named,
    projects: false,
    // This machine's Hide Bot threads, which `sessionMentions` keeps for a pane of this machine alone.
    threads: "all",
    files,
    onCommand: (slash, command) => {
      const next = pickCommand({ text, mentions: [] }, slash, command);
      write({ text: next.draft.text, caret: next.caret });
    },
    onMention: (place, mention) => write(pickWords(text, place, mention.kind === "thread" ? threadWords(mention) : sessionWords(mention))),
    onFile: (place, file) => write(pickWords(text, place, fileWords(file))),
  });

  // The model and effort under the box, the agent fixed: a change types the agent's own line into the session.
  const ai = useShellStore((s) => s.rest?.status?.background_ai);
  const startable = adapter?.can_start === true;
  useEffect(() => (startable ? actions.observeCatalog() : undefined), [actions, startable]);
  const catalog = copy ? startCatalog(rest, copy, { deviceId: row?.device_id ?? here, workspaceId: "" }) : adapter && startable ? catalogFor(ai, adapter.agent_cli as ProviderKind) : null;
  const choice = thread?.choice ?? NO_CHOICE;
  const slots = adapter ? sessionBarSlots(kind ?? adapter.agent_cli, choice, catalog, copy === null && signedOutOnCore(ai, adapter.id), t) : null;
  const change = (to: { model: string } | { effort: string }) => {
    if (!thread?.pane_id || !paneId || held !== null || sent || waiting || uncertain || ask !== null) return;
    if (!canSend()) return;
    const request = actions.switchThread(thread.generation, thread.pane_id, to);
    if (request) {
      holdSent({ request });
      useUiStore.getState().sendSessionDraft(paneId, remoteTargetOfPane(useShellStore.getState().rest, paneId), request, "", true);
      setNotice(null);
    } else {
      setNotice(words("forward_failed"));
    }
  };
  // While the agent works, ■ types the keys its `[interrupt]` names and pauses its waiting line; ↵ keeps adding to the
  // line (PRD desk-queue B10-B12). A line's `보내기` waits until it rests and asks nothing (B16).
  const stop = () => {
    if (!thread?.pane_id || !paneId || held !== null || sent || waiting || uncertain) return;
    if (!canSend()) return;
    const request = actions.interruptThread(thread.generation, thread.pane_id);
    if (request) {
      holdSent({ request });
      useUiStore.getState().sendSessionDraft(paneId, remoteTargetOfPane(useShellStore.getState().rest, paneId), request, "", true);
      setNotice(null);
    } else {
      setNotice(words("forward_failed"));
    }
  };
  // `그대로 보내기`: one Enter where the terminal's input holds the strip's words; the box's own words stay as they are.
  const sendLeftover = () => {
    const leftover = thread?.leftover;
    if (!leftover || !thread?.pane_id || !paneId || held !== null || sent || waiting || uncertain) return;
    if (!canSend()) return;
    const request = submitThreadLeftover(thread.generation, thread.pane_id, leftover.text);
    if (request) {
      holdSent({ request });
      // Held beside the pane's draft as the switch and ■ are, so a dropped connection ends the wait (`sessionDraftSends.ts`).
      useUiStore.getState().sendSessionDraft(paneId, remoteTargetOfPane(useShellStore.getState().rest, paneId), request, "", true);
      setNotice(null);
    } else {
      setNotice(words("forward_failed"));
    }
  };
  const leftover = thread?.leftover && paneId ? (
    <LeftoverStrip
      leftover={thread.leftover}
      disabled={held !== null || sent !== null || waiting || uncertain}
      dimmed={!thread.connected}
      onSend={sendLeftover}
      onTerminal={toTerminal}
    />
  ) : null;
  const queue = thread?.queue && paneId ? (
    <QueueGroup
      state={thread.queue.state}
      lines={thread.queue.lines}
      cleared={thread.queue.cleared}
      stalled={thread.queue.stalled === true}
      halted={thread.queue.halted === true}
      sendable={row !== undefined && !working && !asking}
      dimmed={!thread.connected}
      onAction={(action, id) => actions.inputQueue(paneId, action, id)}
    />
  ) : null;
  const bar = adapter && slots && !foot && !sleep ? (
    <SessionAgentBar
      agent={{ kind: kind ?? adapter.agent_cli, label: agentName }}
      model={slots.model}
      effort={slots.effort}
      switchHint={{ model: switchCommand(adapter.switch?.model), effort: switchCommand(adapter.switch?.effort) }}
      signIn={<SignInCommand agent={adapter.id} machine={null} actions={actions} />}
      // A question card on screen is answered first: the line's Enter would answer it.
      held={held !== null || sent !== null || uncertain || ask !== null}
      onModel={(model) => change({ model })}
      onEffort={(effort) => change({ effort })}
    />
  ) : null;

  // One ask per state the core shows: scroll events at the top come faster
  // than its answer, and a read that failed is asked again only after the
  // core moved. Pages that changed are a move even when their `loading` came
  // and went in one burst; let go in a layout effect, before the list's own
  // check after pages changed (`pages`), which is passive.
  const askedOlder = useRef(false);
  useLayoutEffect(() => {
    askedOlder.current = false;
  }, [thread?.generation, thread?.older, history]);
  // A Hide Bot thread its words name opens in its bot's room, as its chip anywhere else opens it (mission-132).
  const openThread = (number: number) => actions.openDeskThread(number);
  const reachTop = () => {
    if (taken || askedOlder.current || !thread?.has_older || (thread.older !== "idle" && thread.older !== "failed")) return;
    askedOlder.current = true;
    actions.readOlderThread(thread.generation);
  };
  // A find that moved the pages back reads the ones after them at the end, once per state the core shows, until the
  // record's end. The state asked in is kept rather than cleared after a render: the end is often reached in the very
  // render that detached the pages.
  const askedNewer = useRef<string | null>(null);
  const reachBottom = () => {
    const newer = thread?.newer ?? "idle";
    if (taken || !thread?.detached || (newer !== "idle" && newer !== "failed")) return;
    // A page read in below changes the newest kept page, so the next end asks again.
    const state = `${thread.generation}:${newer}:${history?.pages.length ?? 0}:${history?.pages.at(-1)?.start ?? ""}`;
    if (askedNewer.current === state) return;
    askedNewer.current = state;
    actions.readNewerThread(thread.generation);
  };

  // A `답하기` press names the session it was pressed for, and that session's box takes the keyboard once it stands,
  // whether the session was open at the press or opened because of it (its card and record may still be on their way).
  const root = useRef<HTMLDivElement>(null);
  const boxStands = paneId !== null && !foot && !sleep && !taken;
  useEffect(() => {
    if (!answer || !boxStands) return;
    const input = root.current?.querySelector<HTMLTextAreaElement>("[data-desk-composer-input]");
    if (!input) return;
    input.focus();
    onAnswered?.();
  }, [answer, boxStands]);

  if (!paneId && !foot) {
    // The thread opened from the first frame and its card is on its way, or the session has no card any more (its
    // pane closed): the head and the way back above it stand either way (B6).
    return (
      <div ref={root} className="flex min-h-0 min-w-0 flex-1 flex-col" data-desk-thread-panel={paneId ?? ""} data-desk-thread-pending="true">
        {head}
        <p role="status" className="p-md text-caption text-muted-foreground">{t("desk.thread.reading")}</p>
      </div>
    );
  }
  return (
    // The whole panel, its head, conversation and box, takes a dropped file into the box while the box stands (Doop L 나).
    <FileDropZone ref={root} tray={foot || sleep || taken ? null : tray} className="relative flex min-h-0 min-w-0 flex-1 flex-col" data-desk-thread-panel={paneId ?? ""}>
      {head}
      <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
      <div inert={taken} className={`flex min-h-0 min-w-0 flex-1 flex-col ${taken || thread?.connected === false ? "opacity-(--opacity-disabled)" : sleep ? "opacity-(--opacity-dimmed)" : ""}`} data-thread-taken={taken ? "true" : "false"} data-thread-asleep={sleep ? "true" : undefined}>
      <ThreadView
        key={paneId ?? ""}
        scrollKey={paneId ? `thread:${paneId}` : null}
        machine={thread?.machine ?? null}
        job={job}
        agent={kind ?? job?.agent_kind ?? null}
        running={working}
        row={row ?? null}
        childRows={childRows}
        workingSince={workingSince}
        lines={screen.lines}
        reading={thread === null || screen.reading}
        failure={screen.failure}
        bots={bots}
        ask={ask}
        asks={asks}
        onAsk={onAsk ? (id, status) => {
          if (status === "dismissed" && answers?.id === id) answerQuestion(null);
          onAsk(id, status);
        } : undefined}
        onAnswer={sleep || foot ? undefined : answerQuestion}
        answering={answers?.id ?? null}
        views={views}
        foot={foot}
        composer={sleep ? null : {
          value: text,
          tray,
          focused,
          held: held !== null || sent !== null || waiting || uncertain,
          notice: held === "pane_changed" || held === "pane_gone" ? words(held) : notice,
          textRef: box,
          menus,
          bar,
          queue: <>{queue}{leftover}</>,
          // Held by the one place that writes to the session now.
          voice: taken || !paneId ? null : `session:${paneId}`,
          onStop: working && adapter?.interrupt ? stop : undefined,
          band: answers ? <AnswerBand line={answers.text} onRemove={() => answerQuestion(null)} /> : null,
          onChange: (value, next) => {
            setText(value);
            setCaret(next);
          },
          onCaret: setCaret,
          onSend: send,
        }}
        onTerminal={toTerminal}
        onReachTop={reachTop}
        olderLeft={thread?.has_older ?? false}
        pages={history?.pages ?? null}
        found={found}
        onReachBottom={reachBottom}
        onLatest={thread?.detached && !taken ? () => actions.readLatestThread(thread.generation) : undefined}
        onThread={openThread}
        {...parts}
      />
      {uncertain && toTerminal ? <div className="px-md pb-md"><Button variant="text-link" size="inline" onClick={toTerminal}>{t("desk.thread.toTerminal")}</Button></div> : null}
      </div>
      {/* The card stands over the conversation's middle and takes only its own presses: around it the record still
          scrolls, reads the pages before, selects and copies. It stands clear of the window's foot, where the corner's
          notices sit, so it holds no notice floor as the box it replaces did. */}
      {sleep && paneId && !taken ? (
        <div className="pointer-events-none absolute inset-0 flex items-center justify-center p-md" data-thread-sleep-card="true">
          <SleepCard paneId={paneId} view={sleep} className="pointer-events-auto max-w-full rounded-lg bg-popover px-lg py-md text-popover-foreground shadow-overlay" />
        </div>
      ) : null}
      </div>
      {taken ? <div className="absolute inset-0 flex items-center justify-center p-md">
        <Hint label={t("panes.conversation.onePlace")}>
          <Button variant="secondary" size="sm" onClick={reclaim} data-thread-reclaim="true">{t("panes.conversation.reclaim")}</Button>
        </Hint>
      </div> : null}
    </FileDropZone>
  );
}
