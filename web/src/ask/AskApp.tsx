// The small window of Ask with a hotkey (UI_BEHAVIOR, Ask with a hotkey;
// mission-156, E1 and E2): the shell's own page loaded with `?ask=1`, on a
// connection of its own to this machine's Hide. The box has the keyboard at
// once with the picked window or region as its chip; Enter sends to the
// default bot's hotkey conversation and the answer reads here, ⌘Enter sends
// and opens that conversation in Hide, Esc hides the window. The host
// (`window.hideAsk`) owns the pick and the window; the core owns the
// conversation, which this page only reads.

import { AppWindowIcon, SquareDashedIcon, XIcon } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { stageDeskFiles } from "../attachments";
import { browserClipboard } from "../clipboard";
import { Button } from "../components/ui/button";
import { Kbd } from "../components/ui/kbd";
import { DeskChat, type DeskChatActions } from "../components/desk/desk-chat";
import { DeskComposer } from "../components/desk/desk-composer";
import { useDeskThreadPage } from "../components/desk/desk-thread-panel";
import { laneCards, threadTurnLine } from "../desk";
import { rowBotFace } from "../deskBots";
import { DEFAULT_BOT } from "../deskRoom";
import { callDeskThreads, configureDeskThreadCalls } from "../deskThreadCall";
import { sourceRow } from "../deskThreads";
import type { AskUpdate, HideAskBridge } from "../hostAsk";
import { useInterfaceTranslation } from "../i18n/translator";
import { deskSendRefusal } from "../deskBox";
import type { DeskJob, DeskThreadRow } from "../snapshot";
import { useShellStore } from "../store";
import { useConversationFoot } from "../useConversationFoot";
import { connectShell, type DispatchFn } from "../ws";
import { askCall, askKey, bundleFiles, modKey, targetWords } from "./ask";

const NOTHING = () => undefined;

/**
 * The host's bridge with `openHide` (node desktop, decided 2026-12-14): show or make Hide's main window on Hide Bot's
 * room, for ⌘Enter when no main window is open to take the `window_call`. Optional until the contract carries it.
 */
type AskBridge = HideAskBridge & { openHide?: () => void };

/** The page's own link to Hide: the shell's connection, which brings the store its snapshot, and the calls Hide Bot's threads and files ride on. */
function useAskConnection(): RefObject<DispatchFn | null> {
  const dispatch = useRef<DispatchFn | null>(null);
  useEffect(() => {
    // The small window opens no room, so a thread a `window_call` names is not its to open (`onThreadCalled` absent).
    const session = connectShell({ onChunks: NOTHING, onCopy: NOTHING });
    dispatch.current = session.dispatch;
    const before = configureDeskThreadCalls(session.dispatch);
    return () => {
      dispatch.current = null;
      configureDeskThreadCalls(before);
      session.close();
    };
  }, []);
  return dispatch;
}

/**
 * The hotkey conversation's answer drawn here is read as a thread open in a window is (`window_thread`,
 * `docs/status-model.md`, Hide owns the read axis): while the window shows, told again on each connection and each
 * press, and none once it hides.
 */
function useShownHere(dispatch: RefObject<DispatchFn | null>, thread: number | null, press: string | null): void {
  const live = useShellStore((s) => s.connection === "live");
  useEffect(() => {
    if (!live || thread === null) return;
    const tell = () => dispatch.current?.({ schema_version: 2, kind: "window_thread", payload: { thread: document.visibilityState === "visible" ? thread : null } });
    tell();
    document.addEventListener("visibilitychange", tell);
    return () => {
      document.removeEventListener("visibilitychange", tell);
      dispatch.current?.({ schema_version: 2, kind: "window_thread", payload: { thread: null } });
    };
  }, [dispatch, live, thread, press]);
}

/** The newest update of the pick the host sent, one of an earlier press dropped. */
function useAskUpdate(bridge: HideAskBridge | null, onPress: () => void): AskUpdate | null {
  const [update, setUpdate] = useState<AskUpdate | null>(null);
  const press = useRef(onPress);
  press.current = onPress;
  useEffect(() => {
    if (!bridge) return;
    let session: string | null = null;
    return bridge.onUpdate((next) => {
      if (next.session !== session) {
        session = next.session;
        press.current();
      }
      setUpdate(next);
    });
  }, [bridge]);
  return update;
}

export function AskApp({ bridge, platform }: { bridge: AskBridge | null; platform: string }) {
  const { t } = useInterfaceTranslation();
  const dispatch = useAskConnection();
  const live = useShellStore((s) => s.connection === "live");
  const section = useShellStore((s) => s.deskThreads);
  const row = sourceRow(section, DEFAULT_BOT, "hotkey");
  const [draft, setDraft] = useState("");
  // The press whose pick goes with no message any more: its chip's × was pressed, or a message already took it.
  const [spent, setSpent] = useState<string | null>(null);
  // A send pressed while the pick is still being read, which goes once the read ends (E1: nothing goes before a send).
  const [pending, setPending] = useState<{ open: boolean } | null>(null);
  const [sending, setSending] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  // The conversation drawn here starts at the first message this window sent (E1: a short conversation).
  const [since, setSince] = useState<number | null>(null);
  const newest = useRef(0);
  const textRef = useRef<HTMLTextAreaElement>(null);
  const page = useRef<HTMLDivElement>(null);
  const update = useAskUpdate(bridge, () => {
    setSpent(null);
    setNotice(null);
    // The box has the keyboard at once on each press (E1).
    requestAnimationFrame(() => textRef.current?.focus());
  });
  const target = update && update.session !== spent ? update : null;
  useShownHere(dispatch, since !== null ? (row?.number ?? null) : null, update?.session ?? null);

  const send = async (open: boolean) => {
    const text = draft.trim();
    if (text === "" || sending) return;
    if (target?.state === "reading") return setPending({ open });
    setPending(null);
    setSending(true);
    setNotice(null);
    const bundle = target?.state === "ready" ? target.bundle : null;
    const staged = bundle ? stageDeskFiles(bundleFiles(bundle, targetWords(target!, t).name)) : { request_id: "", stages: [] };
    if (staged === null || "refused" in staged) {
      setSending(false);
      return setNotice(t("ask.refused", { reason: staged === null ? t("ask.connecting") : staged.refused }));
    }
    const intent = crypto.randomUUID();
    const answer = await callDeskThreads(askCall({ bot: DEFAULT_BOT, text, bundle, stages: staged.stages, intent, open }));
    setSending(false);
    if (!answer.ok) return setNotice(deskSendRefusal(answer.code, row?.agent ?? null, t));
    setDraft("");
    if (since === null) setSince(newest.current + 1);
    if (update) setSpent(update.session);
    bridge?.endPicking();
    if (open) {
      // A main window open now comes to the conversation by the `window_call` the send made; with none, the host opens one.
      bridge?.openHide?.();
      bridge?.close();
    }
  };
  // A send pressed while the pick was read goes as soon as the read ends, read or failed.
  useEffect(() => {
    if (pending && target?.state !== "reading") void send(pending.open);
  });

  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    const key = askKey(event.nativeEvent, platform);
    if (key === null) return;
    event.preventDefault();
    if (key === "hide") {
      dispatch.current?.({ schema_version: 2, kind: "window_thread", payload: { thread: null } });
      return bridge?.close();
    }
    void send(true);
  };

  // The window's height follows what the page holds, within the host's bounds.
  useEffect(() => {
    const element = page.current;
    if (!element || !bridge) return;
    const observer = new ResizeObserver(() => bridge.setHeight(element.scrollHeight));
    observer.observe(element);
    return () => observer.disconnect();
  }, [bridge]);

  return (
    <div ref={page} className="flex max-h-dvh min-h-0 flex-col gap-sm bg-background p-sm text-foreground" data-ask-page="true">
      {row && since !== null ? <AskConversation row={row} since={since} onNewest={(id) => (newest.current = id)} /> : row ? <AskNewest row={row} onNewest={(id) => (newest.current = id)} /> : null}
      <AskBox
        update={target}
        draft={draft}
        platform={platform}
        textRef={textRef}
        held={sending || pending !== null || !live}
        notice={notice}
        hint={pending ? t("ask.waiting") : !live ? t("ask.connecting") : null}
        onChange={setDraft}
        onKeyDown={onKeyDown}
        onSend={() => void send(false)}
        onRemove={() => target && setSpent(target.session)}
      />
    </div>
  );
}

/**
 * The small window's box (E1): the pick as its chip, the words, and the keys under it; the page decides what a send and
 * a key do. Drawn alone by the gallery.
 */
export function AskBox({ update, draft, platform, textRef, held = false, notice = null, hint = null, onChange, onKeyDown, onSend, onRemove }: {
  update: AskUpdate | null;
  draft: string;
  platform: string;
  textRef?: RefObject<HTMLTextAreaElement | null>;
  held?: boolean;
  notice?: string | null;
  hint?: string | null;
  onChange: (value: string) => void;
  onKeyDown?: (event: KeyboardEvent<HTMLElement>) => void;
  onSend: () => void;
  onRemove: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const mod = modKey(platform);
  return (
    <>
      <DeskComposer
        value={draft}
        textRef={textRef}
        label={t("ask.label")}
        placeholder={t(update ? "ask.placeholder" : "ask.placeholderNone")}
        target={update ? <TargetChip update={update} onRemove={onRemove} /> : null}
        focused
        held={held}
        notice={notice}
        hint={hint}
        onChange={(value) => onChange(value)}
        onKeyDown={onKeyDown}
        onSend={onSend}
      />
      <p className="flex flex-wrap items-center gap-x-md gap-y-xxs px-xs text-caption text-muted-foreground" data-ask-keys="true">
        <span className="flex items-center gap-xs"><Kbd>Enter</Kbd>{t("ask.keys.send")}</span>
        <span className="flex items-center gap-xs"><Kbd>{`${mod} Enter`}</Kbd>{t("ask.keys.open")}</span>
        <span className="flex items-center gap-xs"><Kbd>Esc</Kbd>{t("ask.keys.hide")}</span>
      </p>
    </>
  );
}

/** The picked window or region in the box (E1): `<앱> · 창` or `<앱> · 고른 영역`, what was read, and × to send without it. */
function TargetChip({ update, onRemove }: { update: AskUpdate; onRemove: () => void }) {
  const { t } = useInterfaceTranslation();
  const { name, detail } = targetWords(update, t);
  const Icon = update.target.kind === "region" ? SquareDashedIcon : AppWindowIcon;
  const failed = update.state === "failed";
  return (
    <span className="relative flex h-(--size-desk-attach-thumb) min-w-0 max-w-full items-center gap-xs rounded-md border border-border bg-secondary pr-lg pl-xs" data-ask-target={update.target.kind} data-ask-target-state={update.state}>
      <span className="flex size-(--size-form-control) shrink-0 items-center justify-center rounded-sm bg-background text-muted-foreground [&_svg]:size-(--size-icon-sm)"><Icon aria-hidden="true" /></span>
      <span className="min-w-0 text-left">
        <span className="block truncate text-caption text-foreground" data-ask-target-name="true">{name}</span>
        <span className={failed ? "block truncate text-micro text-warning" : "block truncate text-micro text-muted-foreground"}>{detail}</span>
      </span>
      <Button variant="secondary" size="icon-xs" className="absolute -top-xs -right-xs rounded-full border border-border" aria-label={t("ask.target.remove", { name })} onClick={onRemove} data-ask-target-remove="true"><XIcon /></Button>
    </span>
  );
}

/** Before this window sent anything: the hotkey conversation's newest item, which the conversation drawn here starts after. */
function AskNewest({ row, onNewest }: { row: DeskThreadRow; onNewest: (id: number) => void }) {
  const sweep = useShellStore((s) => s.deskThreads?.sweep_rev ?? null);
  const read = useDeskThreadPage(row.number, row.rev, sweep);
  useEffect(() => {
    const page = read.page;
    if (!page) return;
    onNewest(Math.max(page.head.item, ...page.items.map((item) => item.id), ...page.queued.map((one) => one.id)));
  }, [read.page, onNewest]);
  return null;
}

/** The hotkey conversation from the first message this window sent (E1), its answer being written included. */
function AskConversation({ row, since, onNewest }: { row: DeskThreadRow; since: number; onNewest: (id: number) => void }) {
  const { t } = useInterfaceTranslation();
  const sweep = useShellStore((s) => s.deskThreads?.sweep_rev ?? null);
  const read = useDeskThreadPage(row.number, row.rev, sweep);
  const desk = useShellStore((s) => s.desk);
  const section = useShellStore((s) => s.deskJobs);
  const cards = useMemo(() => {
    const all: Record<string, DeskJob> = {};
    for (const card of read.page?.cards ?? []) all[card.id] = card;
    for (const card of laneCards(section)) all[card.id] = card;
    return all;
  }, [read.page, section]);
  const liveTurn = useShellStore((s) => s.deskLive?.threads?.[String(row.number)] ?? null);
  const pageItems = read.page?.items;
  const items = useMemo(() => (pageItems ?? []).filter((item) => item.id >= since && (item.kind !== "job" || cards[item.job_id] !== undefined)), [pageItems, since, cards]);
  useEffect(() => {
    const page = read.page;
    if (page) onNewest(Math.max(page.head.item, ...page.items.map((item) => item.id)));
  }, [read.page, onNewest]);
  const head = read.page?.head;
  const first = head && head.item >= since ? { item: head.item, text: head.text, mentions: head.mentions, attachments: head.attachments, at_ms: head.at_unix_ms, replies: row.replies, author: row.opener } : null;
  const asks = items.some((item) => item.kind === "approval" && item.state === "waiting");
  const working = useMemo(() => threadTurnLine(liveTurn, row, asks, read.page?.queued[0]?.at_ms ?? null), [liveTurn, row, asks, read.page]);
  const liveAnswer = useMemo(() => (liveTurn ? { text: liveTurn.text, lines: liveTurn.lines, cut: liveTurn.lines_cut, compactions: liveTurn.compactions, mentions: liveTurn.mentions, missions: liveTurn.missions, automations: liveTurn.automations } : null), [liveTurn]);
  const face = rowBotFace(row, desk);
  const writer = useMemo(() => ({ face, name: face.name || t("desk.name"), agent: read.page?.agent ?? row.agent }), [face, read.page?.agent, row.agent, t]);
  const scroller = useRef<HTMLDivElement>(null);
  useConversationFoot(scroller, `ask:${row.number}`, true);
  // The small window answers no card and opens nothing: what it names is Hide's to open, by ⌘Enter.
  const actions: DeskChatActions = {
    onAsk: async () => false,
    onCopy: (text, what) => browserClipboard((message) => useShellStore.getState().noteDiagnostic(message)).write(text, what),
    onMention: NOTHING,
    onOpen: NOTHING,
    onAnswer: NOTHING,
    onCancel: NOTHING,
    onRequeue: NOTHING,
    onRetry: NOTHING,
    onMission: NOTHING,
  };
  return (
    <div ref={scroller} className="min-h-0 flex-1 overflow-y-auto" data-ask-conversation={row.number}>
      <DeskChat items={items} first={first} jobs={cards} agents={desk?.agents ?? []} queued={read.page?.queued.filter((one) => one.id >= since) ?? []} live={liveAnswer} working={working} bot={writer} {...actions} />
    </div>
  );
}
