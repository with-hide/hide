// The small window of Ask with a hotkey (UI_BEHAVIOR, Ask with a hotkey;
// Doop page `Hide & Peek 최종 UI (12-17)`, 02 A안): the shell's own page loaded
// with `?ask=1`, on a connection of its own to this machine's Hide. The box has
// the keyboard from the press, over the hotkey conversation as it stands; a
// pick stands in it as its chip, which looks as the pointer's label did; Enter
// sends to the default bot's hotkey conversation and the answer reads here,
// ⌘Enter sends and opens that conversation in Hide, Esc drops a pick and then
// hides the window. The host (`window.hideAsk`) owns the pick and the window;
// the core owns the conversation, which this page only reads. The system window
// is see-through: its card, corners, edge and shadow are drawn here. Its head is
// Hide's face and the conversation's name and a handle the window moves by,
// with the clock (the bot's past Hide & Peek conversations), + (a new one,
// ⌘N), ↗ (⌘Enter's open) and – (fold); a press continues the conversation
// that moved in the last 30 minutes, else starts a new one with a line to go
// back to it (Doop page `Hide & Peek 작은 창 · 이어지는 흐름`); the box is the
// bot room's own, its files included (the room's tray: paperclip, chips, drop
// and paste) and its mentions left out, with `앱 붙이기`, the paperclip and the
// room's agent bar under it. A link or a file the conversation names opens
// outside Hide: the small window has no Views to open it in.

import { ArrowLeftIcon, ArrowUpRightIcon, CrosshairIcon, HistoryIcon, MinusIcon, PlusIcon, TriangleAlertIcon, XIcon } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { agentProductName } from "../agentAdapters";
import { useAnswerTurn } from "../answerTurn";
import { useAppearance } from "../appearance";
import { createActions } from "../actions";
import { useDeskTyping } from "../deskTyping";
import { stageDeskFiles } from "../attachments";
import { FileDropZone } from "../components/desk/file-drop";
import { keepSent, useComposerTray, type ComposerTray } from "../deskComposer";
import { browserClipboard } from "../clipboard";
import { HideBotFace } from "../components/bot-mark";
import { Button } from "../components/ui/button";
import { Hint } from "../components/ui/tooltip";
import { DeskChat, PickedThumb, TalkSpeakingTurn, type DeskChatActions, type DeskLiveAnswer } from "../components/desk/desk-chat";
import { useTalkAnswers, type TalkSend } from "../voice/talk";
import { DeskAgentBar, DeskComposer, WaitRing } from "../components/desk/desk-composer";
import { workingWords } from "../components/desk/working-line";
import { useDeskThreadPage } from "../components/desk/desk-thread-panel";
import { laneCards, threadTurnLine } from "../desk";
import { rowBotFace } from "../deskBots";
import { DEFAULT_BOT } from "../deskRoom";
import { callDeskThreads, configureDeskThreadCalls } from "../deskThreadCall";
import { configureFileBytes } from "../fileBytes";
import { configureVoice } from "../voice/dictation";
import { resendKey, STAGE_LOST } from "../resendKey";
import { sourceRows, threadRow } from "../deskThreads";
import { agoText } from "../externalTools";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useMinuteClock } from "../components/elapsed";
import { ASK_DOING_MAX, ASK_WINDOW, type AskEdge, type AskPicked, type AskTail, type AskUpdate, type CardBox, type HideAskBridge } from "../hostAsk";
import { holdsCommandKey } from "../host";
import { useInterfaceTranslation } from "../i18n/translator";
import { LinkOpenContext, type LinkOpener } from "../linkOpen";
import { cn } from "../lib/utils";
import { deskSendRefusal } from "../deskBox";
import type { FoundAnswerPath } from "../answerPaths";
import type { DeskAttachment, DeskItem, DeskJob, DeskThreadAsk, DeskThreadPage, DeskThreadRow } from "../snapshot";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import { boxOf, EMPTY_BOX, givenBack } from "../deskBoxes";
import { useConversationFoot } from "../useConversationFoot";
import { connectShell, type DispatchFn } from "../ws";
import { layoutBox } from "./layoutBox";
import { WindowCard } from "./WindowCard";
import { askCall, askKey, bundleFiles, hotkeyActivity, lastExchangeStart, modKey, pressTalk, talkAbout, talkFrom, targetWords, type AskPick, type AskTalk } from "./ask";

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
    // Dictation in the box speaks to this machine's daemon on this page's own connection (`voice/dictation.ts`).
    const voiceBefore = configureVoice({ events: createActions(session.dispatch), sendAudio: session.sendBinary });
    return () => {
      dispatch.current = null;
      configureVoice(voiceBefore);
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
 * names (review round 2, S1). A pick that ends (Esc, `앱 붙이기`, a send) leaves the window as it stands.
 */
function useAskUpdate(bridge: HideAskBridge | null, onPress: () => void): AskUpdate | null {
  const [held, setHeld] = useState<AskUpdate | null>(null);
  const press = useRef(onPress);
  press.current = onPress;
  useEffect(() => {
    if (!bridge) return;
    let before: AskUpdate | null = null;
    return bridge.onUpdate((next) => {
      if (next.session !== before?.session) press.current();
      before = next;
      setHeld(next);
    });
  }, [bridge]);
  return held;
}

/** The files a send carries from the box's tray, read when it was pressed. */
type Outgoing = NonNullable<ReturnType<ComposerTray["outgoing"]>>;

/** What one send carries, fixed when it was pressed (review S1): the conversation, the words, the files, the pick it goes with (or none), Hide opened after. */
type Pressed = { /** The conversation it continues; null starts a new one. */ thread: number | null; text: string; /** The tray's files at Enter, which go with the words; none but the pick's picture otherwise. */ files: Outgoing; /** The files ■ gave back, sent again by their paths. */ kept: readonly DeskAttachment[]; pick: string | null; open: boolean; /** What the bar showed at Enter, which the message runs on even when it waits for a read; null when nothing was read to show yet. */ agent: AskPick | null; /** How many times the words had been edited at Enter (`edits`). */ edits: number; /** Talk mode's turn: its words alone, the box's words and files left as they are. */ spoken?: boolean; /** Whether its words left the box with it, for a press staged again. */ took?: boolean };

const NO_NAMES: ReadonlyMap<number, string> = new Map();

/** Where ■ leaves the words of a new conversation's first message, which leaves with that message (`deskStop`). */
const NEW_TALK_BOX = "ask:new";

export function AskApp({ bridge, platform }: { bridge: HideAskBridge | null; platform: string }) {
  const { t } = useInterfaceTranslation();
  const dispatch = useAskConnection();
  const known = useAppearance();
  const live = useShellStore((s) => s.connection === "live");
  const section = useShellStore((s) => s.deskThreads);
  // The bot's Hide & Peek conversations, the one that moved last first, and the one the window shows (operator decision
  // 2026-12-17): none is a new conversation, which its first message makes.
  const rows = useMemo(() => sourceRows(section, DEFAULT_BOT, "hotkey"), [section]);
  const rowsNow = useRef(rows);
  rowsNow.current = rows;
  const [talk, setTalk] = useState<AskTalk>({ thread: null, previous: null });
  const row = talk.thread === null ? null : threadRow(talk.thread, section);
  const [listing, setListing] = useState(false);
  // The window went away since the last press (hidden, folded): the next press opens the conversation by the 30-minute rule.
  const awayNow = useRef(true);
  const [visible, setVisible] = useState(typeof document === "undefined" || document.visibilityState === "visible");
  useEffect(() => {
    const seen = () => setVisible(document.visibilityState === "visible");
    document.addEventListener("visibilitychange", seen);
    return () => document.removeEventListener("visibilitychange", seen);
  }, []);
  const hotkeyPick = useHotkeyPick(row, visible, live, dispatch);
  const [draft, setDraft] = useState("");
  // Files go with the words as from the bot room's box, by its own tray: the paperclip, a drop or a paste.
  const tray = useComposerTray();
  // The box is its conversation's, as each of the room's is (`boxOf`): words a stopped answer gives back (`deskStop`)
  // land there and stand before what was typed since, as in the room (operator, 2026-12-18).
  const boxKey = row ? boxOf(section, row.number) : NEW_TALK_BOX;
  const given = useUiStore((s) => s.deskBoxes[boxKey]);
  // The files that came back with them, which Hide holds and the next message carries by their paths.
  const [kept, setKept] = useState<readonly DeskAttachment[]>([]);
  useEffect(() => {
    if (!given || (given.draft.text === "" && given.kept.length === 0)) return;
    useUiStore.getState().setDeskBox(boxKey, { draft: EMPTY_BOX.draft, kept: [] });
    setKept((files) => [...given.kept, ...files]);
    if (given.draft.text !== "") setDraft((words) => givenBack({ text: words, mentions: [] }, given.draft, "before").text);
  }, [boxKey, given]);
  // How many times the operator edited the words: words not edited since a send was pressed are that message's.
  const edits = useRef(0);
  // The pick that goes with no message any more, and every one before it in its press: its chip's × was pressed, or a
  // message already took it. Another pick after it stands again.
  const [spent, setSpent] = useState<{ press: string; pick: number } | null>(null);
  // A send pressed while its pick is still being read, which goes once that pick's read ends (E1: nothing goes before a
  // send); a new press, another target or Esc drops it.
  const [pending, setPending] = useState<Pressed | null>(null);
  const [sending, setSending] = useState(false);
  // The words of a send on its way, which left the box with it.
  const [going, setGoing] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  // What each message sent with a pick and no picture was about, by its item, which its bubble then says alone.
  const [named, setNamed] = useState<ReadonlyMap<number, string>>(NO_NAMES);
  // One key per thing sent, kept until the core took it, so a send asked again after a lost answer makes nothing twice
  // (review S10).
  const key = useRef(resendKey());
  const textRef = useRef<HTMLTextAreaElement>(null);
  const page = useRef<HTMLDivElement>(null);
  // A press keeps the conversation as it stands and the words typed (Doop `Hide & Peek 최종 UI`, 02 ①): the box has the
  // keyboard at once, and a notice of an earlier press goes.
  const update = useAskUpdate(bridge, () => {
    setSpent(null);
    setNotice(null);
    if (awayNow.current) {
      setTalk(pressTalk(rowsNow.current, Date.now()));
      setListing(false);
    }
    awayNow.current = false;
    requestAnimationFrame(() => textRef.current?.focus());
  });
  // `작은 창에서 이어가기` in Hide's window: this conversation from now, whatever a press would open.
  useEffect(
    () =>
      bridge?.onContinue((thread) => {
        awayNow.current = false;
        setTalk({ thread, previous: null });
        setListing(false);
      }),
    [bridge],
  );
  // `+` and ⌘N: a new conversation, with the one shown to go back to.
  const newTalk = () => {
    setTalk((now) => (now.thread === null ? now : { thread: null, previous: { thread: now.thread, just: true } }));
    setListing(false);
    requestAnimationFrame(() => textRef.current?.focus());
  };
  const continueTalk = (thread: number) => {
    setTalk({ thread, previous: null });
    setListing(false);
    requestAnimationFrame(() => textRef.current?.focus());
  };
  const picking = update?.picking === true;
  const target = update?.target && !(update.session === spent?.press && update.pick <= spent.pick) ? (update as AskPicked) : null;
  // Nothing is picked yet: words sent now go alone, until a click or a drag picks what they are about.
  const choosing = update?.picking === true && update.state === "choosing";
  const folded = update?.folded === true;
  // While nothing is picked yet the press's own pick number stands for it, so a click or a drag moves it on.
  const pickKey = target ? `${target.session}:${target.pick}` : choosing && !folded && update ? `${update.session}:${update.pick}` : null;
  // The press and the pick the window shows now and how many times it hid, read when a send's answer comes: an answer
  // to a send from before any of them moved touches nothing of what is in front (review S1).
  const now = useRef<{ press: string | null; pick: string | null; hid: number }>({ press: null, pick: null, hid: 0 });
  now.current.press = update?.session ?? null;
  // A drag that began has its number and no target yet.
  now.current.pick = `${pickKey}/${update?.pick ?? 0}`;
  // The window hid, by Esc here or the host's own: a send waiting on the pick goes nowhere.
  useEffect(() => {
    const hidden = () => {
      if (document.visibilityState !== "hidden") return;
      now.current.hid += 1;
      awayNow.current = true;
      setPending(null);
    };
    document.addEventListener("visibilitychange", hidden);
    return () => document.removeEventListener("visibilitychange", hidden);
  }, []);

  // A waiting send whose pick is no longer the box's (a new press, another target picked, the chip's ×) is dropped.
  useEffect(() => {
    if (pending && pending.pick !== pickKey) setPending(null);
  }, [pending, pickKey]);

  /** Gives a refused send its words back in the box of its own conversation, before what was typed there since, as ■ does. */
  const giveBack = ({ thread, text }: Pressed) => {
    const ui = useUiStore.getState();
    const own = thread === null ? NEW_TALK_BOX : boxOf(section, thread);
    ui.setDeskBox(own, { draft: givenBack(ui.deskBoxes[own]?.draft ?? EMPTY_BOX.draft, { text, mentions: [] }, "before") });
  };
  /** Sends what was pressed; whether the core took it. */
  const go = async (pressed: Pressed, retried = false, from = { ...now.current }): Promise<boolean> => {
    setPending(null);
    setSending(true);
    setNotice(null);
    const bundle = target?.state === "ready" ? target.bundle : null;
    const name = bundle ? targetWords(target!, t).name : null;
    // The pick's picture and the tray's files are staged together, the picture first, as the room stages a message's files.
    const shots = bundle?.image ? bundleFiles(bundle, name!) : [];
    const all = [...shots, ...pressed.files.map(({ name: file, bytes }) => ({ name: file, bytes }))];
    const staged = all.length > 0 ? stageDeskFiles(all) : { request_id: "", stages: [] };
    if (staged === null || "refused" in staged) {
      setSending(false);
      setGoing("");
      if (pressed.took) giveBack(pressed);
      setNotice(t("ask.refused", { reason: staged === null ? t("ask.connecting") : staged.refused }));
      return false;
    }
    // The sent bubble draws each file of the tray as the room's does (`keepSent`).
    pressed.files.forEach((file, at) => keepSent(staged.stages[shots.length + at]!, file.name, file.image));
    // The same words with the same pick and files are the same thing sent, Enter or ⌘Enter; another pick is another (review S10).
    const intent = key.current.of(JSON.stringify([pressed.thread, pressed.text, pressed.pick, pressed.agent, pressed.files.map((file) => file.id), pressed.kept.map((file) => file.path)]));
    // The words leave the box as they go, wherever the window is now (hidden, back beside the desk Hide with no pick, on
    // another pick), so nothing sends them a second time and what is typed until the answer comes is the next message's. A
    // spoken turn never was the box's words, and one that waited on its pick's read leaves words changed since.
    const took = pressed.took ?? (!pressed.spoken && (edits.current === pressed.edits || draft.trim() === pressed.text));
    if (took && !retried) {
      setDraft("");
      setGoing(pressed.text);
    }
    const spoken = pressed.spoken === true && useShellStore.getState().desk?.spoken_posts === true;
    const answer = await callDeskThreads(askCall({ bot: DEFAULT_BOT, thread: pressed.thread, text: pressed.text, bundle, stages: staged.stages, kept: pressed.kept.map((file) => file.path), intent, open: pressed.open, pick: pressed.agent, spoken }));
    // Hided let its staging go (a restart): the same picture is staged again and goes with the same key, once.
    if (!answer.ok && answer.code === STAGE_LOST && all.length > 0 && !retried) return go({ ...pressed, took }, true, from);
    setSending(false);
    setGoing("");
    const same = now.current.press === from.press && now.current.pick === from.pick;
    const shownStill = same && now.current.hid === from.hid;
    const untouched = edits.current === pressed.edits;
    if (!answer.ok) {
      if (took) giveBack(pressed);
      if (same || (untouched && now.current.press === from.press)) setNotice(deskSendRefusal(answer.code, pressed.agent?.agent ?? row?.agent ?? null, t));
      return false;
    }
    key.current.taken();
    // The files that went leave the tray, wherever the window is now; files added since stay.
    for (const file of pressed.files) tray.remove(file.id);
    setKept((files) => files.filter((file) => !pressed.kept.includes(file)));
    const { thread: answered, item } = answer.value as { thread: number; item?: number | null };
    // A new conversation is the thread its first message made, wherever the window is now, unless another was chosen since.
    if (pressed.thread === null) setTalk((shown) => (shown.thread === null ? { thread: answered, previous: null } : shown));
    // A message sent with a pick that had no picture says what it was about in its bubble.
    if (name !== null && !bundle!.image && item != null) setNamed((all) => new Map(all).set(item, name));
    // A new press or another pick came while it was on its way: the press in front keeps its pick. A talk goes on over
    // the picked area as it stands, so the person can pick another while talking.
    if (!same || pressed.spoken) return true;
    if (target) setSpent({ press: target.session, pick: target.pick });
    // The window hid meanwhile: it stays as the operator left it.
    if (!shownStill) return true;
    bridge?.endPicking();
    // A main window open now comes to the conversation by the `window_call` the send made; with none, the host opens one.
    // The small window folds into the desk Hide as that window takes the keyboard (the host's `otherWindowFocused`).
    if (pressed.open) bridge?.openHide();
    return true;
  };
  /**
   * Talk mode's turn (`talk.ts`): its words go to the conversation shown, over what is picked now, as Enter would send
   * them; while a drag picks another area or the last send is on its way, the turn waits (`later`) and talk offers it again.
   */
  const talkSend = async (text: string): Promise<"taken" | "refused" | "later"> => {
    if (folded || sending) return "later";
    return (await go({ thread: talk.thread, text, files: [], kept: [], pick: pickKey, open: false, agent: hotkeyPick.pick, edits: edits.current, spoken: true })) ? "taken" : "refused";
  };
  // What a press inside the conversation would open is Hide's: the windows of this machine come forward on that
  // conversation by its number (a window open on another thread since included), the host shows one when none is open,
  // and the small window folds into the desk Hide as that window takes the keyboard (the host's `otherWindowFocused`).
  // Only the conversation drawn here is opened, and only once the core took its number (it may have left): a refusal
  // keeps the window and says why (review round 2, S13). The core also moves the bot's kept side to it, so a main window
  // the host makes now lands on it.
  const drawn = row?.number ?? null;
  const openHide = async (thread: number | null = drawn) => {
    if (thread === null) return;
    const from = { ...now.current };
    const answer = await callDeskThreads({ open: { thread } });
    // The window hid, a new press or another read came while it was on its way: what is in front stays as it is.
    if (now.current.press !== from.press || now.current.pick !== from.pick || now.current.hid !== from.hid) return;
    if (!answer.ok) return setNotice(deskSendRefusal(answer.code, row?.agent ?? null, t));
    bridge?.openHide();
  };
  const send = (open: boolean) => {
    // A drag under way folds the card: nothing goes before what it picks shows.
    if (folded) return;
    const text = draft.trim();
    // Files still read in, or past a cap, hold the send, as in the room's box.
    const files = tray.outgoing();
    if (files === null) return;
    // ⌘Enter on an empty box sends nothing; with a conversation drawn here it opens that conversation in Hide (verify
    // round 1, finding 4), as Enter on an empty box does nothing at all.
    const empty = text === "" && files.length === 0 && kept.length === 0;
    if (empty && open && drawn !== null && !sending) return void openHide();
    if (empty || sending) return;
    const pressed = { thread: talk.thread, text, files, kept, pick: pickKey, open, agent: hotkeyPick.pick, edits: edits.current };
    if (target?.state === "reading") return setPending(pressed);
    void go(pressed);
  };
  // Pressed before the conversation was first read, it goes on what that read shows, never on a choice made after it.
  useEffect(() => {
    if (pending && pending.agent === null && hotkeyPick.kept !== null) setPending({ ...pending, agent: hotkeyPick.kept });
  }, [pending, hotkeyPick.kept]);
  // A send pressed while its pick was read goes as soon as that read ends, read or failed.
  useEffect(() => {
    if (pending && !sending && pending.pick === pickKey && target !== null && target.state !== "reading") void go({ ...pending, agent: pending.agent ?? hotkeyPick.kept });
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

  // The window goes, folded into the desk Hide (`–`, Esc): it shows the conversation no more.
  const away = (how: "fold" | "close") => {
    now.current.hid += 1;
    awayNow.current = true;
    setPending(null);
    dispatch.current?.({ schema_version: 2, kind: "window_thread", payload: { thread: null } });
    if (how === "fold") bridge?.fold();
    else bridge?.close();
  };
  // Esc backs out one layer, then hides (operator decision, 2026-12-18): it closes the list of past conversations first,
  // wherever the keyboard is in the window; else it drops what is picked, picking going on, as the host's own Escape over
  // the pick does; else the window folds into the desk Hide, the work going on. It never stops, wherever the keyboard is:
  // in a floating window Esc reads as "put it away", and putting it away must never cost the work, so only the box's ■
  // stops the bot.
  const escape = () => {
    if (listing) return setListing(false);
    if (picking && target) return setSpent({ press: target.session, pick: target.pick });
    away("fold");
  };
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    const meaning = askKey(event.nativeEvent, platform);
    if (meaning === null) return;
    event.preventDefault();
    if (meaning === "new") return newTalk();
    if (meaning === "close") return escape();
    if (meaning === "fold") return away("fold");
    send(true);
  };
  // The conversation pressed takes the keyboard out of the box: Esc there is the window's, unless a menu over the window
  // (outside the card, as its pop-overs are drawn) takes it first.
  const escapeRef = useRef(escape);
  const awayRef = useRef(away);
  useEffect(() => {
    escapeRef.current = escape;
    awayRef.current = away;
  });
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      const meaning = event.defaultPrevented ? null : askKey(event, platform);
      if (meaning !== "close" && meaning !== "fold") return;
      const at = event.target instanceof Node ? event.target : null;
      if (at !== document.body && !(at && page.current?.contains(at))) return;
      event.preventDefault();
      if (meaning === "fold") return awayRef.current("fold");
      escapeRef.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [platform]);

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

  // Written in, the hotkey conversation's own box opens its agent ahead of the message (the room box's way, `desk_typing`):
  // nothing of the words or the pick goes before Enter, and the box hid, emptied or its agent moved lets it go.
  const actions = useMemo(() => createActions((event) => dispatch.current?.(event)), [dispatch]);
  // Told only while the window is out and its bar shows what the conversation runs on now, which is what opens ahead:
  // another agent or profile opens at its message's own turn.
  const typed = useDeskTyping({ thread: row?.number ?? 0 }, draft || going, actions.deskTyping, visible && row !== null && live && hotkeyPick.runs);
  // A link the conversation names goes to the default browser and a file to its default app, as ⌘-click sends them
  // from Hide's window: the small window has no Views to open them in, and Hide's window coming forward would cover what
  // the operator asked over (operator 2026-12-18).
  const links = useMemo<LinkOpener>(() => ({ open: (url) => actions.openLink(url, true), modifier: holdsCommandKey }), [actions]);
  const openFile = (file: FoundAnswerPath) => bridge?.openPath(file.path);

  // Whether the conversation works and what it does in a few words, asks or holds an answer not read yet, which the desk
  // Hide shows by its pose and the bubble over it.
  const liveTurn = useShellStore((s) => (row ? (s.deskLive?.threads?.[String(row.number)] ?? null) : null));
  const asks = section?.asks ?? NO_ASKS;
  // The desk Hide shows every Hide & Peek conversation of the bot, the one shown first: one that works, asks or holds an
  // answer while another stands in the window still shows.
  // Its `보기` shows the conversation that asks, else the one that answered, wherever the window stood (review S1).
  const { working, asking, unread, about } = useMemo(() => {
    const each = [row, ...rows.filter((one) => one.number !== row?.number)].map((one) => ({ number: one?.number ?? null, ...hotkeyActivity(one, one !== null && one.number === row?.number && liveTurn !== null, asks) }));
    const asked = each.find((one) => one.asking !== null);
    const answered = each.find((one) => one.unread);
    return { working: each.some((one) => one.working), asking: asked?.asking ?? null, unread: answered !== undefined, about: (asked ?? answered)?.number ?? null };
  }, [row, rows, liveTurn, asks]);
  // Whether the conversation shown works on an answer or waits to: talk's bar says 답하는 중 then.
  const shownWorks = row !== null && hotkeyActivity(row, liveTurn !== null, asks).working;
  // The bot answers: the box's send becomes the room's ■, which ends that answer (`deskStop`); Esc never does here.
  const answering = liveTurn !== null;
  const turn = row ? threadTurnLine(liveTurn, row, asking !== null, null) : null;
  const doing = working && turn ? workingWords(t, turn.phase, turn.place, turn.line).slice(0, ASK_DOING_MAX) : null;
  // A conversation whose agent cannot take its messages now (signed out, off, not installed) says so under the box, as
  // the room's box does, with Hide's window, where the room offers the fix, a press away: a message that waits there
  // never waits unseen (engineering principle 10).
  const agents = useShellStore((s) => s.desk?.agents);
  const held = row?.blocked ? { blocked: row.blocked, agent: agents?.find((one) => one.id === row.agent)?.label ?? agentProductName(row.agent) ?? "" } : null;
  // Which thread's conversation it shows drawn, so the screen mini never asks again what this window asks already; none
  // while the list of past conversations stands in its place or the conversation's page is not drawn yet (review S2).
  const [thread, setThread] = useState<number | null>(null);
  // Whether the conversation drawn answers, from the last written word until its post is on the page (`AskConversation`).
  const [conversationBusy, setConversationBusy] = useState(false);
  // Whether a conversation is chosen here, drawn or not, which the size chosen by the window's edges stands for.
  const talking = talk.thread !== null;
  useEffect(() => {
    bridge?.activity({ working, doing, asking, unread, thread, about, talking });
  }, [bridge, working, doing, asking, unread, thread, about, talking]);

  return (
    <FileDropZone tray={tray} className="contents" data-ask-drop="true">
      <AskCard cardRef={page} platform={platform} known={known} folded={folded} picking={picking} tail={update?.tail ?? null} height={update?.height ?? null} onResize={(phase, edge) => bridge?.resize(phase, edge)} maxHeight={update?.maxHeight} onCard={(box) => bridge?.card(box)}>
        <AskHead platform={platform} title={row?.title || t("ask.keys.new")} listing={listing} canOpen={!sending && (draft.trim() !== "" || tray.files.length > 0 || drawn !== null)} onMove={(phase) => bridge?.move(phase)} onHistory={() => setListing((open) => !open)} onNew={newTalk} onOpen={() => send(true)} onFold={() => away("fold")} />
        {listing ? <AskHistory rows={rows} shown={talk.thread} more={section?.sources_more?.[DEFAULT_BOT] ?? 0} onPick={continueTalk} /> : row ? <LinkOpenContext.Provider value={links}><AskConversation key={row.number} row={row} named={named} dispatch={dispatch} press={press} onOpenHide={() => void openHide()} onFile={openFile} onDrawn={setThread} onBusy={setConversationBusy} /></LinkOpenContext.Provider> : <TalkSpeakingTurn box={ASK_VOICE} inWindow />}
        {!listing && talk.thread === null && talk.previous ? <AskPrevious row={threadRow(talk.previous.thread, section)} just={talk.previous.just} onContinue={continueTalk} /> : null}
        <AskBox
          update={target}
          draft={draft}
          textRef={textRef}
          talking={drawn !== null}
          waiting={sending || pending !== null}
          offline={!live}
          notice={notice}
          held={held ? { words: t(`desk.talk.blocked.${held.blocked}`, { agent: held.agent }), onOpen: () => void openHide(row?.number ?? null) } : null}
          hint={pending ? t("ask.waiting") : !live ? t("ask.connecting") : null}
          lead={<AttachButton picking={picking} onPress={() => bridge?.pick()} />}
          bar={<AskAgentBar onLoadModels={actions.deskModels} shown={hotkeyPick.shown} onChoose={hotkeyPick.choose} />}
          onChange={(words) => {
            edits.current += 1;
            setDraft(words);
            typed(words);
          }}
          answering={answering}
          onStop={answering && row ? () => void actions.deskStop(row.number, NEW_TALK_BOX).then((gone) => { if (gone) setTalk((shown) => (shown.thread === row.number ? { thread: null, previous: null } : shown)); }) : undefined}
          onKeyDown={onKeyDown}
          onSend={() => send(false)}
          onRemove={() => {
            if (target) setSpent({ press: target.session, pick: target.pick });
          }}
          onSettings={() => bridge?.openSettings()}
          talkSend={talkSend}
          busy={shownWorks || conversationBusy || sending}
          tray={tray}
          kept={kept.map((file) => ({ name: file.name, path: file.path, size: file.bytes, onRemove: () => setKept((files) => files.filter((one) => one !== file)) }))}
        />
      </AskCard>
    </FileDropZone>
  );
}

/**
 * The small window's card (`WindowCard`), drawn once Hide's appearance is known, and unfolding from where Hide's face
 * stood each time it stops being folded; its box keeps the keyboard all along. While picking is on its edge is lime,
 * as `앱 붙이기` is (Doop `Hide & Peek 최종 UI`, 02 ①②). Drawn alone by the gallery.
 */
export function AskCard({ platform, known = true, folded = false, picking = false, tail = null, height = null, onResize, cardRef, maxHeight = ASK_WINDOW.maxHeight, onCard, children }: { platform: string; known?: boolean; folded?: boolean; picking?: boolean; /** Toward the desk Hide it unfolds from, which it unfolds out of. */ tail?: AskTail | null; /** The height the operator chose by its edges; null to follow what it holds. */ height?: number | null; /** A press on one of its outer edges (`HideAskBridge.resize`). */ onResize?: (phase: "start" | "end", edge: AskEdge) => void; cardRef?: RefObject<HTMLDivElement | null>; /** The host's, for the display the card stands on. */ maxHeight?: number; onCard?: (box: CardBox) => void; children: ReactNode }) {
  const from = tail ? (tail.side === "down" ? "origin-bottom-right" : "origin-top-right") : "origin-top-left";
  // It is sized by its edges away from the desk Hide, which it stays beside: the left edge, the one over or under it, and their corner.
  const edges: readonly AskEdge[] = tail?.side === "down" ? ["left", "top", "top-left"] : ["left", "bottom", "bottom-left"];
  return <WindowCard platform={platform} className={!known || folded ? "opacity-0" : cn(from, "motion-safe:animate-ask-unfold")} cardRef={cardRef} cardClass="flex-col gap-xs px-sm pt-xs pb-sm" edge={picking ? "border-primary" : undefined} tail={tail} height={height} grabs={onResize ? { edges, onResize } : null} maxHeight={maxHeight} onCard={onCard}>{children}</WindowCard>;
}

/**
 * `앱 붙이기` under the box, a crosshair icon named by its tooltip: a press turns picking on in the window where it
 * stands; while it is on the icon stands pressed in lime, named `고르는 중`, and a press turns it off with the window kept.
 */
export function AttachButton({ picking, onPress }: { picking: boolean; onPress: () => void }) {
  const { t } = useInterfaceTranslation();
  const label = t(picking ? "ask.attach.picking" : "ask.attach.label");
  // Where the bot room's box has its paperclip, drawn as that button is, its name its tooltip (operator option A,
  // 2026-12-18: beside the words the bar's agent, model and effort were cut); on while picking.
  return (
    <Hint label={label}>
      <Button variant={picking ? "tint" : "ghost"} size="icon-sm" className={cn("-ml-xs", picking ? "inset-ring inset-ring-primary" : "text-muted-foreground")} aria-label={label} aria-pressed={picking} onClick={onPress} data-ask-attach={picking ? "picking" : "true"}>
        <CrosshairIcon />
      </Button>
    </Hint>
  );
}

/**
 * The small window's box (E1): the bot room's own (`DeskComposer`), with the pick as its chip, the words, and under them
 * the room's agent bar (`bar`); it takes files by the room's own tray (`tray`), and no mentions. The page decides what a send and a key do; the keys are
 * told by the send button's and the head's tooltips. Drawn alone by the gallery.
 */
export function AskBox({ update, draft, textRef, talking = false, waiting = false, offline = false, notice = null, held = null, hint = null, lead = null, bar = null, answering = false, busy = false, tray, kept, voice = "ask", talkSend, onChange, onKeyDown, onSend, onStop, onRemove, onSettings }: {
  update: AskPicked | null;
  draft: string;
  textRef?: RefObject<HTMLTextAreaElement | null>;
  /** A conversation stands over the box, which the words go on (`이어서 말하기`). */
  talking?: boolean;
  /** The words are on their way, or wait for the pick to be read. */
  waiting?: boolean;
  /** Hide is not connected: nothing can be sent. */
  offline?: boolean;
  notice?: string | null;
  /** Why the conversation's agent cannot take its messages now, and Hide's window, where the room offers the fix. */
  held?: { words: string; onOpen: () => void } | null;
  hint?: string | null;
  /** What leads the row under the words (`AttachButton`). */
  lead?: ReactNode;
  /** Which agent answers, the room's own bar (`AskAgentBar`). */
  bar?: ReactNode;
  /** The bot answers: send gives way to the room's ■ (`onStop`), the one stop here; Esc in the box is the page's (`onKeyDown`). */
  answering?: boolean;
  /** The files the box takes, the room's own tray: its paperclip after `lead`, its chips over the words, a drop and a paste. */
  tray?: ComposerTray;
  /** Files Hide holds for the box since ■ gave them back, each with its ✕. */
  kept?: readonly { name: string; path: string; size: number | null; onRemove: () => void }[];
  /** The box's dictation key (docs/ui-behavior/voice-input.md); the gallery names one per box it draws. */
  voice?: string;
  /** Sends talk mode's turns (docs/ui-behavior/voice-input.md, Talk mode); without it the box offers no talk. */
  talkSend?: TalkSend;
  /** The conversation answers or will (its turn runs or waits, a send is on its way): talk's bar says 답하는 중. */
  busy?: boolean;
  onChange: (value: string) => void;
  onKeyDown?: (event: KeyboardEvent<HTMLElement>) => void;
  onSend: () => void;
  onStop?: () => void;
  onRemove: () => void;
  onSettings?: () => void;
}) {
  const { t } = useInterfaceTranslation();
  // Why the pick could not be read stands under the words in the warning colour, with what the operator can do about it (Doop 리디자인 ② 7).
  const { reason = null, next } = update ? targetWords(update, t) : {};
  return (
    <DeskComposer
      value={draft}
      textRef={textRef}
      label={t("ask.label")}
      placeholder={t(talking ? "ask.placeholderNone" : "ask.placeholder")}
      // Its one box dictates and talks as the room's does (docs/ui-behavior/voice-input.md), its talk bar the short one.
      voice={voice}
      talkSend={talkSend}
      talkCompact
      busy={busy}
      target={update ? <TargetChip update={update} onRemove={onRemove} /> : null}
      focused
      waiting={waiting}
      held={offline || waiting}
      notice={notice ?? (reason ? <PickTrouble reason={reason} next={next} onSettings={onSettings} /> : held ? <PickTrouble reason={held.words} next="hide" onOpen={held.onOpen} /> : null)}
      hint={hint}
      lead={lead}
      onChange={(value) => onChange(value)}
      answering={answering}
      escapeStops={false}
      tray={tray}
      kept={kept}
      onKeyDown={onKeyDown}
      onSend={onSend}
      onStop={onStop}
    >
      {bar}
    </DeskComposer>
  );
}

/**
 * The card's head (Doop `Hide & Peek 최종 UI`, 02, and `Hide & Peek 작은 창 · 이어지는 흐름`): Hide's face, `Hide` and the
 * conversation's name muted (`새 대화` before its first message), then the clock, which lists the bot's past Hide & Peek
 * conversations, +, which starts a new one as ⌘N does, ↗, which opens the conversation in Hide beside the window as
 * ⌘Enter does, and –, which folds the window into the desk Hide. Held anywhere but its buttons, the window moves with the
 * pointer, the host following it and keeping where it was let go. Drawn alone by the gallery.
 */
export function AskHead({ platform, title, listing = false, canOpen, onMove, onHistory, onNew, onOpen, onFold }: { platform: string; /** The conversation's name. */ title: string; /** The list of past conversations stands in the card. */ listing?: boolean; canOpen: boolean; onMove: (phase: "start" | "end") => void; onHistory: () => void; onNew: () => void; onOpen: () => void; onFold: () => void }) {
  const { t } = useInterfaceTranslation();
  const held = useRef(false);
  const end = () => {
    if (!held.current) return;
    held.current = false;
    onMove("end");
  };
  return (
    <div
      className="flex h-(--size-control) cursor-grab items-center gap-sm pl-xxs active:cursor-grabbing"
      data-ask-handle="true"
      // The caret stays in the box while the window is moved.
      onMouseDown={(event) => event.preventDefault()}
      onPointerDown={(event) => {
        if (event.button !== 0 || (event.target as HTMLElement).closest("button")) return;
        event.currentTarget.setPointerCapture?.(event.pointerId);
        held.current = true;
        onMove("start");
      }}
      onPointerUp={end}
      onLostPointerCapture={end}
    >
      <HideBotFace className="size-(--size-icon-lg) rounded-sm" />
      <span className="flex min-w-0 flex-1 items-baseline gap-sm" data-ask-title="true">
        <b className="shrink-0 text-body font-semibold text-foreground">Hide</b>
        <span className="truncate text-caption text-muted-foreground" data-ask-talk-title="true">{title}</span>
      </span>
      <span className="flex shrink-0 gap-xxs">
        <Hint label={t("ask.keys.history")}>
          <Button variant="ghost" size="icon-xs" className={cn("text-muted-foreground", listing && "bg-accent text-foreground")} aria-label={t("ask.keys.history")} aria-pressed={listing} onClick={onHistory} data-ask-history="true"><HistoryIcon /></Button>
        </Hint>
        <Hint label={t("ask.keys.new")} shortcut={`${modKey(platform)}N`}>
          <Button variant="ghost" size="icon-xs" className="text-muted-foreground" aria-label={t("ask.keys.new")} onClick={onNew} data-ask-new="true"><PlusIcon /></Button>
        </Hint>
        <Hint label={t("ask.keys.open")} shortcut={`${modKey(platform)}↵`}>
          <Button variant="ghost" size="icon-xs" className="text-muted-foreground" aria-label={t("ask.keys.open")} disabled={!canOpen} onClick={onOpen} data-ask-open="true"><ArrowUpRightIcon /></Button>
        </Hint>
        <Hint label={t("ask.keys.fold")}>
          <Button variant="ghost" size="icon-xs" className="text-muted-foreground" aria-label={t("ask.keys.fold")} onClick={onFold} data-ask-fold="true"><MinusIcon /></Button>
        </Hint>
      </span>
    </div>
  );
}

/**
 * The line over a new conversation's box (Doop `Hide & Peek 작은 창 · 이어지는 흐름`, ② and ③): the conversation before it,
 * by its name and when it last moved, and `이어가기`, which shows it again. Drawn alone by the gallery.
 */
export function AskPrevious({ row, just, onContinue }: { row: DeskThreadRow | null; /** It was the one shown when `+` was pressed (`방금 대화`). */ just: boolean; onContinue: (thread: number) => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const now = useMinuteClock();
  if (row === null) return null;
  return (
    <Button variant="outline" size="sm" className="min-w-0 justify-start gap-xs text-left text-caption font-normal text-muted-foreground" onClick={() => onContinue(row.number)} data-ask-previous={row.number}>
      <ArrowLeftIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
      <span className="shrink-0">{t(just ? "ask.talk.just" : "ask.talk.earlier")}</span>
      <span className="min-w-0 truncate font-medium text-foreground">{row.title}</span>
      {just ? null : <span className="shrink-0">· {agoText(row.last_at_unix_ms, now, t, requireInterfaceLanguage(i18n.language))}</span>}
      <span className="ml-auto shrink-0 pl-sm text-primary">{t("ask.talk.continue")}</span>
    </Button>
  );
}

/**
 * The bot's past Hide & Peek conversations, the one that moved last first (the head's clock): each its name, what it was
 * about (its first picture's name, `<앱> · 고른 영역`) and when it last moved; a press continues it here. Drawn alone by the
 * gallery.
 */
export function AskHistory({ rows, shown, more = 0, onPick }: { rows: readonly DeskThreadRow[]; shown: number | null; /** Older ones at rest the list's cap left out (`sources_more`), which its last line counts. */ more?: number; onPick: (thread: number) => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const now = useMinuteClock();
  if (rows.length === 0) return <p className="px-xs py-sm text-caption text-muted-foreground" data-ask-history-empty="true">{t("ask.history.empty")}</p>;
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto py-xxs" data-ask-history-list="true">
      {rows.map((row) => {
        const about = talkAbout(row);
        return (
          <Button key={row.number} variant="ghost" size="sm" className={cn("h-auto min-w-0 justify-start gap-sm px-xs py-xs text-left text-caption font-normal", row.number === shown && "bg-accent")} onClick={() => onPick(row.number)} data-ask-history-row={row.number}>
            <span className="min-w-0 flex-1 truncate text-body text-foreground">{row.title}</span>
            {about ? <span className="max-w-[45%] shrink truncate rounded-sm bg-secondary px-xs text-muted-foreground">{about}</span> : null}
            <span className="shrink-0 tabular-nums text-muted-foreground">{agoText(row.last_at_unix_ms, now, t, requireInterfaceLanguage(i18n.language))}</span>
          </Button>
        );
      })}
      {more > 0 ? <p className="px-xs py-xs text-caption text-muted-foreground" data-ask-history-more={more}>{t("ask.history.more", { count: more })}</p> : null}
    </div>
  );
}

const NO_SELECTION: AskPick = { agent: null, model: null, effort: null, profile: null };

/** A choice whole, with the built-in profile as none, as the core keeps it. */
const wholePick = (pick: AskPick): AskPick => ({ agent: pick.agent, model: pick.model ?? null, effort: pick.effort ?? null, profile: pick.profile && pick.profile !== "default" ? pick.profile : null });
/** The choice made last in the bar, and the conversation it was told to; null while there is none to tell. */
type Made = { pick: AskPick; told: number | null };

/**
 * What answers the hotkey conversation, as the small window shows it and each message carries it (`pick`): what was
 * chosen last in the bar, else the conversation's own choice (`next`, which the core keeps on its thread), else what it
 * runs on; with no conversation yet, the bot's own settings or the room box's pick, which the first message takes.
 * A choice made here is shown from the press, told to the conversation once there is one and the core is there
 * (`desk_select`), and stands until the window went away and came back with the conversation read anew. The bot's
 * settings and the room's next post never move.
 */
function useHotkeyPick(row: DeskThreadRow | null, visible: boolean, live: boolean, dispatch: RefObject<DispatchFn | null>): { shown: AskPick; /** `shown`, or null before the conversation was read. */ pick: AskPick | null; /** The conversation's own choice as last read. */ kept: AskPick | null; /** Whether the bar shows the agent and profile the conversation runs on. */ runs: boolean; choose: (pick: AskPick) => void } {
  const desk = useShellStore((s) => s.desk);
  const section = useShellStore((s) => s.deskThreads !== null && s.deskThreads !== undefined);
  const sweep = useShellStore((s) => s.deskThreads?.sweep_rev ?? null);
  const [made, setMade] = useState<Made | null>(null);
  const number = row?.number ?? null;
  const read = useDeskThreadPage(visible ? number : null, row?.rev ?? null, sweep);
  // The page is read again each time the window comes back; until then the last read stands.
  const [last, setLast] = useState<{ thread: number; page: DeskThreadPage } | null>(null);
  const away = useRef(false);
  useEffect(() => {
    if (!visible) away.current = true;
  }, [visible]);
  useEffect(() => {
    if (!read.page || number === null) return;
    setLast({ thread: number, page: read.page });
    if (!away.current) return;
    away.current = false;
    setMade((one) => (one?.told === number ? null : one));
  }, [read.page]);
  useEffect(() => {
    if (made === null || number === null || !live || made.told === number) return;
    const { agent, model, effort, profile } = made.pick;
    dispatch.current?.({ schema_version: 2, kind: "desk_select", payload: { thread: number, agent, model, effort, profile: profile ?? "default" } });
    setMade({ ...made, told: number });
  }, [made, number, live, dispatch]);
  const page = last?.thread === number ? last.page : null;
  const now = page ? wholePick({ agent: page.agent ?? row?.agent ?? null, model: page.model ?? null, effort: page.effort ?? null, profile: page.profile ?? null }) : null;
  const bot = desk?.bots?.find((one) => one.id === DEFAULT_BOT);
  const first = bot?.agent ? { agent: bot.agent, model: bot.model, effort: bot.effort, profile: bot.profile ?? null } : (bot?.selection ?? desk?.selection ?? null);
  // Whether the conversation is there is the section's to say; before it came in nothing is known to show.
  const said = row ? (page?.next ?? now) : section ? first : null;
  const kept = said?.agent ? wholePick(said) : null;
  const pick = made?.pick ?? kept;
  const shown = pick ?? (row ? { ...NO_SELECTION, agent: row.agent } : (first ?? NO_SELECTION));
  return { shown, pick, kept, runs: now !== null && pick?.agent === now.agent && pick?.profile === now.profile, choose: (next) => setMade({ pick: wholePick(next), told: null }) };
}

/** The bot room's own agent bar over the hotkey conversation's pick (`useHotkeyPick`). */
function AskAgentBar({ shown, onChoose, onLoadModels }: { onLoadModels: Parameters<typeof DeskAgentBar>[0]["onLoadModels"]; shown: AskPick; onChoose: (pick: AskPick) => void }) {
  const desk = useShellStore((s) => s.desk);
  const usage = useShellStore((s) => s.usage);
  if (!desk) return null;
  return (
    <DeskAgentBar
      agents={desk.agents}
      onLoadModels={onLoadModels}
      selection={{ ...shown, profile: shown.profile ?? null }}
      usage={usage}
      pickFirst={shown.agent === null}
      // Another agent or profile starts from its own defaults; the one shown pressed again changes nothing.
      onAgent={(agent, profile) => {
        const next = wholePick({ agent, profile, model: null, effort: null });
        if (next.agent !== shown.agent || next.profile !== (shown.profile ?? null)) onChoose(next);
      }}
      onModel={(model) => onChoose({ ...shown, model })}
      onEffort={(effort) => onChoose({ ...shown, effort })}
    />
  );
}

/** Why the pick could not be read, and what to do about it: the settings open from here, and an area is dragged on the screen itself. */
function PickTrouble({ reason, next, onSettings, onOpen }: { reason: string; next?: "settings" | "drag" | "hide"; onSettings?: () => void; onOpen?: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <span className="flex flex-wrap items-center gap-x-[calc(var(--spacing-xs)+var(--spacing-xxs))]">
      {reason}
      {next ? <span aria-hidden="true" className="text-muted-foreground">·</span> : null}
      {next === "settings" ? <Button variant="text" size="inline" className="text-caption leading-[calc(16/12)] text-foreground underline decoration-input underline-offset-2" onClick={onSettings} data-ask-settings="true">{t("ask.target.permissionOpen")}</Button> : null}
      {next === "drag" ? <span className="text-foreground" data-ask-drag="true">{t("ask.target.dragInstead")}</span> : null}
      {next === "hide" ? <Button variant="text" size="inline" className="text-caption leading-[calc(16/12)] text-foreground underline decoration-input underline-offset-2" onClick={onOpen} data-ask-held-open="true">{t("ask.keys.open")}</Button> : null}
    </span>
  );
}

/**
 * The picked window or region in the box, as the pointer's label showed it (Doop `Hide & Peek 최종 UI`, 02 ②): the
 * picture the press took of it with the app's icon on its corner, or the icon alone with no picture, the pick's name
 * (`<앱> · 앱 전체`, `<앱> · 고른 영역`), `읽는 중` with its ring while its text is read or why it could not be, and × to
 * send without it.
 */
function TargetChip({ update, onRemove }: { update: AskPicked; onRemove: () => void }) {
  const { t } = useInterfaceTranslation();
  const { name, detail, failed = false } = targetWords(update, t);
  const image = update.bundle?.image ?? update.preview;
  const nameText = <span className="min-w-0 shrink truncate text-foreground" data-ask-target-name="true">{name}</span>;
  // What was read stands beside the name only while it says something to act on or wait for.
  const read = update.state === "reading" || failed ? (
    <span className={cn("flex min-w-0 shrink-[2] items-center gap-xs", failed ? "text-warning" : "text-muted-foreground")}>
      {update.state === "reading" ? <WaitRing className="size-[calc(var(--size-icon-sm)-var(--spacing-xxs))] border-t-muted-foreground" /> : <TriangleAlertIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />}
      <span className="min-w-0 truncate" data-ask-target-detail="true">{detail}</span>
    </span>
  ) : null;
  return (
    <span className="flex h-(--size-control) min-w-0 max-w-full items-center gap-sm rounded-md bg-secondary pr-xxs pl-xs text-caption" data-ask-target={update.target.kind} data-ask-target-state={update.state}>
      {image ? <PickedThumb src={`data:${image.mime};base64,${image.data}`} icon={update.icon} /> : update.icon ? <img src={update.icon} alt="" className="size-(--size-icon) shrink-0" data-ask-target-icon="true" /> : null}
      {update.picking ? <Hint label={t("ask.keys.again")}>{nameText}</Hint> : nameText}
      {read}
      <Button variant="row-action" size="icon-xs" className="shrink-0 text-muted-foreground" aria-label={t("ask.target.remove", { name })} onClick={onRemove} data-ask-target-remove="true"><XIcon /></Button>
    </span>
  );
}

const NO_ITEMS: readonly DeskItem[] = [];
/** The window's one box, by its dictation and talk key. */
const ASK_VOICE = "ask";
const NO_ASKS: readonly DeskThreadAsk[] = [];
/** An answer that has not begun, which the dots stand for. */
const NOT_BEGUN: DeskLiveAnswer = { text: "", lines: [], cut: 0, mentions: [], missions: [] };

/**
 * The hotkey conversation as it stands (Doop `Hide & Peek 최종 UI`, 02 ①): from the exchange that was last when the window
 * first drew it, on through everything after it, its answer being written included and a message that waits for the
 * turn before it. A press keeps it.
 */
function AskConversation({ row, named, dispatch, press, onOpenHide, onFile, onDrawn, onBusy }: { row: DeskThreadRow; named: ReadonlyMap<number, string>; dispatch: RefObject<DispatchFn | null>; press: string | null; onOpenHide: () => void; onFile: (file: FoundAnswerPath) => void; /** Its thread once its page is drawn, null when it goes. */ onDrawn: (thread: number | null) => void; /** Whether it answers: its turn works, or its answer waits for the page to hold its post (talk's 답하는 중). */ onBusy: (busy: boolean) => void }) {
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
    () => [...(read.page?.items ?? []), ...(read.page?.queued ?? []).map((one) => ({ kind: "user" as const, id: one.id, text: one.text, at_ms: one.at_ms, mentions: one.mentions, attachments: one.attachments, ...(one.spoken ? { spoken: true } : {}) }))],
    [read.page],
  );
  // The last exchange is the one that was last when the window first read the conversation; what comes after it follows it.
  const [found, setFound] = useState<number | null>(null);
  if (found === null && head) setFound(lastExchangeStart(all, head.item));
  const talk = useMemo(() => (found === null ? null : talkFrom(all, head?.item ?? null, found)), [all, head, found]);
  const items = talk?.items ?? NO_ITEMS;
  // Talk mode in the window's box reads the answers that land here (docs/ui-behavior/voice-input.md, Talk mode).
  useTalkAnswers(ASK_VOICE, all);
  const first = head && talk?.head ? { item: head.item, text: head.text, mentions: head.mentions, attachments: head.attachments, at_ms: head.at_unix_ms, replies: row.replies, author: row.opener } : null;
  // Read only once its page holds what this window sent, so a page that failed or came late is never read for it.
  const drawn = read.state === "ready" && (first !== null || items.length > 0);
  useShownHere(dispatch, drawn ? row.number : null, press);
  useEffect(() => {
    onDrawn(drawn ? row.number : null);
    return () => onDrawn(null);
  }, [drawn, row.number, onDrawn]);
  const asks = items.some((item) => item.kind === "approval" && item.state === "waiting");
  const working = useMemo(() => threadTurnLine(liveTurn, row, asks, read.page?.queued[0]?.at_ms ?? null), [liveTurn, row, asks, read.page]);
  // The answer stays on its line from its last written word to the stored reply the page reads after the turn's end.
  const answer = useAnswerTurn(row.number, liveTurn, row.rev, read.page?.row.rev ?? null);
  const answers = answer !== null || working !== null;
  useEffect(() => {
    onBusy(answers);
    return () => onBusy(false);
  }, [answers, onBusy]);
  const liveAnswer = useMemo<DeskLiveAnswer | null>(() => (answer ? { text: answer.text, lines: answer.lines, cut: answer.lines_cut, compactions: answer.compactions, mentions: answer.mentions, missions: answer.missions, automations: answer.automations } : working ? NOT_BEGUN : null), [answer, working]);
  const face = rowBotFace(row, desk);
  const writer = useMemo(() => ({ face, name: face.name || t("desk.name"), agent: read.page?.agent ?? row.agent }), [face, read.page?.agent, row.agent, t]);
  const scroller = useRef<HTMLDivElement>(null);
  useConversationFoot(scroller, `ask:${row.number}`, true);
  // The bot's question is answered here as in its thread, a reply that answers that card; a file it names opens outside
  // Hide; anything else a press would open is Hide's, which comes forward on this conversation (review S9).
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
    onFile,
  };
  return (
    <div ref={scroller} className="min-h-0 flex-1 overflow-y-auto px-xs pt-sm pb-xs" data-ask-conversation={row.number}>
      <DeskChat size="window" named={named} items={items} first={first} jobs={cards} agents={desk?.agents ?? []} live={liveAnswer} working={working} bot={writer} {...actions} />
      <TalkSpeakingTurn box={ASK_VOICE} inWindow />
    </div>
  );
}
