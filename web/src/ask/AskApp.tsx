// The small window of Ask with a hotkey (UI_BEHAVIOR, Ask with a hotkey;
// mission-156, E1 and E2): the shell's own page loaded with `?ask=1`, on a
// connection of its own to this machine's Hide. The box has the keyboard from
// the press, with the card folded (nothing drawn) until the operator picks
// something or types; the pick stands in it as its chip; Enter sends to the
// default bot's hotkey conversation and the answer reads here, ⌘Enter sends
// and opens that conversation in Hide, Esc hides the window. The host
// (`window.hideAsk`) owns the pick and the window; the core owns the
// conversation, which this page only reads. The system window is see-through:
// its card, corners, edge and shadow are drawn here (Doop 리디자인 ②).

import { TriangleAlertIcon, XIcon } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { useAppearance } from "../appearance";
import { stageDeskFiles } from "../attachments";
import { browserClipboard } from "../clipboard";
import { Button } from "../components/ui/button";
import { Kbd } from "../components/ui/kbd";
import { DeskChat, PickedPicture, type DeskChatActions, type DeskLiveAnswer } from "../components/desk/desk-chat";
import { DeskComposer, WaitRing } from "../components/desk/desk-composer";
import { useDeskThreadPage } from "../components/desk/desk-thread-panel";
import { laneCards, threadTurnLine } from "../desk";
import { rowBotFace } from "../deskBots";
import { DEFAULT_BOT } from "../deskRoom";
import { callDeskThreads, configureDeskThreadCalls } from "../deskThreadCall";
import { configureFileBytes } from "../fileBytes";
import { resendKey, STAGE_LOST } from "../resendKey";
import { sourceRow } from "../deskThreads";
import { ASK_WINDOW, type AskPicked, type AskUpdate, type CardBox, type HideAskBridge } from "../hostAsk";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { deskSendRefusal } from "../deskBox";
import type { DeskItem, DeskJob, DeskThreadRow } from "../snapshot";
import { useShellStore } from "../store";
import { useConversationFoot } from "../useConversationFoot";
import { connectShell, type DispatchFn } from "../ws";
import { layoutBox } from "./layoutBox";
import { WindowCard } from "./WindowCard";
import { askCall, askKey, bundleFiles, keyHintsFor, lastAnswerStart, modKey, talkFrom, targetWords } from "./ask";

const NOTHING = () => undefined;

/** The page's own link to Hide: the shell's connection, which brings the store its snapshot, and the calls Hide Bot's threads and files ride on. */
export function useAskConnection(): RefObject<DispatchFn | null> {
  const dispatch = useRef<DispatchFn | null>(null);
  useEffect(() => {
    // The small window opens no room, so a thread a `window_call` names is not its to open (`onThreadCalled` absent).
    const session = connectShell({ onChunks: NOTHING, onCopy: NOTHING });
    dispatch.current = session.dispatch;
    const before = configureDeskThreadCalls(session.dispatch);
    // A message's picture, the pick that went with it, is read back from Hide as the main window reads it.
    configureFileBytes(session.dispatch);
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

/**
 * The newest update of the pick the host sent, one of an earlier press dropped, and the pick it is: each the operator
 * makes is a pick of its own (`AskUpdate.pick`), so a send waiting on one never goes with the next, however alike their
 * names (review round 2, S1).
 */
function useAskUpdate(bridge: HideAskBridge | null, onPress: () => void, onHostEnd: () => void, ending: RefObject<boolean>): AskUpdate | null {
  const [held, setHeld] = useState<AskUpdate | null>(null);
  const press = useRef(onPress);
  press.current = onPress;
  const hostEnd = useRef(onHostEnd);
  hostEnd.current = onHostEnd;
  useEffect(() => {
    if (!bridge) return;
    let before: AskUpdate | null = null;
    return bridge.onUpdate((next) => {
      if (next.session !== before?.session) press.current();
      // The pick ended without this page asking (the host's own Escape over it): the window is going (review round 2).
      else if (before?.picking && !next.picking) {
        if (ending.current) ending.current = false;
        else hostEnd.current();
      }
      before = next;
      setHeld(next);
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

const NO_NAMES: ReadonlyMap<number, string> = new Map();

export function AskApp({ bridge, platform }: { bridge: HideAskBridge | null; platform: string }) {
  const { t } = useInterfaceTranslation();
  const dispatch = useAskConnection();
  const known = useAppearance();
  const live = useShellStore((s) => s.connection === "live");
  const section = useShellStore((s) => s.deskThreads);
  const row = sourceRow(section, DEFAULT_BOT, "hotkey");
  const [draft, setDraft] = useState("");
  // The pick that goes with no message any more, and every one before it in its press: its chip's × was pressed, or a
  // message already took it. Another pick after it stands again.
  const [spent, setSpent] = useState<{ press: string; pick: number } | null>(null);
  // A send pressed while its pick is still being read, which goes once that pick's read ends (E1: nothing goes before a
  // send); a new press, another target or Esc drops it.
  const [pending, setPending] = useState<Pressed | null>(null);
  const [sending, setSending] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [shown, setShown] = useState<Shown | null>(null);
  // The keys under the box, for the first few presses only (mission-156 round 2).
  const [keys, setKeys] = useState(true);
  // What each message sent with a pick and no picture was about, by its item, which its bubble then says alone.
  const [named, setNamed] = useState<ReadonlyMap<number, string>>(NO_NAMES);
  // One key per thing sent, kept until the core took it, so a send asked again after a lost answer makes nothing twice
  // (review S10).
  const key = useRef(resendKey());
  const textRef = useRef<HTMLTextAreaElement>(null);
  const page = useRef<HTMLDivElement>(null);
  // This page asked the host to end the pick (a send went out), which its next update reports.
  const ending = useRef(false);
  const update = useAskUpdate(
    bridge,
    () => {
      setSpent(null);
      setNotice(null);
      // A press starts with its pick and an empty talk (Doop 리디자인 ② 1); the conversation goes on from its first send or the chip's ×.
      setShown(null);
      setNamed(NO_NAMES);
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
  const target = update?.target && !(update.session === spent?.press && update.pick <= spent.pick) ? (update as AskPicked) : null;
  // Nothing is picked yet: a question waits for the operator to point at what it is about.
  const choosing = update?.picking === true && update.state === "choosing";
  const folded = update?.folded === true;
  // While another region is dragged the pick before it is no longer the one in front: a send that waits on it, or whose
  // answer is still to come, is of a pick the operator has left.
  const pickKey = folded ? "folded" : target ? `${target.session}:${target.pick}` : null;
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
    const name = bundle ? targetWords(target!, t).name : null;
    const staged = bundle?.image ? stageDeskFiles(bundleFiles(bundle, name!)) : { request_id: "", stages: [] };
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
    // The conversation drawn here starts at this press's first message in it, again when a new conversation took the
    // place of the one shown (it was deleted); a press that came meanwhile keeps its empty talk.
    if (now.current.press === from.press) {
      if (name !== null && !bundle!.image && item != null) setNamed((all) => new Map(all).set(item, name));
      setShown((shownNow) => (shownNow?.thread === thread ? shownNow : { thread, since: item ?? null }));
    }
    // The window hid or a new press came while it was on its way: the press in front keeps its words, pick and window.
    if (!current) return;
    // Words typed while it was on its way stay.
    setDraft((words) => (words.trim() === pressed.text ? "" : words));
    if (target) setSpent({ press: target.session, pick: target.pick });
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
    // Words kept from an earlier press are shown before they go anywhere.
    if (folded) return bridge?.typed();
    if (choosing) return;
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

  // A press is drawn once its folded card is on the screen: the window, kept unseen until then, may show.
  const press = update?.session ?? null;
  useEffect(() => {
    if (press === null) return undefined;
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(() => bridge?.drawn(press));
    });
    return () => cancelAnimationFrame(frame);
  }, [bridge, press]);
  // The caret is in the box as the card unfolds, for each pick.
  useEffect(() => {
    if (!folded) textRef.current?.focus();
  }, [folded, pickKey]);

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

  // The window's height follows the card's, which takes the height of all it holds up to its own cap whatever room the
  // window has now, so an answer makes the window grow rather than scroll in the height it had (verify round 1, finding 1).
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
        const { height } = layoutBox(element);
        if (height === asked) return;
        asked = height;
        bridge.setHeight(height);
      });
    };
    const resized = new ResizeObserver(measure);
    resized.observe(element);
    measure();
    return () => {
      cancelAnimationFrame(frame);
      resized.disconnect();
    };
  }, [bridge]);

  return (
    <AskCard cardRef={page} platform={platform} known={known} folded={folded} maxHeight={update?.maxHeight} onCard={(box) => bridge?.card(box)}>
      {row && shown?.thread === row.number ? <AskConversation key={row.number} row={row} since={shown.since} named={named} dispatch={dispatch} press={press} onOpenHide={() => void openHide()} /> : null}
      <AskBox
        update={target}
        draft={draft}
        platform={platform}
        textRef={textRef}
        talking={drawn !== null}
        waiting={sending || pending !== null}
        held={!live}
        notice={notice}
        hint={pending ? t("ask.waiting") : choosing ? t("ask.pickFirst") : !live ? t("ask.connecting") : null}
        keys={keys}
        onChange={(words) => {
          setDraft(words);
          if (folded) bridge?.typed();
        }}
        onKeyDown={onKeyDown}
        onSend={() => send(false)}
        onRemove={() => {
          if (!target) return;
          setSpent({ press: target.session, pick: target.pick });
          if (row) setShown((now) => now ?? { thread: row.number, since: null });
        }}
        onSettings={() => bridge?.openSettings()}
      />
    </AskCard>
  );
}

/**
 * The small window's card (`WindowCard`), drawn once Hide's appearance is known, and unfolding from where Hide's face
 * stood each time it stops being folded; its box keeps the keyboard all along. Drawn alone by the gallery.
 */
export function AskCard({ platform, known = true, folded = false, cardRef, maxHeight = ASK_WINDOW.maxHeight, onCard, children }: { platform: string; known?: boolean; folded?: boolean; cardRef?: RefObject<HTMLDivElement | null>; /** The host's, for the display the card stands on. */ maxHeight?: number; onCard?: (box: CardBox) => void; children: ReactNode }) {
  return <WindowCard platform={platform} className={!known || folded ? "opacity-0" : "origin-top-left motion-safe:animate-ask-unfold"} cardRef={cardRef} cardClass="flex-col gap-sm p-sm" maxHeight={maxHeight} onCard={onCard}>{children}</WindowCard>;
}

/**
 * The small window's box (E1): the pick as its chip, the words, and the keys under it; the page decides what a send and
 * a key do. Drawn alone by the gallery.
 */
export function AskBox({ update, draft, platform, textRef, talking = false, waiting = false, held = false, notice = null, hint = null, keys = true, onChange, onKeyDown, onSend, onRemove, onSettings }: {
  update: AskPicked | null;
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
          {update?.picking ? <span data-ask-again="true">{t("ask.keys.again")}</span> : null}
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

/** The chip's × on the corner of its picture, opaque since a picture is of any colour. */
const ON_PICTURE = "absolute -top-xs -right-xs rounded-full border border-border bg-raised hover:bg-raised";

/**
 * The picked window, region or element in the box (E1, I4; operator 2026-12-15): the picture the press
 * took of it, with `읽는 중` beside it while its text is read, and under it the app's icon, when the system gave one, its
 * name (`<앱> · 창`, `<앱> · 고른 영역`, `<앱> · <요소>`) and what was read; × sends without it. With no picture the name stands alone.
 */
function TargetChip({ update, onRemove }: { update: AskPicked; onRemove: () => void }) {
  const { t } = useInterfaceTranslation();
  const { name, detail, failed = false } = targetWords(update, t);
  const image = update.bundle?.image ?? update.preview;
  const data = { "data-ask-target": update.target.kind, "data-ask-target-state": update.state };
  const said = (
    <>
      {update.icon ? <img src={update.icon} alt="" className="size-(--size-icon) shrink-0" data-ask-target-icon="true" /> : null}
      <span className="min-w-0 shrink truncate font-medium text-foreground" data-ask-target-name="true">{name}</span>
    </>
  );
  const read = (
    <span className={cn("flex min-w-0 shrink-[2] items-center gap-[calc(var(--spacing-xs)+var(--spacing-xxs))]", failed ? "text-warning" : "text-muted-foreground")}>
      {update.state === "reading" ? <WaitRing className="size-[calc(var(--size-icon-sm)-var(--spacing-xxs))] border-t-muted-foreground" /> : failed ? <TriangleAlertIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" /> : null}
      <span className="min-w-0 truncate" data-ask-target-detail="true">{detail}</span>
    </span>
  );
  const remove = (className: string) => <Button variant="row-action" size="icon-xs" className={cn("size-(--size-icon-lg) shrink-0", className)} aria-label={t("ask.target.remove", { name })} onClick={onRemove} data-ask-target-remove="true"><XIcon /></Button>;
  if (!image) {
    return (
      <span className="flex h-(--size-control) min-w-0 max-w-full items-center gap-[calc(var(--spacing-xs)+var(--spacing-xxs))] rounded-sm bg-secondary pr-[calc(var(--spacing-xs)-var(--size-hairline))] pl-sm text-caption inset-ring inset-ring-hairline" {...data}>
        {said}
        {read}
        {remove("")}
      </span>
    );
  }
  return (
    <span className="flex min-w-0 max-w-full flex-col gap-xs pt-xs pl-xs text-caption" {...data}>
      <span className="flex min-w-0 items-center gap-md">
        <span className="relative flex min-w-0">
          <PickedPicture src={`data:${image.mime};base64,${image.data}`} />
          {remove(ON_PICTURE)}
        </span>
        {update.state === "reading" ? read : null}
      </span>
      <span className="flex min-w-0 items-center gap-[calc(var(--spacing-xs)+var(--spacing-xxs))]">
        {said}
        {update.state === "reading" ? null : read}
      </span>
    </span>
  );
}

const NO_ITEMS: readonly DeskItem[] = [];
/** An answer that has not begun, which the dots stand for. */
const NOT_BEGUN: DeskLiveAnswer = { text: "", lines: [], cut: 0, mentions: [], missions: [] };

/**
 * The hotkey conversation from the first message this press sent into it (E1), or from the bot's last answer (`since`
 * null), its answer being written included and a message that waits for the turn before it.
 */
function AskConversation({ row, since: given, named, dispatch, press, onOpenHide }: { row: DeskThreadRow; since: number | null; named: ReadonlyMap<number, string>; dispatch: RefObject<DispatchFn | null>; press: string | null; onOpenHide: () => void }) {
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
  const head = read.page?.head;
  const all = useMemo<DeskItem[]>(
    // A message that waits for the turn before it stands after everything the page holds.
    () => [...(read.page?.items ?? []), ...(read.page?.queued ?? []).map((one) => ({ kind: "user" as const, id: one.id, text: one.text, at_ms: one.at_ms, mentions: one.mentions, attachments: one.attachments }))],
    [read.page],
  );
  // The bot's last answer is the one that was last when the × was pressed; what comes after it follows it.
  const [found, setFound] = useState<number | null>(given);
  if (found === null && head) setFound(lastAnswerStart(all, head.item));
  const talk = useMemo(() => (found === null ? null : talkFrom(all, head?.item ?? null, found)), [all, head, found]);
  const items = talk?.items ?? NO_ITEMS;
  const first = head && talk?.head ? { item: head.item, text: head.text, mentions: head.mentions, attachments: head.attachments, at_ms: head.at_unix_ms, replies: row.replies, author: row.opener } : null;
  // Read only once its page holds what this window sent, so a page that failed or came late is never read for it.
  const drawn = read.state === "ready" && (first !== null || items.length > 0);
  useShownHere(dispatch, drawn ? row.number : null, press);
  const asks = items.some((item) => item.kind === "approval" && item.state === "waiting");
  const working = useMemo(() => threadTurnLine(liveTurn, row, asks, read.page?.queued[0]?.at_ms ?? null), [liveTurn, row, asks, read.page]);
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
      <DeskChat size="window" named={named} items={items} first={first} jobs={cards} agents={desk?.agents ?? []} live={liveAnswer} working={working} bot={writer} {...actions} />
    </div>
  );
}
