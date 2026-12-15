// The small window of Ask with a hotkey (UI_BEHAVIOR, Ask with a hotkey;
// mission-156, E1 and E2): the shell's own page loaded with `?ask=1`, on a
// connection of its own to this machine's Hide. The box has the keyboard at
// once with the picked window or region as its chip; Enter sends to the
// default bot's hotkey conversation and the answer reads here, ⌘Enter sends
// and opens that conversation in Hide, Esc hides the window. The host
// (`window.hideAsk`) owns the pick and the window; the core owns the
// conversation, which this page only reads. The system window is see-through:
// its card, corners, edge and shadow are drawn here (Doop 리디자인 ②).

import { LoaderCircleIcon, TriangleAlertIcon, XIcon } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { useAppearance } from "../appearance";
import { stageDeskFiles } from "../attachments";
import { browserClipboard } from "../clipboard";
import { Button } from "../components/ui/button";
import { Kbd } from "../components/ui/kbd";
import { DeskChat, type DeskChatActions, type DeskLiveAnswer } from "../components/desk/desk-chat";
import { DeskComposer } from "../components/desk/desk-composer";
import { useDeskThreadPage } from "../components/desk/desk-thread-panel";
import { laneCards, threadTurnLine } from "../desk";
import { rowBotFace } from "../deskBots";
import { DEFAULT_BOT } from "../deskRoom";
import { callDeskThreads, configureDeskThreadCalls } from "../deskThreadCall";
import { resendKey, STAGE_LOST } from "../resendKey";
import { sourceRow } from "../deskThreads";
import { ASK_WINDOW, type AskUpdate, type HideAskBridge } from "../hostAsk";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { deskSendRefusal } from "../deskBox";
import type { DeskItem, DeskJob, DeskThreadRow } from "../snapshot";
import { useShellStore } from "../store";
import { useConversationFoot } from "../useConversationFoot";
import { connectShell, type DispatchFn } from "../ws";
import { askCall, askKey, bundleFiles, keyHintsFor, modKey, targetWords } from "./ask";

const NOTHING = () => undefined;

/**
 * The height the small window's page needs: the page as it stands, with its conversation's scroller taken at the height
 * of all it holds rather than the room it has now; the host keeps it within `ASK_WINDOW` and on the screen.
 */
export function askHeight(page: HTMLElement): number {
  const scroller = page.querySelector<HTMLElement>("[data-ask-conversation]");
  const hidden = scroller ? Math.max(0, scroller.scrollHeight - scroller.clientHeight) : 0;
  return Math.ceil(page.getBoundingClientRect().height + hidden);
}


/** The page's own link to Hide: the shell's connection, which brings the store its snapshot, and the calls Hide Bot's threads and files ride on. */
export function useAskConnection(): RefObject<DispatchFn | null> {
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

/** A target as the chip names it. */
const targetKey = (update: AskUpdate) => JSON.stringify([update.target.kind, update.target.app, update.target.title, update.target.element ?? null]);

/**
 * The newest update of the pick the host sent, one of an earlier press dropped, and the pick it is: each read the host
 * starts is a pick of its own (it sends `reading` at the press and at each new target, and `ready` or `failed` once
 * read), so a send waiting on one never goes with the next, however alike their names (review round 2, S1).
 */
function useAskUpdate(bridge: HideAskBridge | null, onPress: () => void, onHostEnd: () => void, ending: RefObject<boolean>): { update: AskUpdate | null; pick: string | null } {
  const [held, setHeld] = useState<{ update: AskUpdate | null; pick: string | null }>({ update: null, pick: null });
  const press = useRef(onPress);
  press.current = onPress;
  const hostEnd = useRef(onHostEnd);
  hostEnd.current = onHostEnd;
  useEffect(() => {
    if (!bridge) return;
    let before: AskUpdate | null = null;
    let reads = 0;
    return bridge.onUpdate((next) => {
      if (next.session !== before?.session) press.current();
      // The pick ended without this page asking (the host's own Escape over it): the window is going (review round 2).
      else if (before?.picking && !next.picking) {
        if (ending.current) ending.current = false;
        else hostEnd.current();
      }
      const another = next.state === "reading" || next.session !== before?.session || targetKey(next) !== targetKey(before!);
      if (another) reads += 1;
      before = next;
      setHeld({ update: next, pick: `${next.session}:${reads}` });
    });
  }, [bridge]);
  return held;
}

/** What one send carries, fixed when it was pressed (review S1): the words, the pick it goes with (or none), Hide opened after. */
type Pressed = { text: string; pick: string | null; open: boolean };

/**
 * Where the conversation drawn here starts: the thread and the first message this press sent into it (review S7), or
 * null for the bot's last answer, which the chip's × goes on from (Doop 리디자인 ② 8).
 */
type Shown = { thread: number; since: number | null };

export function AskApp({ bridge, platform }: { bridge: HideAskBridge | null; platform: string }) {
  const { t } = useInterfaceTranslation();
  const dispatch = useAskConnection();
  useAppearance();
  // Nothing is drawn in a theme that is not the operator's: the card shows once Hide told its appearance, or could not be reached.
  const known = useShellStore((s) => s.rest !== null || (s.connection !== "connecting" && s.connection !== "live"));
  const live = useShellStore((s) => s.connection === "live");
  const section = useShellStore((s) => s.deskThreads);
  const row = sourceRow(section, DEFAULT_BOT, "hotkey");
  const [draft, setDraft] = useState("");
  // The press whose pick goes with no message any more: its chip's × was pressed, or a message already took it.
  const [spent, setSpent] = useState<string | null>(null);
  // A send pressed while its pick is still being read, which goes once that pick's read ends (E1: nothing goes before a
  // send); a new press, another target or Esc drops it.
  const [pending, setPending] = useState<Pressed | null>(null);
  const [sending, setSending] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [shown, setShown] = useState<Shown | null>(null);
  // The keys under the box, for the first few presses only (mission-156 round 2).
  const [keys, setKeys] = useState(true);
  // One key per thing sent, kept until the core took it, so a send asked again after a lost answer makes nothing twice
  // (review S10).
  const key = useRef(resendKey());
  const textRef = useRef<HTMLTextAreaElement>(null);
  const page = useRef<HTMLDivElement>(null);
  // This page asked the host to end the pick (a send went out), which its next update reports.
  const ending = useRef(false);
  const { update, pick } = useAskUpdate(
    bridge,
    () => {
      setSpent(null);
      setNotice(null);
      // A press starts with its pick and an empty talk (Doop 리디자인 ② 1); the conversation goes on from its first send or the chip's ×.
      setShown(null);
      setKeys(keyHintsFor(typeof localStorage === "undefined" ? null : localStorage));
      // The box has the keyboard at once on each press (E1).
      requestAnimationFrame(() => textRef.current?.focus());
    },
    () => {
      now.current.hid += 1;
      setPending(null);
    },
    ending,
  );
  const target = update && update.session !== spent ? update : null;
  const pickKey = target ? pick : null;
  // The press and the pick the window shows now and how many times it hid, read when a send's answer comes: an answer
  // to a send from before any of them moved touches nothing of what is in front (review S1).
  const now = useRef<{ press: string | null; pick: string | null; hid: number }>({ press: null, pick: null, hid: 0 });
  now.current.press = update?.session ?? null;
  now.current.pick = pickKey;
  // The window hid, by Esc here or the host's own (its Escape over the pick): a send waiting on the pick goes nowhere.
  useEffect(() => {
    const hidden = () => {
      if (document.visibilityState !== "hidden") return;
      now.current.hid += 1;
      setPending(null);
    };
    document.addEventListener("visibilitychange", hidden);
    return () => document.removeEventListener("visibilitychange", hidden);
  }, []);

  // A waiting send whose pick is no longer the box's (a new press, another target picked, the chip's ×) is dropped.
  useEffect(() => {
    if (pending && pending.pick !== pickKey) setPending(null);
  }, [pending, pickKey]);

  const go = async (pressed: Pressed, retried = false, from = { ...now.current }) => {
    setPending(null);
    setSending(true);
    setNotice(null);
    const bundle = target?.state === "ready" ? target.bundle : null;
    const staged = bundle?.image ? stageDeskFiles(bundleFiles(bundle, targetWords(target!, t).name)) : { request_id: "", stages: [] };
    if (staged === null || "refused" in staged) {
      setSending(false);
      return setNotice(t("ask.refused", { reason: staged === null ? t("ask.connecting") : staged.refused }));
    }
    // The same words with the same pick are the same thing sent, Enter or ⌘Enter; another pick is another (review S10).
    const intent = key.current.of(JSON.stringify([pressed.text, pressed.pick]));
    const answer = await callDeskThreads(askCall({ bot: DEFAULT_BOT, text: pressed.text, bundle, stages: staged.stages, intent, open: pressed.open }));
    // Hided let its staging go (a restart): the same picture is staged again and goes with the same key, once.
    if (!answer.ok && answer.code === STAGE_LOST && bundle && !retried) return go(pressed, true, from);
    setSending(false);
    const current = now.current.press === from.press && now.current.pick === from.pick && now.current.hid === from.hid;
    if (!answer.ok) return current ? setNotice(deskSendRefusal(answer.code, row?.agent ?? null, t)) : undefined;
    key.current.taken();
    const { thread, item } = answer.value as { thread: number; item?: number | null };
    // The conversation drawn here starts at this window's first message in it, again when a new conversation took the
    // place of the one shown (it was deleted).
    setShown((shownNow) => (shownNow?.thread === thread ? shownNow : { thread, since: item ?? 0 }));
    // The window hid or a new press came while it was on its way: the press in front keeps its words, pick and window.
    if (!current) return;
    // Words typed while it was on its way stay.
    setDraft((words) => (words.trim() === pressed.text ? "" : words));
    if (from.press !== null) setSpent(from.press);
    // Only a pick still up reports its end, which then is this page's.
    if (update?.picking) ending.current = true;
    bridge?.endPicking();
    if (pressed.open) {
      // A main window open now comes to the conversation by the `window_call` the send made; with none, the host opens one.
      bridge?.openHide();
      bridge?.close();
    }
  };
  // What a press inside the conversation would open is Hide's: the windows of this machine come forward on that
  // conversation by its number (a window open on another thread since included), the host shows one when none is open,
  // and the small window hides (verify round 1, finding 4).
  // Only the conversation drawn here is opened, and only once the core took its number (it may have left): a refusal
  // keeps the window and says why (review round 2, S13). The core also moves the bot's kept side to it, so a main window
  // the host makes now lands on it.
  const drawn = row !== null && shown?.thread === row.number ? row.number : null;
  const openHide = async () => {
    if (drawn === null) return;
    const from = { ...now.current };
    const answer = await callDeskThreads({ open: { thread: drawn } });
    // The window hid, a new press or another read came while it was on its way: what is in front stays as it is.
    if (now.current.press !== from.press || now.current.pick !== from.pick || now.current.hid !== from.hid) return;
    if (!answer.ok) return setNotice(deskSendRefusal(answer.code, row?.agent ?? null, t));
    bridge?.openHide();
    hide();
  };
  const send = (open: boolean) => {
    const text = draft.trim();
    // ⌘Enter on an empty box sends nothing; with a conversation drawn here it opens that conversation in Hide (verify
    // round 1, finding 4), as Enter on an empty box does nothing at all.
    if (text === "" && open && drawn !== null && !sending) return void openHide();
    if (text === "" || sending) return;
    const pressed = { text, pick: pickKey, open };
    if (target?.state === "reading") return setPending(pressed);
    void go(pressed);
  };
  // A send pressed while its pick was read goes as soon as that read ends, read or failed.
  useEffect(() => {
    if (pending && !sending && pending.pick === pickKey && target?.state !== "reading") void go(pending);
  });

  const hide = () => {
    now.current.hid += 1;
    setPending(null);
    dispatch.current?.({ schema_version: 2, kind: "window_thread", payload: { thread: null } });
    bridge?.close();
  };
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    const meaning = askKey(event.nativeEvent, platform);
    if (meaning === null) return;
    event.preventDefault();
    if (meaning === "hide") return hide();
    send(true);
  };

  // The window's height follows what the page holds, within the host's bounds: the page as drawn, plus what its
  // conversation holds past the room the window gives it now, so an answer makes the window grow rather than scroll in
  // the height it had (verify round 1, finding 1).
  useEffect(() => {
    const element = page.current;
    if (!element || !bridge) return;
    let frame = 0;
    // Asked only when it changes: every ask moves the window, and a display's scale can round its width on each move
    // (verify round 2, finding 5).
    let asked = -1;
    const measure = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        const height = askHeight(element);
        if (height === asked) return;
        asked = height;
        bridge.setHeight(height);
      });
    };
    const resized = new ResizeObserver(measure);
    resized.observe(element);
    // The conversation's rows grow inside its scroller, whose own box keeps its size.
    const changed = new MutationObserver(measure);
    changed.observe(element, { childList: true, subtree: true, characterData: true });
    measure();
    return () => {
      cancelAnimationFrame(frame);
      resized.disconnect();
      changed.disconnect();
    };
  }, [bridge]);

  return (
    <AskCard cardRef={page} platform={platform} known={known}>
      {row && shown?.thread === row.number ? <AskConversation key={row.number} row={row} since={shown.since} dispatch={dispatch} press={update?.session ?? null} onOpenHide={() => void openHide()} /> : null}
      <AskBox
        update={target}
        draft={draft}
        platform={platform}
        textRef={textRef}
        talking={drawn !== null}
        waiting={sending || pending !== null}
        held={!live}
        notice={notice}
        hint={pending ? t("ask.waiting") : !live ? t("ask.connecting") : null}
        keys={keys}
        onChange={setDraft}
        onKeyDown={onKeyDown}
        onSend={() => send(false)}
        onRemove={() => {
          if (!target) return;
          setSpent(target.session);
          if (row) setShown((now) => now ?? { thread: row.number, since: null });
        }}
        onSettings={() => bridge?.openSettings()}
      />
    </AskCard>
  );
}

/**
 * The small window's card in its see-through system window: Windows 11's smaller corners and darker edge on Windows
 * (Doop 리디자인 ②), and its shadow in the room the host keeps around it (`ASK_WINDOW.shadow`). Drawn alone by the gallery.
 */
export function AskCard({ platform, known = true, cardRef, children }: { platform: string; known?: boolean; cardRef?: RefObject<HTMLDivElement | null>; children: ReactNode }) {
  const corners = platform === "win32" ? "rounded-md" : "rounded-lg";
  const { top, side, bottom } = ASK_WINDOW.shadow;
  return (
    <div className={cn("flex max-h-dvh min-h-0 flex-col", !known && "opacity-0")} style={{ paddingTop: top, paddingInline: side, paddingBottom: bottom }}>
      <div ref={cardRef} className="relative isolate flex min-h-0 flex-col" data-ask-page="true">
        {/* Light's values in both themes (`ask-card-shadow`); its own hairline stays under the card's edge. */}
        <span aria-hidden="true" className={cn("light absolute inset-(--size-hairline) -z-10 ask-card-shadow", corners)} />
        <div className={cn("flex min-h-0 flex-col gap-sm border bg-popover p-sm text-popover-foreground", corners, platform === "win32" ? "border-input" : "border-border")}>{children}</div>
      </div>
    </div>
  );
}

/**
 * The small window's box (E1): the pick as its chip, the words, and the keys under it; the page decides what a send and
 * a key do. Drawn alone by the gallery.
 */
export function AskBox({ update, draft, platform, textRef, talking = false, waiting = false, held = false, notice = null, hint = null, keys = true, onChange, onKeyDown, onSend, onRemove, onSettings }: {
  update: AskUpdate | null;
  draft: string;
  platform: string;
  textRef?: RefObject<HTMLTextAreaElement | null>;
  /** A conversation stands over the box, which the words go on (`이어서 말하기`). */
  talking?: boolean;
  /** The words are on their way, or wait for the pick to be read. */
  waiting?: boolean;
  held?: boolean;
  notice?: string | null;
  hint?: string | null;
  /** The keys under the box, shown the first few presses only (`keyHintsFor`). */
  keys?: boolean;
  onChange: (value: string) => void;
  onKeyDown?: (event: KeyboardEvent<HTMLElement>) => void;
  onSend: () => void;
  onRemove: () => void;
  onSettings?: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const mod = modKey(platform);
  // Why the pick could not be read stands under the words in the warning colour, with what the operator can do about it (Doop 리디자인 ② 7).
  const { reason = null, next } = update ? targetWords(update, t) : {};
  return (
    <>
      <DeskComposer
        value={draft}
        textRef={textRef}
        label={t("ask.label")}
        placeholder={t(talking ? "ask.placeholderNone" : "ask.placeholder")}
        target={update ? <TargetChip update={update} onRemove={onRemove} /> : null}
        inline
        focused
        waiting={waiting}
        held={held || waiting}
        notice={notice ?? (reason ? <PickTrouble reason={reason} next={next} onSettings={onSettings} /> : null)}
        hint={hint}
        onChange={(value) => onChange(value)}
        onKeyDown={onKeyDown}
        onSend={onSend}
      />
      {keys ? (
        <p className="flex flex-wrap items-center gap-x-md gap-y-xxs px-xs pb-xxs text-caption text-muted-foreground" data-ask-keys="true">
          <AskKeyHint keycap="Enter">{t("ask.keys.send")}</AskKeyHint>
          <AskKeyHint keycap={`${mod} Enter`}>{t("ask.keys.open")}</AskKeyHint>
          <AskKeyHint keycap="Esc">{t("ask.keys.hide")}</AskKeyHint>
        </p>
      ) : null}
    </>
  );
}

function AskKeyHint({ keycap, children }: { keycap: string; children: ReactNode }) {
  return <span className="flex items-center gap-[calc(var(--spacing-xs)+var(--size-hairline))]"><Kbd className="text-micro font-normal text-muted-foreground">{keycap}</Kbd>{children}</span>;
}

/** Why the pick could not be read, and what to do about it: the settings open from here, and an area is dragged on the screen itself. */
function PickTrouble({ reason, next, onSettings }: { reason: string; next?: "settings" | "drag"; onSettings?: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <span className="flex flex-wrap items-center gap-x-[calc(var(--spacing-xs)+var(--spacing-xxs))]">
      {reason}
      {next ? <span aria-hidden="true" className="text-muted-foreground">·</span> : null}
      {next === "settings" ? <Button variant="text" size="inline" className="text-caption leading-[calc(16/12)] text-foreground underline decoration-input underline-offset-2" onClick={onSettings} data-ask-settings="true">{t("ask.target.permissionOpen")}</Button> : null}
      {next === "drag" ? <span className="text-foreground" data-ask-drag="true">{t("ask.target.dragInstead")}</span> : null}
    </span>
  );
}

/**
 * The picked window, region or element in the box, on one line (E1, I4, Doop 리디자인 ②): a small window with its part marked,
 * `<앱> · 창`, `<앱> · 고른 영역` or `<앱> · <요소>`, what was read (a spinner while it reads, a warning when nothing could be), and
 * × to send without it.
 */
function TargetChip({ update, onRemove }: { update: AskUpdate; onRemove: () => void }) {
  const { t } = useInterfaceTranslation();
  const { name, detail, failed = false } = targetWords(update, t);
  return (
    <span className="flex h-(--size-control) min-w-0 max-w-full items-center gap-[calc(var(--spacing-xs)+var(--spacing-xxs))] rounded-sm bg-secondary pr-[calc(var(--spacing-xs)-var(--size-hairline))] pl-xs text-caption inset-ring inset-ring-hairline" data-ask-target={update.target.kind} data-ask-target-state={update.state}>
      <PickMark part={update.target.kind !== "window"} />
      <span className="min-w-0 shrink truncate font-medium text-foreground" data-ask-target-name="true">{name}</span>
      {update.state === "reading" ? <LoaderCircleIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground motion-safe:animate-spin" /> : failed ? <TriangleAlertIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-warning" /> : null}
      <span className={cn("min-w-0 shrink-[2] truncate", failed ? "text-warning" : "text-muted-foreground")} data-ask-target-detail="true">{detail}</span>
      <Button variant="row-action" size="icon-xs" className="size-(--size-icon-lg) shrink-0" aria-label={t("ask.target.remove", { name })} onClick={onRemove} data-ask-target-remove="true"><XIcon /></Button>
    </span>
  );
}

/** A window drawn small, its title bar and two lines, with a dashed box over them when a part of it was picked. */
function PickMark({ part }: { part: boolean }) {
  return (
    <svg aria-hidden="true" viewBox="0 0 26 18" className="h-(--size-keycap-height) w-[calc(var(--size-control)-var(--spacing-xxs))] shrink-0">
      <rect width="26" height="18" rx="3" className="fill-raised" />
      <path d="M0 4V3a3 3 0 0 1 3-3h20a3 3 0 0 1 3 3v1z" className="fill-border" />
      <rect x="0.5" y="0.5" width="25" height="17" rx="2.5" fill="none" className="stroke-border" />
      <rect x="4" y="8" width="12" height="2" rx="1" className="fill-lineage-rail" />
      <rect x="4" y="12" width="16" height="2" rx="1" className="fill-lineage-rail" />
      {part ? <rect x="3.5" y="6.5" width="17" height="8" rx="0.5" fill="none" strokeDasharray="3 2" className="stroke-primary" /> : null}
    </svg>
  );
}

/** An answer that has not begun, which the dots stand for. */
const NOT_BEGUN: DeskLiveAnswer = { text: "", lines: [], cut: 0, mentions: [], missions: [] };

/**
 * The hotkey conversation from the first message this press sent into it (E1), or from the bot's last answer (`since`
 * null), its answer being written included and a message that waits for the turn before it.
 */
function AskConversation({ row, since: given, dispatch, press, onOpenHide }: { row: DeskThreadRow; since: number | null; dispatch: RefObject<DispatchFn | null>; press: string | null; onOpenHide: () => void }) {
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
  const last = pageItems?.findLast((item) => item.kind === "reply")?.id ?? null;
  // The last answer is the one that was last when the × was pressed; what comes after it follows it.
  const [from, setFrom] = useState<number | null>(given);
  if (from === null && last !== null) setFrom(last);
  const since = from ?? last ?? Infinity;
  const queued = read.page?.queued;
  const items = useMemo<DeskItem[]>(
    () => [
      ...(pageItems ?? []).filter((item) => item.id >= since),
      ...(queued ?? []).filter((one) => one.id >= since).map((one) => ({ kind: "user" as const, id: one.id, text: one.text, at_ms: one.at_ms, mentions: one.mentions, attachments: one.attachments })),
    ],
    [pageItems, queued, since],
  );
  const head = read.page?.head;
  const first = head && head.item >= since ? { item: head.item, text: head.text, mentions: head.mentions, attachments: head.attachments, at_ms: head.at_unix_ms, replies: row.replies, author: row.opener } : null;
  // Read only once its page holds what this window sent, so a page that failed or came late is never read for it.
  const drawn = read.state === "ready" && (first !== null || items.length > 0);
  useShownHere(dispatch, drawn ? row.number : null, press);
  const asks = items.some((item) => item.kind === "approval" && item.state === "waiting");
  // A message just sent is thought about from the moment it stands here, before the core says its turn began.
  const unanswered = (items.at(-1)?.kind ?? (first ? "user" : null)) === "user" && row.blocked === null;
  const working = useMemo(() => threadTurnLine(liveTurn, row, asks, read.page?.queued[0]?.at_ms ?? null) ?? (unanswered && !asks ? { phase: "thinking" as const, since: null } : null), [liveTurn, row, asks, read.page, unanswered]);
  const liveAnswer = useMemo<DeskLiveAnswer | null>(() => (liveTurn ? { text: liveTurn.text, lines: liveTurn.lines, cut: liveTurn.lines_cut, compactions: liveTurn.compactions, mentions: liveTurn.mentions, missions: liveTurn.missions, automations: liveTurn.automations } : working ? NOT_BEGUN : null), [liveTurn, working]);
  const face = rowBotFace(row, desk);
  const writer = useMemo(() => ({ face, name: face.name || t("desk.name"), agent: read.page?.agent ?? row.agent }), [face, read.page?.agent, row.agent, t]);
  const scroller = useRef<HTMLDivElement>(null);
  useConversationFoot(scroller, `ask:${row.number}`, true);
  // The bot's question is answered here as in its thread, a reply that answers that card; anything else a press would
  // open is Hide's, which comes forward on this conversation (review S9).
  const actions: DeskChatActions = {
    onAsk: async (card, text, way) => {
      const answer = await callDeskThreads({ send: { thread: row.number, text, mentions: [], ask: card, way } });
      return answer.ok;
    },
    onCopy: (text, what) => browserClipboard((message) => useShellStore.getState().noteDiagnostic(message)).write(text, what),
    onMention: onOpenHide,
    onOpen: onOpenHide,
    onAnswer: onOpenHide,
    onCancel: onOpenHide,
    onRequeue: onOpenHide,
    onRetry: onOpenHide,
    onMission: onOpenHide,
    onAutomation: onOpenHide,
    onHanded: onOpenHide,
  };
  return (
    <div ref={scroller} className="min-h-0 flex-1 overflow-y-auto px-xs pt-sm pb-xs" data-ask-conversation={row.number}>
      <DeskChat size="window" items={items} first={first} jobs={cards} agents={desk?.agents ?? []} live={liveAnswer} working={working} bot={writer} {...actions} />
    </div>
  );
}
