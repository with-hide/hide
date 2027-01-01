import { ArrowUpIcon, ChevronDownIcon, CircleAlertIcon, DownloadIcon, LoaderCircleIcon, RotateCwIcon, PaperclipIcon, SquareIcon, XIcon } from "lucide-react";
import { useUnableAgents } from "../../addedAgents";
import { useContext, useEffect, useLayoutEffect, useRef, useState, type ClipboardEvent, type KeyboardEvent, type ReactNode, type Ref, type RefObject, type UIEvent } from "react";
import { MAX_BATCH_BYTES, MAX_FILE_BYTES, MAX_FILES } from "../../attachments";
import type { DeskAgent, DeskAgentId, DeskAgentWord, DeskChoice, DeskSelection } from "../../desk";
import { agentPickable, deskAgentLines, deskAgentWord, deskLineKey, deskTakesMessage } from "../../desk";
import { PROVIDER_KINDS, type ProviderKind } from "../../agentPicker";
import { itemName } from "../../agentProfiles";
import type { AgentUsage } from "../../generated/hided-ws";
import type { DeskProfileRefusal, ThreadChoice, ThreadChoiceValue } from "../../snapshot";
import { boxSlots, type BoxSlot, type ShownChoice } from "../../threadChoice";
import { AgentItemLabel, agentItemName, itemLeftWord } from "../agent-picker";
import { traySendable, wireMentions, type ComposerTray, type SentAttachment, type TrayFile } from "../../deskComposer";
import { fileIcon } from "../../fileIcons";
import { SentFileOpenerContext, sentPicture } from "../../sentPictures";
import { useInterfaceTranslation } from "../../i18n/client";
import type { MessageKey } from "../../i18n/catalogs";
import { formatBytes } from "../../i18n/format";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { cn } from "../../lib/utils";
import { AgentMark } from "../../AgentMark";
import { AgentChip, ChoiceHead, ChoiceRow, EffortStrip } from "../agent-chip";
import { DefaultMark } from "../default-mark";
import { FileMark } from "../file-mark";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { Kbd } from "../ui/kbd";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuTrigger } from "../ui/dropdown-menu";
import type { DeskMenuIds } from "./desk-menu";
import { Popover, PopoverAnchor, PopoverContent } from "../ui/popover";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "../ui/sheet";
import { Textarea } from "../ui/textarea";
import { Hint } from "../ui/tooltip";
import { useUiStore } from "../../ui";
import { useEscapeLayer, useEscapeStop } from "../ui/layer";
import { composingKey, DOUBLE_TAP_MS } from "../../keys";
import { keySystem } from "../../host";
import { holdsFieldModifier } from "../../shortcuts";
import { fieldLabel } from "../../shortcutLabels";
import { useNoticeFloor } from "../../noticeFloor";
import type { DeskDraft } from "../../deskBoxes";
import type { DeskContextUsage } from "../../snapshot";
import { DESK_MENU_DROPDOWN, DESK_MENU_GAP, DESK_MENU_PANEL } from "./desk-menu";
import { ContextMeter } from "./context-meter";
import { useFileDropOver } from "./file-drop";
import { caretOnEdgeLine, wordRects } from "./caret-line";
import { MentionInput, type MentionInputHandle } from "./mention-input";
import { recallStep, type RecallPlace, type Recalled } from "./recall";
import { useVoiceBox } from "../../voice/useVoiceBox";
import { clearVoiceLine, prewarmVoice, useVoiceStore } from "../../voice/dictation";
import { ListeningDot, TalkBar, TalkButton, VoiceBar, VoiceButton, VoiceStop, VoiceWords, voiceLine, Waveform } from "./voice-parts";
import { talkBusy, talkPhase, type TalkSend } from "../../voice/talk";

const MIB = MAX_FILE_BYTES / (1024 * 1024);

/**
 * The words' height in both composers, Desk's and a session's: two lines at
 * rest, growing with the words up to about eight lines, then scrolling
 * inside, so the files above and the bar under them stay in view.
 */
/** The room box's frame, beside its colour: the scenes of What's new draw the box in it too. */
export const BOX_FRAME = "gap-xs rounded-xl border px-md py-sm";
export const TEXT_HEIGHT = "max-h-(--size-desk-composer-text-max) min-h-[calc(var(--text-body)*1.5*2+var(--spacing-xxs)*2)]";
/** The small window's one line, growing with the words as the box does, its line as tall as send's middle asks (`inline`). */
const INLINE_TEXT = "min-w-0 flex-1 max-h-(--size-desk-composer-text-max) text-subhead leading-[calc(20/14)] pb-xs";
/** The words of a box that says over them where they go (`to`): one line at rest, so the box keeps its height. */
const TO_TEXT_HEIGHT = "max-h-(--size-desk-composer-text-max) min-h-[calc(var(--text-body)*1.5+var(--spacing-xxs)*3)]";
const BATCH_MIB = MAX_BATCH_BYTES / (1024 * 1024);

function useByteSize(): (bytes: number) => string {
  const { i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  return (bytes) => formatBytes(language, bytes);
}

const keep = (face: ReactNode) => face;

/**
 * One attached file (D-27, B41, B42), in a composer's tray or over a sent
 * message: an image with a thumbnail is its picture, any other file its mark,
 * name and size. In the tray it has its `✕`, the band of its bytes read in
 * while it reads, and, past the cap, a red line and `20MB를 넘어요`. Over a
 * sent message, a picture with `onOpen` is a press that opens it large.
 * `phone` draws a sent one at the phone's size: a picture as wide as the
 * phone's sent photo, a file's chip a touch target tall in body text.
 */
export function AttachmentTile({ name, size, preview, state = "ready", read = 0, sent = false, phone = false, onRemove, onOpen, wrap }: {
  name: string;
  size: number | null;
  preview: string | null;
  state?: TrayFile["state"];
  read?: number;
  sent?: boolean;
  phone?: boolean;
  onRemove?: () => void;
  onOpen?: () => void;
  /** Wraps the tile's face, as a sent file's right-click does (PRD Hide Bot 2 B12). */
  wrap?: (face: ReactNode) => ReactNode;
}) {
  const { t } = useInterfaceTranslation();
  const bytes = useByteSize();
  const refused = state === "too_large" || state === "over_batch" || state === "kept_full" || state === "unreadable";
  const why = state === "too_large" ? t("desk.composer.tooLarge", { limit: MIB }) : state === "over_batch" ? t("desk.composer.overBatch", { count: MAX_FILES, limit: BATCH_MIB }) : state === "kept_full" ? t("desk.composer.keptFull") : state === "unreadable" ? t("desk.composer.unreadable") : null;
  const share = size && size > 0 ? Math.min(100, Math.round((read / size) * 100)) : 0;
  const band = state === "reading" ? (
    <span className="absolute inset-x-xs bottom-xxs h-xxs overflow-hidden rounded-full bg-border" role="progressbar" aria-label={name} aria-valuemin={0} aria-valuemax={100} aria-valuenow={share}>
      <span className="block h-full rounded-full bg-agent-working" style={{ width: `${share}%` }} />
    </span>
  ) : null;
  const face = preview ? (
    <span className={cn("relative block overflow-hidden rounded-md border border-border bg-secondary", phone ? "aspect-[3/2] w-(--size-mobile-sent-photo)" : sent ? "aspect-[3/2] w-(--size-desk-output-thumb)" : "size-(--size-desk-attach-thumb)")}>
      <img src={preview} alt="" className={cn("size-full object-cover", state === "reading" && "opacity-(--opacity-dimmed)")} />
      {band}
    </span>
  ) : (
    <span className={cn("relative flex items-center gap-xs rounded-md border bg-secondary pr-sm pl-xs", phone ? "h-(--size-mobile-attach-thumb) max-w-(--size-mobile-attach-chip)" : "h-(--size-desk-attach-thumb) max-w-(--size-tab-preferred)", refused ? "border-destructive" : "border-border", state === "reading" && "text-muted-foreground")}>
      <span className="flex size-(--size-form-control) shrink-0 items-center justify-center rounded-sm bg-background">
        <FileMark icon={fileIcon(name)} />
      </span>
      <span className="min-w-0 text-left">
        <span className={cn("block truncate text-foreground", phone ? "text-body" : "text-caption")}>{name}</span>
        <span className={cn("block truncate", phone ? "font-mono text-caption" : "text-micro", refused ? "text-destructive" : "text-muted-foreground")} data-desk-attachment-size="true">
          {why ?? (size === null ? "\u00a0" : bytes(size))}
        </span>
      </span>
      {band}
    </span>
  );
  return (
    <li className="relative shrink-0" data-desk-attachment={state} data-desk-attachment-kind={preview ? "image" : "file"}>
      {(wrap ?? keep)(onOpen ? (
        <Button variant="text" size="inline" className={cn("rounded-md", preview && "cursor-zoom-in")} aria-label={t(preview ? "desk.thread.imageOpen" : "desk.thread.fileOpen", { name })} onClick={onOpen} data-desk-attachment-open={name}>{face}</Button>
      ) : <span role="img" aria-label={why ? `${name} · ${why}` : name}>{face}</span>)}
      {onRemove ? (
        <Button variant="secondary" size="icon-xs" className="absolute -top-xs -right-xs rounded-full border border-border" aria-label={t("desk.composer.removeAttachment", { name })} onClick={onRemove} data-desk-attachment-remove={name}><XIcon /></Button>
      ) : null}
    </li>
  );
}

/**
 * The files a message carried, at the left under its words (B41); a picture this window still draws is a press that
 * opens the `index`th file. `small` draws them at the tray's size, under a Hide Bot post (PRD
 * hide-bot-threads D-31), as wide as the column so three tiles and `+n` stand on one line, and `more` counts the files
 * past those drawn as `+n`.
 */
export function SentAttachments({ files, small = false, size, more = 0, onOpen, menu }: { files: readonly SentAttachment[]; small?: boolean; /** The phone's size. */ size?: "phone"; more?: number; onOpen?: (index: number) => void; menu?: (index: number, face: ReactNode) => ReactNode }) {
  const { t } = useInterfaceTranslation();
  // A sent file that is not a picture opens where the page can show it (the phone's full-screen viewer), by the name Hide kept it under.
  const openFile = useContext(SentFileOpenerContext);
  if (files.length === 0 && more === 0) return null;
  const phone = size === "phone";
  const opens = (file: SentAttachment, index: number) => (file.preview ? (onOpen ? () => onOpen(index) : undefined) : openFile && file.stored && !sentPicture(file.name) ? () => openFile(file) : undefined);
  return (
    <ul className={cn("flex flex-wrap", phone ? "max-w-full gap-sm self-start" : "gap-xs self-start", !phone && !small && "max-w-(--size-pr-popover)")} data-desk-sent-attachments={files.length}>
      {files.map((file, index) => <AttachmentTile key={`${index}-${file.name}`} name={file.name} size={file.size} preview={file.preview} sent={!small} phone={phone} onOpen={opens(file, index)} wrap={menu ? (face) => menu(index, face) : undefined} />)}
      {more > 0 ? <li className="flex h-(--size-desk-attach-thumb) items-center px-xs text-caption text-muted-foreground" data-desk-sent-more={more}>{t("desk.panel.more", { count: more })}</li> : null}
    </ul>
  );
}

/**
 * The box the operator writes in, for Desk and for a session alike (B7,
 * B29, B41): the words, the attached files above them, 📎, and send, which
 * becomes stop while Desk answers. `menu` is the `@` menu, opened above the
 * box while `menuOpen`; `children` sits in the box's foot between 📎 and
 * send (Desk's bar). With `tray`, the box takes files: dropped anywhere on
 * the column it stands in (`FileDropZone`, whose drag lights the box's
 * border and nothing else), pasted into it, or picked with 📎; a send waits while one is still read
 * in or one is past the cap. With `draft`, the box is Desk's, where picked
 * mentions stand as chips (D-85) and `value` is the draft's text; without,
 * it is a plain text box. With `sent`, ↑ on the first line the box draws calls back
 * the operator's messages, newest first, and ↓ goes back down to the words
 * they had written (`recallStep`); an open `@` or `/` menu keeps the arrows.
 */
const NO_KEPT: readonly { name: string; path: string; size: number | null; onRemove: () => void }[] = [];
const NO_SENT: readonly Recalled[] = [];

/** The small ask window's turning ring (Doop 리디자인 ②): a faint circle whose one quarter, in the caller's colour, goes round while something is waited for. */
export function WaitRing({ className }: { className: string }) {
  return <span aria-hidden="true" className={cn("shrink-0 rounded-full border-[length:calc(var(--size-hairline)*1.5)] border-border motion-safe:animate-spin", className)} />;
}

export function DeskComposer({ value, draft, inputRef, textRef, label, placeholder, tray, kept = NO_KEPT, band = null, target = null, inline = false, waiting = false, answering = false, preparing = false, stopHint, escapeStops = true, focused = false, held = false, notice = null, hint = null, voice = null, talkSend, talkCompact = false, busy = false, lead = null, menu = null, menuOpen = false, menuEmpty = false, menuIds = null, context = null, sent = NO_SENT, to = null, dimmed = null, onChange, onCaret, onRecall, onKeyDown, onSend, onSendApart, onEnterEmpty, onStop, onMenuOpenChange, waits = null, children }: {
  value: string;
  /** Desk's draft: its mentions are drawn as chips in the box. */
  draft?: DeskDraft;
  inputRef?: Ref<MentionInputHandle>;
  /** The plain box, for a caller that places the caret after a pick. */
  textRef?: Ref<HTMLTextAreaElement>;
  label: string;
  placeholder: string;
  /** The files attached so far; without it the box takes none. */
  tray?: ComposerTray;
  /** Files a cancelled post gave back, which Hide holds for the box (PRD hide-bot-threads B24): drawn before the tray's, each with its `✕`. */
  kept?: readonly { name: string; path: string; size: number | null; onRemove: () => void }[];
  /** The question the next message answers (`AnswerBand`), at the box's top. */
  band?: ReactNode;
  /** What the words are about, on the files' row before them (the small window's picked window or region, `AskTarget`, mission-156). */
  target?: ReactNode;
  /** What leads the row under the words, before the paperclip of a box that takes files (the small ask window's `앱 붙이기`). */
  lead?: ReactNode;
  /**
   * The small window's one-line box (mission-156 round 2, Doop 리디자인 ②): one line of words with send at its end, the send
   * lime once there is something to send, and the waiting line or the notice inside the frame under the words. A box with
   * files, a bar or a stop never takes it.
   */
  inline?: boolean;
  /** The words wait to go (the one-line box): they are dimmed and send turns until they do. */
  waiting?: boolean;
  /** Desk is answering, or a session's agent works: send becomes stop (B7, PRD desk-queue B10); ↵ still sends. */
  answering?: boolean;
  /** The agent the next message goes to is being opened ahead of it (mission-132): `준비 중` with its spinner beside send. */
  preparing?: boolean;
  /** What stop's hint says it stops; Desk's answer when not given. */
  stopHint?: string;
  /** Escape does what stop does while stop stands; false while the agent asks, where Escape does nothing. */
  escapeStops?: boolean;
  /** Drawn as the keyboard's place, as `답하기` leaves it (B29). */
  focused?: boolean;
  /** Send waits: the words have nowhere to go yet, or the last ones are still on their way. */
  held?: boolean;
  /** One line under the box: why the last words were not sent, or why none can be. */
  notice?: ReactNode;
  /** A quiet line under the box that says what it waits for, never a refusal: no agent to post on yet. */
  hint?: string | null;
  /**
   * The box's key for dictation (docs/ui-behavior/voice-input.md): 🎤 and its chord listen, show the words phrase by
   * phrase in the box, and insert them at the caret once the person ends it, never sending them. Without it, no 🎤.
   */
  voice?: string | null;
  /**
   * Sends talk mode's turns from this box, its words marked spoken (docs/ui-behavior/voice-input.md, Talk mode): with it
   * the waveform stands before send and the dictation chord pressed twice talks; while it talks, the talk bar stands in
   * the box's place. Without it, no talk.
   */
  talkSend?: TalkSend;
  /** The talk bar's short form (`끝` for `대화 끝 esc`), the small window's. */
  talkCompact?: boolean;
  /**
   * The conversation the box sends to is busy, as the core says: its turn runs, opens or waits, or a send is on its
   * way. Talk mode's bar says 답하는 중 then (`talkPhase`).
   */
  busy?: boolean;
  menu?: ReactNode;
  menuOpen?: boolean;
  /** The open menu's list and highlighted row, which the box points at while the keyboard stays in it (`DeskMenuList`). */
  menuIds?: DeskMenuIds | null;
  /** The open menu holds nothing to choose, so ↵ is not its own and sends. */
  menuEmpty?: boolean;
  /** How full the session's context is, drawn left of send or stop; nothing while unknown. */
  context?: DeskContextUsage | null;
  /** The operator's messages in this conversation, oldest first (`recallList`), which ↑ and ↓ call back into the box. */
  sent?: readonly Recalled[];
  /** Where the words go, on a line over them, while another box stands on screen (contract B21, drawing 00). */
  to?: string | null;
  /**
   * The cursor is in the screen's other box (contract B21): this one keeps its size and everything in it, dimmed. A press
   * in it that reaches no control calls this, for the box to give its words the cursor where they were left; its ■ stops
   * the turn and leaves the cursor where it was.
   */
  dimmed?: (() => void) | null;
  /** The words changed, and where the caret stands in them. */
  onChange: (value: string, caret: number) => void;
  /** ↑ or ↓ called back `words`, chips and all, with the caret after them; a plain box takes them as `onChange` with the caret at their end. */
  onRecall?: (words: Recalled) => void;
  /** The caret moved without the words changing. */
  onCaret?: (caret: number) => void;
  /** The box's keys before it takes them, such as the `@` menu's moves; one it prevents is not sent. */
  onKeyDown?: (event: KeyboardEvent<HTMLElement>) => void;
  onSend: () => void;
  /** ⌘↵ (Ctrl+Enter off macOS) where it sends the words somewhere else than ↵ does: straight into a new thread (contract B4). */
  onSendApart?: () => void;
  /** The box cannot send now but takes the words: send's name says they wait and go once the way is open (contract, Q-5). */
  waits?: string | null;
  /** ↵ pressed once more in the empty box: the first waiting message goes to the running turn (`지금 전달`, with-hide/hide issue 4185); absent when none can. */
  onEnterEmpty?: () => void;
  onStop?: () => void;
  onMenuOpenChange?: (open: boolean) => void;
  children?: ReactNode;
}) {
  const { t, i18n } = useInterfaceTranslation();
  const picker = useRef<HTMLInputElement>(null);
  const files = tray?.files ?? [];
  const empty = value.trim() === "" && files.length === 0 && kept.length === 0;
  const blocked = empty || held || (files.length > 0 && traySendable(files) === null);
  const recalled = useRef<RecallPlace | null>(null);
  // When ↵ last sent the box's words, by the event's own clock.
  const sentAt = useRef(-Infinity);
  // Where the caret stands in the words, which dictation inserts at: every change and move the box reports.
  const caretAt = useRef(value.length);
  const latest = useRef({ value, onChange });
  latest.current = { value, onChange };
  const frame = useRef<HTMLDivElement>(null);
  const mention = useRef<MentionInputHandle | null>(null);
  const [wash, setWash] = useState<{ start: number; end: number; id: number } | null>(null);
  // A finished dictation's words go in at the caret, a space kept on each side where words meet; the box takes the
  // keyboard back after them, and they light once (`FillWash`).
  const fill = (words: string) => {
    const { value: now, onChange: change } = latest.current;
    const at = Math.min(caretAt.current, now.length);
    const before = now.slice(0, at);
    const after = now.slice(at);
    const lead = before !== "" && !/\s$/u.test(before) ? " " : "";
    const trail = after !== "" && !/^\s/u.test(after) ? " " : "";
    const start = at + lead.length;
    const end = start + words.length;
    caretAt.current = end;
    change(before + lead + words + trail + after, end);
    setWash({ start, end, id: Date.now() });
  };
  const dictation = useVoiceBox(voice, fill, talkSend);
  const dictating = dictation?.session ?? null;
  const talking = dictation?.talk ?? null;
  // The conversation says it answers: a turn the core took is shown by that from now (`talkBusy`).
  const talks = talking !== null;
  useEffect(() => {
    if (busy && talks && voice) talkBusy(voice);
  }, [busy, talks, voice]);
  const changed = (text: string, caret: number) => {
    caretAt.current = caret;
    if (voice) clearVoiceLine(voice);
    onChange(text, caret);
  };
  const caretMoved = (caret: number) => {
    caretAt.current = caret;
    onCaret?.(caret);
  };
  // The keyboard goes to the frame while the words are hidden under the listening view or the talk bar, and back to the
  // words, at the caret, once it ends.
  const listening = dictating !== null || talking !== null;
  const heard = useRef({ listening, wash: wash?.id });
  useEffect(() => {
    const before = heard.current;
    heard.current = { listening, wash: wash?.id };
    if (listening) {
      if (!before.listening) frame.current?.focus();
      return;
    }
    // Only as a listening ends or its words land, never as the box first draws.
    if (!before.listening && before.wash === wash?.id) return;
    // Unless the keyboard went elsewhere meanwhile: a stop pressed and gone leaves it nowhere, which counts as here.
    const holder = document.activeElement;
    if (!frame.current || (holder !== null && holder !== document.body && !frame.current.contains(holder))) return;
    const field = frame.current.querySelector<HTMLElement>("[data-desk-composer-input]");
    if (field instanceof HTMLTextAreaElement) {
      field.focus();
      field.setSelectionRange(caretAt.current, caretAt.current);
    } else mention.current?.focus(caretAt.current);
  }, [listening, wash?.id]);
  // esc ends the listening or the talk before anything else it would do (a ■ beside the box, the small window's close).
  useEscapeLayer(listening, () => (talking ? dictation?.endTalk() : dictation?.cancel()), false, true);
  const voiceKeys = (event: KeyboardEvent<HTMLElement>) => {
    if (!dictation || event.defaultPrevented || composingKey(event)) return;
    if (dictation.isChord(event)) {
      event.preventDefault();
      event.stopPropagation();
      // A held chord's repeats are the same press: held a little long it must not read as the second press of two.
      if (!event.repeat) dictation.chordPress();
      return;
    }
    if (talking) {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        dictation.endTalk();
      }
      return;
    }
    if (!dictating) return;
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      dictation.stop();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      dictation.cancel();
    }
  };
  // ↑ and ↓ call back what the operator sent, from the first or last line the box draws; the menu over the box keeps its arrows.
  const recall = (event: KeyboardEvent<HTMLElement>) => {
    if ((event.key !== "ArrowUp" && event.key !== "ArrowDown") || event.shiftKey || event.altKey || event.metaKey || event.ctrlKey || composingKey(event) || menuOpen) return;
    const target = event.currentTarget;
    const edge = event.key === "ArrowUp" ? "first" : "last";
    const step = recallStep(event.key, { text: value, mentions: wireMentions(draft?.mentions ?? []), onEdgeLine: () => caretOnEdgeLine(target, edge) }, sent, recalled.current);
    if (!step) return;
    event.preventDefault();
    recalled.current = step.place;
    if (onRecall) onRecall(step.show);
    else changed(step.show.text, step.show.text.length);
  };
  const keyDown = (event: KeyboardEvent<HTMLElement>) => {
    onKeyDown?.(event);
    if (!event.defaultPrevented) recall(event);
    // Enter sends and Shift+Enter starts a line, while Desk answers too (the message waits for its turn); a key that ends an IME composition only commits it, and the `@` menu takes its own Enter.
    if (event.defaultPrevented || event.key !== "Enter" || event.shiftKey || composingKey(event) || (menuOpen && !menuEmpty)) return;
    event.preventDefault();
    // A press of its own, bare: a key held since the send and a chord give nothing.
    if (empty && onEnterEmpty && !event.repeat && !event.metaKey && !event.ctrlKey && !event.altKey) {
      // A double tap on the send is one send, so a ↵ right after it gives nothing either.
      if (event.timeStamp - sentAt.current >= DOUBLE_TAP_MS) onEnterEmpty();
      return;
    }
    // ↵ while send waits sends nothing and the words stay.
    if (blocked) return;
    sentAt.current = event.timeStamp;
    (onSendApart && holdsFieldModifier(event, keySystem()) ? onSendApart : onSend)();
  };
  // Escape is ■'s press while ■ stands, and nothing otherwise; a menu over the box and an input method's composition keep
  // their own Escape. On Hide Bot's screen it reaches the ■ of the place the keyboard is in (`useEscapeStop`); the
  // conversation over a pane shares its screen with other agents' terminals, so there only the box's own Escape stops,
  // as an inline layer. Either way, the box the keyboard is in shows `esc` beside the ■ it stops.
  const onDesk = useUiStore((s) => s.screen?.kind === "desk");
  const stop = answering && escapeStops ? onStop : undefined;
  const [inside, setInside] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEscapeStop(onDesk ? stop : undefined, box);
  useEscapeLayer(!onDesk && inside && stop !== undefined, () => stop?.(), false, true);
  const over = useFileDropOver();
  // A paste that carries files attaches them; words paste as words.
  const paste = (event: ClipboardEvent<HTMLElement>) => {
    if (!tray || event.clipboardData.files.length === 0) return;
    event.preventDefault();
    tray.add([...event.clipboardData.files]);
  };
  // Words scrolled past the box's top fade out there, so the line cut under the files reads as more above.
  const [above, setAbove] = useState(false);
  const scrolled = (event: UIEvent<HTMLElement>) => setAbove(event.currentTarget.scrollTop > 0);
  const text = cn(inline ? INLINE_TEXT : to ? TO_TEXT_HEIGHT : TEXT_HEIGHT, waiting && "text-muted-foreground", above && "mask-t-from-75%");
  const sendButton = (
    <Hint
      label={waits ?? t("desk.composer.send")}
      shortcut={onSendApart && !waits ? undefined : "↵"}
      content={onSendApart && !waits ? (
        <span className="flex items-center gap-lg whitespace-nowrap" data-desk-composer-ways="true">
          <span className="flex gap-xs">{t("desk.talk.send")}<span className="text-muted-foreground">↵</span></span>
          <span className="flex gap-xs">{t("desk.talk.sendThread")}<span className="text-muted-foreground">{fieldLabel("Enter")}</span></span>
        </span>
      ) : undefined}
      contentClassName={onSendApart && !waits ? "max-w-max" : undefined}
    >
      {inline ? (
        // At rest it is a quiet round fill, not a dimmed button: the box holds nothing to send yet, which is no fault to show.
        <Button variant={blocked ? "secondary" : "default"} size="icon" className="rounded-full border-0 disabled:text-muted-foreground disabled:opacity-100" aria-label={t("desk.composer.send")} disabled={blocked} data-desk-composer-send={waiting ? "waiting" : "true"} onClick={onSend}>{waiting ? <WaitRing className="size-(--size-icon-sm) border-t-foreground" /> : <ArrowUpIcon strokeWidth={2.4} />}</Button>
      ) : (
        <Button variant="secondary" size="icon-sm" className="rounded-full" aria-label={waits ?? t("desk.composer.send")} disabled={blocked} data-desk-composer-send={waits ? "waits" : "true"} onClick={onSend}><ArrowUpIcon /></Button>
      )}
    </Hint>
  );
  // The plain box, in its own row or beside send in the one-line form (`inline`).
  const plain = (
    <Textarea ref={textRef} bare rows={1} value={value} aria-label={label} aria-autocomplete={menuIds ? "list" : undefined} aria-controls={menuIds?.list} aria-activedescendant={menuIds?.option ?? undefined} onSelect={(event) => caretMoved(event.currentTarget.selectionStart)} placeholder={placeholder} className={cn("field-sizing-content overflow-y-auto", !inline && "py-xxs", text)} onScroll={scrolled} autoFocus={focused} onChange={(event) => changed(event.target.value, event.target.selectionStart)} data-desk-composer-input="true" onKeyDown={keyDown} />
  );
  const line = cn("text-caption", inline ? "leading-[calc(16/12)]" : "px-xs");
  // While the first session after a start waits for the model to load, the line says why no words come yet.
  const loading = dictating !== null && dictation?.model?.state === "loading" ? { words: t("voice.loading"), warns: false } : null;
  const spoken = loading ?? (dictation?.line ? voiceLine(dictation.line, dictation.model, { onDownload: dictation.download, onCancelDownload: dictation.cancelDownload }, t, i18n.language) : null);
  // The box's own warning (a send refused) outranks a line that only tells (the model's download); a voice warning
  // outranks the quiet hint.
  const voiceFirst = spoken !== null && (spoken.warns || notice === null);
  const under = voiceFirst && spoken ? <div role="status" className={cn(line, spoken.warns ? "text-warning" : "text-muted-foreground")} data-voice-line={loading ? "loading" : (dictation?.line ?? "")}>{spoken.words}</div> : notice ? <p role="status" className={cn(line, "text-warning")} data-desk-composer-notice="true">{notice}</p> : hint ? <p role="status" className={cn(line, "text-muted-foreground")} data-desk-composer-hint="true">{hint}</p> : null;
  // A notice in the window's corner stands above the box, never over it.
  useNoticeFloor(box);
  // 🎤: after 📎 in the bar, before send in the one-line box; the waveform just before send, in a box that talks.
  const voiceButton = dictation ? <VoiceButton chord={dictation.chord} on={dictation.line !== null} downloading={dictation.model?.state === "downloading" ? (dictation.model.percent ?? 0) : null} twice={dictation.talks} onPress={dictation.press} /> : null;
  const talkButton = dictation?.talks ? <TalkButton chord={dictation.chord} onPress={dictation.talkPress} /> : null;
  // With no voice to read with (Linux without one), talk still listens and sends, and the line under the bar says why
  // answers only show.
  const unread = talking?.state.voice === false ? <p role="status" className={cn(line, "text-muted-foreground")} data-talk-no-voice="true">{t("voice.talk.noVoice")}</p> : null;
  const stopButton = (
    <Hint label={stopHint ?? t("desk.composer.stopHint")}>
      <Button variant="secondary" size="icon-sm" className="rounded-full" aria-label={t("desk.composer.stop")} data-desk-composer-stop="true" onMouseDown={dimmed ? (event) => event.preventDefault() : undefined} onClick={onStop}><SquareIcon className="fill-current" /></Button>
    </Hint>
  );
  return (
    <div
      ref={box}
      className={cn("flex min-w-0 flex-col gap-xs transition-opacity", dimmed && "cursor-text opacity-(--opacity-dimmed)")}
      data-desk-composer={answering ? "answering" : "idle"}
      data-desk-composer-dimmed={dimmed ? "true" : undefined}
      onClick={dimmed ? (event) => { if (!(event.target as Element).closest(PRESSABLE)) dimmed(); } : undefined}
    >
      <Popover open={menuOpen} onOpenChange={onMenuOpenChange}>
        <PopoverAnchor asChild>
          <div
            ref={frame}
            // While it listens the frame holds the keyboard for ↵, esc and the chord, its words hidden under what is heard.
            tabIndex={listening ? -1 : undefined}
            onKeyDown={voiceKeys}
            // A quiet border at rest, one grey step brighter while the keyboard is in the box (no ring, no accent), and the
            // ring's color only while files are dragged over it.
            // The small window's one box keeps its quiet edge: the keyboard is always in it.
            className={cn("relative isolate flex min-w-0 flex-col bg-background outline-none", inline ? "gap-sm rounded-lg py-sm pr-sm pl-md inset-ring inset-ring-input" : cn(BOX_FRAME, over ? "border-ring" : inside ? "border-input-focus" : "border-input"))}
            data-desk-composer-frame={over ? "drop" : inside ? "focus" : "rest"}
            onPasteCapture={paste}
            onFocus={(event) => {
              setInside(true);
              if (dictation && !event.currentTarget.contains(event.relatedTarget)) prewarmVoice();
            }}
            onBlur={(event) => setInside(event.currentTarget.contains(event.relatedTarget))}
          >
            {band}
            {/* A spoken turn takes no files: while it talks only what the words are about stands over the bar. */}
            {(!talking && files.length + kept.length > 0) || target !== null ? (
              // The files stand on a row of their own, clear of the words under them; the space above keeps each `✕` inside the frame.
              <ul className={cn("flex min-w-0 flex-wrap gap-sm", inline ? "-ml-xs" : "pt-xs pr-xs pb-sm")} data-desk-attachments={files.length + kept.length}>
                {target !== null ? <li className="relative flex min-w-0 shrink" data-desk-composer-target="true">{target}</li> : null}
                {talking ? null : kept.map((file) => <AttachmentTile key={`kept:${file.path}`} name={file.name} size={file.size} preview={null} state="ready" onRemove={file.onRemove} />)}
                {talking ? null : files.map((file) => <AttachmentTile key={file.id} name={file.name} size={file.size} preview={file.preview} state={file.state} read={file.read} onRemove={() => tray?.remove(file.id)} />)}
              </ul>
            ) : null}
            {to ? <p className="truncate text-micro font-medium text-subtle-foreground" data-desk-composer-to="true">{to}</p> : null}
            {inline && talking ? (
              <>
                <div className="flex min-h-(--size-control-sm) min-w-0 items-center" data-talk-row="true">
                  <TalkBar compact phase={talkPhase(talking.state, talking.session, busy)} wave={<HeardWave tall />} onEnd={dictation!.endTalk} />
                </div>
                {notice ? <p role="status" className={cn(line, "text-warning")} data-desk-composer-notice="true">{notice}</p> : unread}
              </>
            ) : inline ? (
              <>
                {dictating ? (
                  <div className="flex min-w-0 items-center gap-sm" data-voice-row="true">
                    <ListeningDot />
                    <VoiceWords session={dictating} className={cn(INLINE_TEXT, "pb-0")} />
                    {dictating.phase === "finishing" ? <LoaderCircleIcon aria-label={t("voice.finishing")} className="size-(--size-icon-sm) shrink-0 text-muted-foreground motion-safe:animate-spin" /> : <VoiceStop compact onStop={dictation!.stop} />}
                  </div>
                ) : null}
                <div className={cn("flex min-w-0 items-end gap-sm", dictating && "hidden")}>
                  {plain}
                  {voiceButton}
                  {talkButton}
                  {sendButton}
                </div>
                {under}
              </>
            ) : (
              <>
                {dictating ? <VoiceWords session={dictating} className={cn(text, "overflow-y-auto py-xxs text-body")} /> : null}
                <div className={dictating || talking ? "hidden" : "contents"}>
                  {draft ? (
                    <MentionInput ref={(handle) => { mention.current = handle; assignRef(inputRef, handle); }} draft={draft} label={label} menuIds={menuIds} placeholder={placeholder} autoFocus={focused} className={text} onScroll={scrolled} onChange={changed} onCaret={caretMoved} onKeyDown={keyDown} />
                  ) : (
                    plain
                  )}
                </div>
              </>
            )}
            {wash ? <FillWash key={wash.id} frame={frame} start={wash.start} end={wash.end} onEnd={() => setWash(null)} /> : null}
            {inline ? null : talking ? (
              <div className="flex min-h-(--size-control-sm) min-w-0 items-center" data-talk-row="true">
                <TalkBar compact={talkCompact} phase={talkPhase(talking.state, talking.session, busy)} wave={<HeardWave tall />} onEnd={dictation!.endTalk} />
              </div>
            ) : dictating ? (
              <div className="flex min-h-(--size-control-sm) min-w-0 items-center gap-xs">
                <VoiceBar session={dictating} wave={<HeardWave />} onStop={dictation!.stop} />
              </div>
            ) : <div className="flex min-w-0 items-center gap-xs">
              {lead}
              {tray ? (
                <Hint label={t("desk.composer.attach")}>
                  <Button variant="ghost" size="icon-sm" className={cn(!lead && "-ml-xs", "text-muted-foreground")} aria-label={t("desk.composer.attach")} onClick={() => picker.current?.click()} data-desk-composer-attach="true"><PaperclipIcon /></Button>
                </Hint>
              ) : null}
              {voiceButton ? <span className={cn("flex shrink-0", !tray && !lead && "-ml-xs")}>{voiceButton}</span> : null}
              {/* The bar takes its own width before `준비 중` does (`flex-auto`, not `flex-1`), so the word gives way first; after
                  a lead it stands beside it, and send keeps the row's end. */}
              <span className={cn("flex min-w-0 flex-auto items-center", lead ? "justify-start" : "justify-end")}>{children}</span>
              {preparing ? <PreparingWord /> : null}
              {context ? <ContextMeter usage={context} /> : null}
              {talkButton}
              {answering ? (
                <span className="flex shrink-0 items-center gap-xs">
                  {inside && stop !== undefined ? <Kbd aria-hidden="true" className="text-micro" data-desk-composer-esc="true">esc</Kbd> : null}
                  {stopButton}
                </span>
              ) : (
                sendButton
              )}
            </div>}
          </div>
        </PopoverAnchor>
        {menu ? (
          <PopoverContent side="top" align="start" sideOffset={DESK_MENU_GAP} className={DESK_MENU_PANEL} onOpenAutoFocus={(event) => event.preventDefault()} data-desk-mention-popover="true">
            {menu}
          </PopoverContent>
        ) : null}
      </Popover>
      {inline ? null : talking ? (notice ? <p role="status" className={cn(line, "text-warning")} data-desk-composer-notice="true">{notice}</p> : unread) : under}
      {tray ? (
        <Input
          ref={picker}
          type="file"
          multiple
          hidden
          data-desk-composer-picker="true"
          onChange={(event) => {
            tray.add([...(event.target.files ?? [])]);
            event.target.value = "";
          }}
        />
      ) : null}
    </div>
  );
}

/** The waveform of what the microphone hears now, drawn from the window's dictation (`Waveform`). */
function HeardWave({ tall = false }: { tall?: boolean }) {
  const levels = useVoiceStore((s) => s.levels);
  return <Waveform levels={levels} tall={tall} />;
}

/**
 * The words dictation just put in the box, lit once behind them wherever they wrap: the accent at
 * `--opacity-dictated-fill`, fading over `--motion-quote-found` as a found message's does (`animate-dictated`); the
 * frame holds it as `relative isolate`, so it lies over the frame's surface and under the words.
 */
function FillWash({ frame, start, end, onEnd }: { frame: RefObject<HTMLDivElement | null>; start: number; end: number; onEnd: () => void }) {
  const [rects, setRects] = useState<DOMRect[]>([]);
  useLayoutEffect(() => {
    const box = frame.current;
    const field = box?.querySelector<HTMLElement>("[data-desk-composer-input]");
    if (!box || !field) return;
    // The field's place in the frame, in layout units: a frame drawn scaled (the small window's card as it opens)
    // measures scaled, which its own layout width undoes.
    const origin = box.getBoundingClientRect();
    const place = field.getBoundingClientRect();
    const scale = box.offsetWidth > 0 ? origin.width / box.offsetWidth : 1;
    const left = (place.left - origin.left) / scale;
    const top = (place.top - origin.top) / scale;
    setRects(wordRects(field, start, end).map((rect) => new DOMRect(left + rect.left, top + rect.top, rect.width, rect.height)));
  }, [frame, start, end]);
  return rects.map((rect, index) => (
    <span key={index} aria-hidden="true" className="pointer-events-none absolute -z-10 animate-dictated rounded-xs" style={{ left: rect.left, top: rect.top, width: rect.width, height: rect.height }} onAnimationEnd={index === 0 ? onEnd : undefined} data-voice-filled="true" />
  ));
}

/** Points a ref a caller handed in at `value`, whichever kind of ref it is. */
function assignRef<T>(ref: Ref<T> | undefined, value: T | null): void {
  if (typeof ref === "function") ref(value);
  else if (ref) (ref as { current: T | null }).current = value;
}

/** What takes a press of its own inside a box: its words, which take the keyboard where pressed, and its controls. */
const PRESSABLE = "button, a, input, label, [contenteditable='true'], [role='button']";

const AGENT_WORD: Record<DeskAgentWord, MessageKey> = {
  signed_in: "desk.agentState.signed_in",
  signed_out: "desk.agentState.signed_out",
  checking: "desk.agentState.checking",
  not_fetched: "desk.agentState.not_fetched",
  preparing: "desk.agentState.preparing",
  install_failed: "desk.agentState.install_failed",
  node_missing: "desk.agentState.node_missing",
  cli_missing: "desk.agentState.cli_missing",
  off: "desk.agentState.off",
};

/** Why an agent the bar lists cannot be picked, on hover. */
const UNPICKABLE_HINT: Partial<Record<DeskAgentWord, MessageKey>> = {
  off: "desk.agentState.offHint",
};

/** Why a bot cannot take a profile, the word at its line's end and the reason on hover (mission-132). */
const PROFILE_REFUSED: Record<DeskProfileRefusal, { word: MessageKey; hint: MessageKey }> = {
  gone: { word: "desk.profileRefused.gone", hint: "desk.profileRefusedHint.gone" },
  removing: { word: "desk.profileRefused.removing", hint: "desk.profileRefusedHint.removing" },
  signed_out: { word: "desk.profileRefused.signed_out", hint: "desk.profileRefusedHint.signed_out" },
  program: { word: "desk.profileRefused.program", hint: "desk.profileRefusedHint.program" },
};

/**
 * `준비 중` beside send while the agent the next message goes to opens ahead of it (mission-132): its spinner and words
 * where the row has room, else the spinner alone, the words its hint and its name, so the agent bar before it never
 * gives way for it (operator decision 2026-12-06). It is the first to shrink, down to its spinner, and once narrower
 * than its words they wrap onto a second line its one-line height hides.
 */
function PreparingWord() {
  const { t } = useInterfaceTranslation();
  const word = t(AGENT_WORD.preparing);
  return (
    <Hint label={word}>
      <span role="status" aria-label={word} className="flex h-lh min-w-(--size-icon-sm) shrink-[999] flex-wrap content-start items-center justify-end gap-x-xxs overflow-hidden text-micro text-muted-foreground" data-desk-composer-preparing="true">
        {/* Each a full line high, so the words wrapped under the spinner sit wholly below what the box shows. */}
        <span aria-hidden="true" className="flex h-lh shrink-0 items-center"><LoaderCircleIcon className="size-(--size-icon-sm) motion-safe:animate-spin" /></span>
        <span aria-hidden="true" className="h-lh whitespace-nowrap">{word}</span>
      </span>
    </Hint>
  );
}

/** A word that asks the operator to act is in the warning color; one that is passing or settled is quiet. */
const QUIET_WORDS: ReadonlySet<DeskAgentWord> = new Set(["signed_in", "checking", "preparing", "off"]);

/** The word beside an agent: its sign-in or its state, with the spinner while its adapter downloads. */
function AgentWord({ word, ...data }: { word: DeskAgentWord } & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  return (
    <span className={cn("flex shrink-0 items-center gap-xxs text-micro", QUIET_WORDS.has(word) ? "text-muted-foreground" : "text-warning")} {...data}>
      {word === "preparing" ? <LoaderCircleIcon aria-hidden="true" className="size-(--size-icon-sm) motion-safe:animate-spin" /> : null}
      {t(AGENT_WORD[word])}
    </span>
  );
}

/** One of the bar's three menus: its trigger names the value, and pressing it opens the choices. */
function BarMenu({ name, hint, value, open, onOpenChange, highlight = false, wide = false, picker = false, disabled = false, whole = false, first = false, children, ...data }: { name: string; /** The trigger's hint, its name by default. */ hint?: string; value: ReactNode; open?: boolean; onOpenChange?: (open: boolean) => void; highlight?: boolean; /** A menu whose choices carry a line under their name. */ wide?: boolean; /** The start panel's menu surface rather than the composer's: the agent menu, drawn as the new-agent menu (operator 2026-12-06). */ picker?: boolean; disabled?: boolean; /** Never cut: the effort keeps its words whole while the model gives way (mission-132). */ whole?: boolean; /** Gives way before the others: the model and effort, so the agent's mark stays. */ first?: boolean; children: ReactNode } & Record<`data-${string}`, string>) {
  return (
    <DropdownMenu open={open} onOpenChange={onOpenChange} modal={false}>
      <Hint label={hint ?? name}>
        <DropdownMenuTrigger asChild disabled={disabled}>
          <Button variant="ghost" size="sm" className={cn("h-(--size-control-compact) gap-xxs border px-xs text-caption font-normal", whole ? null : first ? "min-w-0 shrink-[4]" : "min-w-0 shrink", highlight ? "border-hairline bg-secondary text-foreground" : "border-transparent text-subtle-foreground")} aria-label={name} {...data}>
            {/* A narrow box cuts a value with `…` rather than drawing it over its neighbour; the hint names it whole. */}
            <span className="flex min-w-0 items-center gap-xxs truncate">{typeof value === "string" ? <span className="min-w-0 truncate">{value}</span> : value}</span>
            <ChevronDownIcon className="size-(--size-icon-sm) text-muted-foreground" />
          </Button>
        </DropdownMenuTrigger>
      </Hint>
      <DropdownMenuContent align="end" side="top" sideOffset={DESK_MENU_GAP} className={picker ? "min-w-(--size-tab-preferred)" : cn(DESK_MENU_DROPDOWN, wide ? "w-(--size-picker-popover) max-w-(--radix-dropdown-menu-content-available-width)" : "min-w-(--size-tab-preferred)")}>{children}</DropdownMenuContent>
    </DropdownMenu>
  );
}

/**
 * Under Desk's composer (D-66, B4, B5): the agent, its model and its effort,
 * each a menu. The agent menu lists the agents switched on in Settings ›
 * Agents (D-79), each with its profiles on this machine, in the start panel's
 * agent menu's rows and shape (operator 2026-12-06): the agent's mark and
 * name (`AgentItemLabel`, `agentItemName`), its account's usage left while
 * the menu shows usage, and a check at the chosen row's end, with no head or
 * foot; one a bot cannot take (a profile signed out, being removed, gone, or
 * running a program the agent's bot has no place for, an agent not ready or
 * switched off since it was chosen) is dim, says why on a rest, and cannot be
 * picked; switching keeps the conversation (B9). Before an agent is chosen
 * only the agent menu shows; before its first session the model and effort
 * read as their slots' names. `open` opens one menu, for review. With no
 * agent chosen (`pickFirst`, `deskChosenAgent`) the agent menu stands out,
 * as the line under the box asks for one (mission-135). The phone draws it at
 * its `size`, a finger's height, and a computer that takes no pick from the
 * phone shows each value with why it changes only there (`still`).
 */
export function DeskAgentBar({ agents, unable: given, selection, choice, usage = null, open = null, fixed = false, fixedHint, pickFirst = false, size = "desktop", still = null, onLoadModels, onAgent, onModel, onEffort }: {
  agents: readonly DeskAgent[];
  /**
   * The agents definition files add that cannot talk here, each with why (mission-164, `unableAgents`): listed after
   * the others, dimmed, the reason on a rest, never picked; one of `agents` named here is drawn so and not as its line.
   * Not given, the core's as the window's store holds them, so every bot box's menu dims the same agents.
   */
  unable?: readonly UnableAgent[];
  selection: DeskSelection;
  /**
   * A thread's model and effort with where each came from (`DeskThreadPage.choice`), which the slots show by a session
   * bar's rule (`shownValue`); absent, the selection's picks alone (a room's box, an older computer).
   */
  choice?: ThreadChoice;
  /** This machine's usage read, for each line's account's usage left. */
  usage?: { nodes: { agents: AgentUsage[] }[] } | null;
  /** A Hide Bot thread's box (PRD hide-bot-threads D-10, B30): the thread keeps its agent, so only its profile, model and effort change. */
  fixed?: boolean;
  /** Why a fixed agent cannot change here, a thread's own words when not given. */
  fixedHint?: string;
  open?: "agent" | "model" | "effort" | null;
  pickFirst?: boolean;
  size?: "desktop" | "phone";
  /** Why nothing here changes: every slot shows its value and says this on a rest. */
  still?: string | null;
  onLoadModels?: (agent: DeskAgentId, profile: string | null) => void;
  onAgent: (agent: DeskAgentId, profile: string) => void;
  onModel: (model: string) => void;
  onEffort: (effort: string) => void;
}) {
  const { t } = useInterfaceTranslation();
  const held = useUnableAgents();
  const unable = given ?? held;
  // An agent Hide does not list, not yet (a page loaded before the agents are read) or no more, is named nowhere: the bar
  // asks for a pick as with none, and the choice it shows stays its owner's.
  const agent = selection.agent === null ? null : (agents.find((one) => one.id === selection.agent) ?? null);
  const pick = pickFirst || (selection.agent !== null && agent === null);
  const picked = (value: string | null): ThreadChoiceValue | undefined => (value === null ? undefined : { value, from: "picked" });
  const { model, effort } = agent ? boxSlots(agent, choice ?? { model: picked(selection.model), effort: picked(selection.effort) }, selection.profile ?? null) : { model: null, effort: null };
  const chosenWord = agent ? deskAgentWord(agent) : null;
  // A thread keeps its agent: its menu lists that agent's lines alone (mission-132).
  const listed = fixed && agent ? [agent] : agents.filter((one) => !unable.some((other) => other.id === one.id));
  const { lines, showLeft } = deskAgentLines(listed, usage);
  const chosenProfile = selection.profile ?? null;
  // A profile the machine no longer lists keeps its place as a missing one, never a guessed name (D-12); before the
  // machine's list is read nothing is named yet.
  const chosenListed = chosenProfile === null ? undefined : agent?.profiles?.find((one) => one.id === chosenProfile);
  const chosenName = chosenProfile === null ? (agent?.who ?? null) : agent?.profiles === undefined ? "…" : (chosenListed?.name ?? t("agentProfiles.itemGone"));
  // The built-in account wears no letter, as its line in the menu does.
  const chosenBadge = chosenProfile === null ? null : chosenName;
  // The chosen profile a bot cannot take says why beside the bar, as its line does (mission-132), and so does one
  // whose agent refused it for its sign-in, which stays pickable.
  const chosenRefused = chosenProfile === null || agent?.profiles === undefined ? null : !chosenListed ? "gone" : (chosenListed.refused ?? (chosenListed.login_blocked ? "signed_out" : null));
  const label = (one: DeskAgent) => <AgentItemLabel kind={one.id} label={one.label} profile={chosenName} badge={chosenBadge} className="truncate" />;
  const fixedOnly = fixed && agent && lines.length === 1;
  const state = chosenProfile === null ? agent?.model_list : chosenListed?.model_list;
  const load = agent && state && onLoadModels && still === null && !model?.choices.length ? (
    <ModelListRequest agent={agent} state={state} size={size} onLoad={() => onLoadModels(agent.id, chosenProfile)} />
  ) : null;
  if (size === "phone") {
    return (
      <PhoneAgentBar
        load={load} agent={agent} chosenName={chosenName} chosenBadge={chosenBadge} chosenKey={agent ? deskLineKey(agent.id, chosenProfile) : null} lines={lines} listed={listed} showLeft={showLeft} unable={fixed ? [] : unable}
        pick={pick} model={model} effort={effort} fixedHint={fixedOnly ? (fixedHint ?? t("desk.panel.agentFixed")) : null} still={still} open={open !== null}
        word={chosenRefused ? <span className="min-w-0 truncate text-caption text-warning" data-desk-agent-bar-refused={chosenRefused}>{t(PROFILE_REFUSED[chosenRefused].word)}</span> : chosenWord && chosenWord !== "signed_in" && (chosenProfile === null || agent?.state !== "ready") ? <AgentWord word={chosenWord} data-desk-agent-bar-state={chosenWord} /> : null}
        onAgent={onAgent} onModel={onModel} onEffort={onEffort}
      />
    );
  }
  if (still !== null) {
    return (
      <div className="flex min-w-0 items-center justify-end gap-xxs" data-desk-agent-bar="still">
        {agent ? <BarValue name={t("desk.bar.agent")} hint={still} data-desk-bar="agent" data-desk-bar-fixed="true">{label(agent)}</BarValue> : null}
        {model?.label ? <BarValue name={t("desk.bar.model")} hint={still} data-desk-bar="model" data-desk-bar-fixed="true">{model.label}</BarValue> : null}
        {effort?.label ? <BarValue name={t("desk.bar.effort")} hint={still} data-desk-bar="effort" data-desk-bar-fixed="true">{effort.label}</BarValue> : null}
      </div>
    );
  }
  return (
    <div className="flex min-w-0 items-center justify-end gap-xxs" data-desk-agent-bar="true">
      {chosenRefused ? (
        <Hint label={t(PROFILE_REFUSED[chosenRefused].hint)}>
          <span className="mr-auto min-w-0 truncate text-micro text-warning" data-desk-agent-bar-refused={chosenRefused}>{t(PROFILE_REFUSED[chosenRefused].word)}</span>
        </Hint>
      ) : chosenWord && chosenWord !== "signed_in" && (chosenProfile === null || agent?.state !== "ready") ? <span className="mr-auto min-w-0 truncate"><AgentWord word={chosenWord} data-desk-agent-bar-state={chosenWord} /></span> : null}
      {fixedOnly ? <BarValue name={t("desk.bar.agent")} hint={(fixedHint ?? t("desk.panel.agentFixed"))} data-desk-bar="agent" data-desk-bar-fixed="true">{label(agent)}</BarValue> : (
      <BarMenu name={t("desk.bar.agent")} hint={agent ? `${itemName(t, agent.label, chosenName)}${fixed ? ` · ${(fixedHint ?? t("desk.panel.agentFixed"))}` : ""}` : undefined} value={agent ? label(agent) : t("desk.bar.agent")} open={open === "agent" ? true : undefined} highlight={open === "agent" || pick} picker data-desk-bar="agent" {...(pick ? { "data-desk-bar-pick": "true" } : {})} data-desk-bar-item={agent ? deskLineKey(agent.id, chosenProfile) : ""}>
        <DropdownMenuRadioGroup
          value={agent ? deskLineKey(agent.id, chosenProfile) : undefined}
          onValueChange={(value) => {
            const line = lines.find((one) => deskLineKey(one.agent, one.profile) === value);
            if (line) onAgent(line.agent, line.profile);
          }}
        >
          {lines.map((line) => {
            const one = listed.find((row) => row.id === line.agent)!;
            const key = deskLineKey(line.agent, line.profile);
            const pickable = agentPickable(one) && line.refused === null;
            const word = deskAgentWord(one);
            const item = (
              <DropdownMenuRadioItem key={key} value={key} disabled={!pickable} indicator="check" trailing={showLeft ? itemLeftWord(t, line.left) : undefined} data-desk-agent={one.id} data-desk-agent-line={key} data-desk-agent-line-left={showLeft ? String(line.left ?? "") : undefined} data-desk-agent-line-refused={line.refused ?? undefined} data-desk-agent-state={one.state} data-desk-agent-word={word ?? "none"}>
                <AgentItemLabel kind={one.id} label={PROVIDER_KINDS.includes(one.id as ProviderKind) ? agentItemName(one.id as ProviderKind, showLeft) : one.label} profile={line.name} badge={line.badge} className="truncate" />
              </DropdownMenuRadioItem>
            );
            const hint = line.refused ? PROFILE_REFUSED[line.refused].hint : word ? UNPICKABLE_HINT[word] : undefined;
            return !pickable && hint ? <Hint key={key} label={t(hint)} side="left"><span>{item}</span></Hint> : item;
          })}
          {fixed ? null : unable.map((one) => (
            <Hint key={`unable:${one.id}`} label={one.reason} side="left">
              <span>
                <DropdownMenuRadioItem value={`unable:${one.id}`} disabled indicator="check" data-desk-agent={one.id} data-desk-agent-unable={one.id}>
                  <AgentItemLabel kind={one.id} label={one.label} profile={null} className="truncate" />
                </DropdownMenuRadioItem>
              </span>
            </Hint>
          ))}
        </DropdownMenuRadioGroup>
      </BarMenu>
      )}
      {agent && model && effort ? (
        <>
          <BarMenu first wide={!!load} disabled={!load && !model.choices.length} name={t("desk.bar.model")} hint={slotHint(t("desk.bar.model"), model)} value={model.label ?? t("desk.bar.model")} open={open === "model" ? true : undefined} data-desk-bar="model">
            {load ?? <ChoiceRows choices={model.choices} slot={model} onPick={(id) => onModel(model.sends(id))} />}
          </BarMenu>
          {/* The effort's words are short and kept whole (`Xhigh`); a long model gives way first. */}
          <BarMenu whole disabled={!effort.choices.length} name={t("desk.bar.effort")} hint={slotHint(t("desk.bar.effort"), effort)} value={effort.label ?? t("desk.bar.effort")} open={open === "effort" ? true : undefined} data-desk-bar="effort">
            <ChoiceRows choices={effort.choices} slot={effort} onPick={(id) => onEffort(effort.sends(id))} />
          </BarMenu>
        </>
      ) : null}
    </div>
  );
}

/** Nothing runs until the menu action is pressed. Keep the menu open for
 * the account's answer, including when its rows replace this action. */
function ModelListRequest({ agent, state, size, onLoad }: {
  agent: DeskAgent;
  state: NonNullable<DeskAgent["model_list"]>;
  size: "desktop" | "phone";
  onLoad: () => void;
}) {
  const { t } = useInterfaceTranslation();
  if (state === "loading") return <BarListState missing="loading" agent={agent.label} command={null} signIn={null} />;
  const reason = {
    idle: "desk.bar.loadAdapter",
    empty: "desk.bar.noModels",
    sign_in: "desk.bar.listSignIn",
    install_failed: "desk.bar.modelInstallFailed",
    node_missing: "desk.bar.modelNode",
    unavailable: "desk.bar.modelUnavailable",
    failed: "desk.bar.modelFailed",
  } as const;
  const ready = deskTakesMessage(agent.state);
  const label = t(state === "idle" ? "desk.bar.loadModels" : "desk.action.retry");
  const Icon = state === "idle" ? DownloadIcon : RotateCwIcon;
  const action = <><Icon aria-hidden="true" className="size-(--size-icon-sm)" />{label}</>;
  return (
    <div className="flex shrink-0 flex-col gap-xs p-xs" data-desk-model-list={state}>
      <span role="status" className="whitespace-pre-line break-keep px-xs py-xxs text-caption text-muted-foreground">
        {t(ready ? reason[state] : reason.unavailable, { agent: agent.label })}
      </span>
      {size === "phone" ? (
        <Button variant="secondary" disabled={!ready} onClick={onLoad}>{action}</Button>
      ) : (
        <DropdownMenuItem disabled={!ready} onSelect={(event) => { event.preventDefault(); onLoad(); }}>{action}</DropdownMenuItem>
      )}
    </div>
  );
}

/** A slot's hint: its name with its value whole, or its name alone while nothing named one. */
const slotHint = (name: string, slot: ShownChoice) => (slot.label === null ? name : `${name} · ${slot.label}`);

/**
 * The bar at the phone's size (operator 2026-12-25): one chip, the start sheet's (`AgentChip`), the agent's logo with the model and
 * effort the box's next message takes, whose press opens one sheet with the agent's lines where the agent can change, its models and its
 * efforts, each a finger's height. A press applies at once and the sheet stays, as the start sheet's page does; why a line cannot be
 * picked is said under it, since a finger has no rest to read a hint by. With `still` the chip only says them, with why in its name.
 */
function PhoneAgentBar({ agent, load, chosenName, chosenBadge, chosenKey, lines, listed, showLeft, unable, pick, model, effort, fixedHint, still, open, word, onAgent, onModel, onEffort }: {
  agent: DeskAgent | null;
  load: ReactNode;
  chosenName: string | null;
  chosenBadge: string | null;
  chosenKey: string | null;
  lines: ReturnType<typeof deskAgentLines>["lines"];
  listed: readonly DeskAgent[];
  showLeft: boolean;
  unable: readonly UnableAgent[];
  pick: boolean;
  model: BoxSlot | null;
  effort: BoxSlot | null;
  /** Why the agent cannot change here, where it is the only line: the sheet then lists no agents. */
  fixedHint: string | null;
  still: string | null;
  /** Drawn open, for the gallery and a test. */
  open: boolean;
  /** The chosen line's state or refusal, before the chip. */
  word: ReactNode;
  onAgent: (agent: DeskAgentId, profile: string) => void;
  onModel: (model: string) => void;
  onEffort: (effort: string) => void;
}) {
  const { t } = useInterfaceTranslation();
  const [opened, setOpened] = useState(open);
  const name = agent ? itemName(t, agent.label, chosenName) : t("desk.bar.agent");
  // A slot nothing named a value of says nothing, and with no model named the agent's name stands.
  const modelWord = model?.label ?? null;
  const effortWord = effort?.label ?? null;
  const chipModel = pick || !agent ? t("desk.bar.agent") : (modelWord ?? name);
  const chipEffort = pick ? null : effortWord;
  const spoken = [name, modelWord ? `${t("desk.bar.model")}: ${modelWord}` : null, effortWord ? `${t("desk.bar.effort")}: ${effortWord}` : null, still].filter(Boolean).join(", ");
  const agentLabel = (one: { id: string; label: string }) => (PROVIDER_KINDS.includes(one.id as ProviderKind) ? agentItemName(one.id as ProviderKind, showLeft) : one.label);
  return (
    <span className="flex min-w-0 items-center justify-end gap-xs" data-desk-agent-bar={still !== null ? "still" : "true"}>
      {word}
      <AgentChip
        kind={agent?.id ?? null} profile={chosenBadge} model={chipModel} effort={chipEffort} label={spoken} sheet onOpen={still === null ? () => setOpened(true) : undefined}
        data-desk-bar="agent" data-desk-bar-pick={pick ? "true" : undefined} data-desk-bar-fixed={still !== null ? "true" : undefined} data-desk-bar-item={chosenKey ?? ""}
      />
      {still === null ? (
        <Sheet open={opened} onOpenChange={setOpened}>
          <SheetContent side="bottom" className="gap-md" data-desk-agent-sheet="" {...(fixedHint ? {} : { "aria-describedby": undefined })}>
            <SheetHeader>
              <SheetTitle className="flex min-w-0 items-center gap-sm">{agent ? <AgentItemLabel kind={agent.id} label={agent.label} profile={chosenName} badge={chosenBadge} className="truncate" /> : t("desk.bar.agent")}</SheetTitle>
              {fixedHint ? <SheetDescription className="text-muted-foreground">{fixedHint}</SheetDescription> : null}
            </SheetHeader>
            <div className="-mx-xl flex min-h-0 flex-col gap-md overflow-y-auto overscroll-contain px-xl">
              {fixedHint ? null : (
                <div role="radiogroup" aria-label={t("desk.bar.agent")} className="shrink-0" data-desk-agent-sheet-part="agent">
                  <ChoiceHead>{t("desk.bar.agent")}</ChoiceHead>
                  {lines.map((line) => {
                    const one = listed.find((row) => row.id === line.agent)!;
                    const key = deskLineKey(line.agent, line.profile);
                    const pickable = agentPickable(one) && line.refused === null;
                    const state = deskAgentWord(one);
                    const why = line.refused ? PROFILE_REFUSED[line.refused].hint : !pickable && state ? UNPICKABLE_HINT[state] : undefined;
                    return (
                      <ChoiceRow
                        key={key} chosen={key === chosenKey} disabled={!pickable} onPick={() => { if (key !== chosenKey) onAgent(line.agent, line.profile); }}
                        after={showLeft ? <span className="text-body text-muted-foreground">{itemLeftWord(t, line.left)}</span> : null} under={why ? t(why) : null}
                        data-desk-agent={one.id} data-desk-agent-line={key} data-desk-agent-line-refused={line.refused ?? undefined} data-desk-agent-state={one.state}
                      >
                        <span className="flex min-w-0 items-center gap-xs"><AgentItemLabel kind={one.id} label={agentLabel(one)} profile={line.name} badge={line.badge} className="truncate" /></span>
                      </ChoiceRow>
                    );
                  })}
                  {unable.map((one) => (
                    <ChoiceRow key={`unable:${one.id}`} chosen={false} disabled onPick={() => undefined} under={one.reason} data-desk-agent={one.id} data-desk-agent-unable={one.id}>
                      <span className="flex min-w-0 items-center gap-xs"><AgentItemLabel kind={one.id} label={one.label} profile={null} className="truncate" /></span>
                    </ChoiceRow>
                  ))}
                </div>
              )}
              {load}
              {agent && model && model.choices.length > 0 ? (
                <div role="radiogroup" aria-label={t("desk.bar.model")} className="shrink-0" data-desk-agent-sheet-part="model">
                  <ChoiceHead>{t("desk.bar.model")}</ChoiceHead>
                  {model.choices.map((choice) => (
                    <ChoiceRow key={choice.id} chosen={choice.id === model.value} byDefault={choice.id === model.byDefault} onPick={() => { if (choice.id !== model.value) onModel(model.sends(choice.id)); }} data-bar-choice={choice.id}>
                      {choice.label}
                    </ChoiceRow>
                  ))}
                </div>
              ) : null}
              {agent && effort && effort.choices.length > 0 ? (
                <div className="flex shrink-0 flex-col gap-xs" data-desk-agent-sheet-part="effort">
                  <ChoiceHead>{t("desk.bar.effort")}</ChoiceHead>
                  <EffortStrip efforts={effort.choices} value={effort.value ?? ""} byDefault={effort.byDefault} label={t("desk.bar.effort")} onPick={(id) => { if (id && id !== effort.value) onEffort(effort.sends(id)); }} mark={(id) => ({ "data-bar-choice": id })} />
                </div>
              ) : null}
            </div>
          </SheetContent>
        </Sheet>
      ) : null}
    </span>
  );
}

/** An agent a definition file adds that a bot's agent menu lists dimmed, with why it cannot talk (mission-164). */
export type UnableAgent = { id: string; label: string; reason: string };

/** A slot of the bar that shows its value and cannot be changed here, with why on hover; no chevron, since it opens nothing. */
function BarValue({ name, hint, first = false, children, ...data }: { name: string; hint: string; /** Gives way before the others, as `BarMenu`'s. */ first?: boolean; children: ReactNode } & Record<`data-${string}`, string>) {
  return (
    <Hint label={hint}>
      <span tabIndex={0} aria-label={`${name} · ${hint}`} className={cn("flex min-w-0 items-center gap-xxs whitespace-nowrap rounded-md px-xs text-caption text-subtle-foreground", "h-(--size-control-compact)", first ? "shrink-[4]" : "shrink")} {...data}>
        {/* A narrow bar cuts a value with `…` on one line, as `BarMenu` does, rather than wrapping it over its neighbour. */}
        {typeof children === "string" ? <span className="min-w-0 truncate">{children}</span> : children}
      </span>
    </Hint>
  );
}

/**
 * A model or effort menu's rows, a session's bar's and a bot box's alike: the one the slot shows is checked, a press on
 * it changes nothing, and the row the agent runs by default (`byDefault`) wears its dot.
 */
function ChoiceRows({ choices, slot, onPick }: { choices: readonly DeskChoice[]; slot: ShownChoice; onPick: (value: string) => void }) {
  return (
    <DropdownMenuRadioGroup value={slot.value ?? ""} onValueChange={(value) => value !== slot.value && onPick(value)}>
      {choices.map((choice) => (
        <DropdownMenuRadioItem key={choice.id} value={choice.id} indicator="check" data-bar-choice={choice.id}>{choice.label}{choice.id === slot.byDefault ? <DefaultMark hint className="-ml-sm" /> : null}</DropdownMenuRadioItem>
      ))}
    </DropdownMenuRadioGroup>
  );
}

/**
 * One slot of a session's bar: the value the session runs with (null for the
 * CLI's own) and its name, the choice the agent runs by default
 * (`byDefault`, whose menu row wears its dot), the choices a change can make, why a menu has no
 * list while it has none (`missing`: still being read, the agent is signed
 * out, or it could not be read), and, for a slot the agent changes only in a
 * menu of its own, why it cannot change here.
 */
export type SessionBarSlot = ShownChoice & { choices: readonly DeskChoice[]; missing: "loading" | "signed_out" | "unavailable" | null; fixed: string | null };

/**
 * What a slot's menu says in place of a list it does not have (the approved
 * mockup's scenes 2 and 3): reading it, with a turning mark, or that it could
 * not be read, with what still works: signing the agent in (`signIn`, its
 * command), or the command that changes it in the terminal.
 */
function BarListState({ missing, agent, command, signIn }: { missing: NonNullable<SessionBarSlot["missing"]>; agent: string; command: string | null; signIn: ReactNode }) {
  const { t } = useInterfaceTranslation();
  if (missing === "loading") {
    return (
      <div role="status" className="flex items-center gap-sm px-sm py-sm text-body text-foreground" data-session-bar-list="loading">
        <LoaderCircleIcon aria-hidden="true" className="size-(--size-icon-sm) animate-spin text-muted-foreground" />
        {t("desk.bar.listLoading")}
      </div>
    );
  }
  const after = missing === "signed_out" ? t("desk.bar.listSignIn", { agent }) : command ? t("desk.bar.listTerminal", { command }) : null;
  return (
    <div className="flex items-start gap-sm px-sm py-sm" data-session-bar-list={missing}>
      <CircleAlertIcon aria-hidden="true" className="mt-xxs size-(--size-icon-sm) shrink-0 text-warning" />
      <div className="flex min-w-0 flex-col gap-xxs">
        <span className="text-body text-foreground">{t("desk.bar.listUnavailable")}</span>
        {after ? <span className="whitespace-normal break-keep text-caption text-muted-foreground">{after}</span> : null}
        {missing === "signed_out" && signIn ? <div className="mt-xs">{signIn}</div> : null}
      </div>
    </div>
  );
}

/**
 * Under a session's input (mission-106): the bar Desk's composer has, with
 * the agent shown and fixed, since a session keeps the agent it runs. The
 * model and the effort are menus while the agent changes them by a typed
 * line in a running session (`[switch]` of its definition), each pick sent
 * as that line and shown as the session's once typed; `switchHint` says the
 * line a change types. A slot the agent changes only in its own menu shows
 * its value and says so on hover. `held` waits while a send is on its way.
 */
export function SessionAgentBar({ agent, model, effort, switchHint, signIn = null, held = false, open = null, onModel, onEffort }: {
  agent: { kind: string; label: string };
  model: SessionBarSlot;
  effort: SessionBarSlot;
  /** The command a change types, named in each menu's hint. */
  switchHint: { model: string | null; effort: string | null };
  /** The agent's sign-in command, which a menu whose list a sign-out kept from being read shows. */
  signIn?: ReactNode;
  held?: boolean;
  /** Opens one menu, for review. */
  open?: "model" | "effort" | null;
  onModel: (model: string) => void;
  onEffort: (effort: string) => void;
}) {
  const { t } = useInterfaceTranslation();
  const slot = (which: "model" | "effort", one: SessionBarSlot, pick: (value: string) => void) => {
    const name = t(which === "model" ? "desk.bar.model" : "desk.bar.effort");
    // The model and effort give way before the agent, whose mark stays.
    if (one.fixed !== null) return <BarValue first name={name} hint={one.fixed} data-session-bar={which} data-session-bar-fixed="true">{one.label ?? name}</BarValue>;
    const command = switchHint[which];
    return (
      // The effort's words are short and kept whole (`Xhigh`); a long model gives way first.
      <BarMenu first={which === "model"} whole={which === "effort"} name={name} hint={command ? t("desk.bar.switchHint", { command }) : name} value={one.label ?? name} open={open === which ? true : undefined} wide={one.missing !== null} disabled={held} data-session-bar={which}>
        {one.missing ? <BarListState missing={one.missing} agent={agent.label} command={command} signIn={signIn} /> : <ChoiceRows choices={one.choices} slot={one} onPick={pick} />}
      </BarMenu>
    );
  };
  return (
    <div className="flex min-w-0 items-center justify-end gap-xxs" data-session-agent-bar={agent.kind}>
      <BarValue name={t("desk.bar.agent")} hint={t("desk.bar.agentFixed")} data-session-bar="agent"><AgentMark kind={agent.kind} />{agent.label}</BarValue>
      {slot("model", model, onModel)}
      {slot("effort", effort, onEffort)}
    </div>
  );
}
