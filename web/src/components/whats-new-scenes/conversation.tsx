// What's new scene for a pane's conversation (1.3.0; the rail's letter and the
// question line 1.4.0), with a Codex session, beat by beat:
//   terminal   Codex's own screen: the operator's line, the calls it ran
//              and its reply as raw monospace, Markdown marks and all;
//   turn       the pointer presses the round bubble in the pane's head
//              (`MessageCircleMore`, ⌘J) and the same words turn into the
//              conversation: the operator's line slides to its bubble, the
//              calls fold into one gray line, the screenshot the agent opened
//              (`hide file open`) is its View's tile, and the reply becomes
//              formatted words (bold, a list, inline code);
//              Its steps stand on the message's activity rail: the read
//              and the run, and the letter it sent a review session, by name;
//   background the tests the agent left running end, as their one gray line
//              (`BackgroundEndLine`, `백그라운드 명령 끝남 · 테스트 · 15초`),
//              and what it asks stands at the foot as one sentence that
//              reads alone (`ThreadAsks`), which the answer then answers;
//   answer     the pointer presses 📎, a screenshot and `error.log` join the
//              box, a short reply is typed and sent, and the sent message
//              shows the thumbnail and the file over its bubble;
//   picture    the pointer presses the thumbnail, it opens large over the
//              pane as the conversation's picture viewer draws it, and closes.
// The conversation is the pane's own (`ThreadView` over `threadLines`, the
// composer's tray and sent files, Codex's logo and name from `agentProductName`);
// a pane's reply box shows no context meter, which only a Hide Bot thread's
// does, so none is drawn. The work is an example, never the operator's, and
// nothing in it is pressed for real.

import { MessageCircleMoreIcon, XIcon } from "lucide-react";
import { useMemo, useRef, type CSSProperties } from "react";
import { AgentMark } from "../../AgentMark";
import { threadLines, type AcpSessionUpdate, type ThreadHidePart } from "../../desk";
import { keepSent, type ComposerTray, type TrayFile } from "../../deskComposer";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { ThreadView } from "../desk/thread-view";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { ScenePointer, usePointerAt } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";
import loginError from "./login-error.svg?raw";
import loginFixed from "./login-fixed.svg?raw";

/** One loop, in ms: the beats below fall inside it. */
export const CONVERSATION_LOOP_MS = 13_500;
/** The pointer comes to the bubble and presses it; the terminal turns into the conversation. */
const POINT = 500;
const PRESS = 1_300;
const TURNED = 2_300;
/** The tests left in the background end. */
const BACKGROUND = 3_300;
/** The pointer presses 📎; the screenshot and the log join the box. */
const ATTACH_POINT = 4_200;
const ATTACH = 4_800;
const ATTACHED = 5_100;
/** The reply is typed, then sent. */
const TYPE = 5_400;
const TYPED = 7_000;
const SEND = 7_700;
const SENT = 7_900;
/** The pointer presses the sent thumbnail; it opens large, then ✕ closes it. */
const THUMB = 9_000;
const OPENED = 9_200;
const CLOSE = 11_200;
const CLOSED = 11_500;
/** The moment a still picture shows: the answer sent, its picture and file over the bubble. */
export const CONVERSATION_STILL_MS = 12_500;

/** The commands the agent ran, as its screen names them: code, in no language. */
const READ = "src/auth/session.ts";
const TEST = "pnpm test auth";
const TEST_OUT = "Running in the background";
/** How Codex's screen heads the files it read, its own word in every language. */
const EXPLORED = "Explored";
/** The files the operator attaches: a screenshot and a log, named as files are, in no language. */
const PICTURE = "login.png";
const LOG = "error.log";
const LOG_BYTES = 18_400;
/** The stage a composer sent them under (`keepSent`), so the sent bubble finds the thumbnail as a real send does. */
const STAGE = "0b7c3e52-8f1a-4c4e-9d6b-5a2f7e1c9d30";
const SENT_DIR = "/Users/me/.hide/sent";

// The screenshots: a sign-in page drawn as shapes, so it reads the same in every language; the operator's with the
// error banner still up, the agent's after its fix. Picture content, not the screen's own colors, so they are files.
const SCREENSHOT_SVG = loginError;
const SCREENSHOT = `data:image/svg+xml;base64,${btoa(SCREENSHOT_SVG)}`;
/** The agent's screenshot, opened as a View (`hide file open`); its tile draws the picture its output carries. */
const AGENT_SHOT = "shots/login-fixed.png";
/**
 * When the agent answered, a little before the page drew the scene, so its question says it was asked moments ago
 * (`20초 전`) and finds the answer it stands under, as a live question does.
 */
const ANSWERED_AT = Date.now() - 40_000;
/** The session's agent: Codex, whose logo and product name the conversation's own parts draw. */
const AGENT = "codex";
/** The review session the agent wrote to: a name, in no language. */
const REVIEWER = "login-review";
const LETTER = `hide letter send ${REVIEWER} --kind request`;

const AGENT_PART: ThreadHidePart = {
  kind: "view",
  view_id: "scene-shot",
  target: "view:scene-shot",
  output: { id: AGENT_SHOT, kind: "image", label: "login-fixed.png", thumb: `data:image/svg+xml;base64,${btoa(loginFixed)}`, seen: true, pr_state: null, device_id: null, checkout: null, path: AGENT_SHOT, url: null },
};

/** The screenshot kept as the composer keeps a sent picture, once per page, so the sent bubble draws its thumbnail. */
let kept = false;
function keepScreenshot(): void {
  if (kept) return;
  kept = true;
  keepSent(`${STAGE}-0`, PICTURE, new Blob([SCREENSHOT_SVG], { type: "image/svg+xml" }));
}

const ease = (x: number) => 1 - (1 - x) ** 3;
const between = (at: number, from: number, to: number) => ease(Math.min(1, Math.max(0, (at - from) / (to - from))));
const noop = () => undefined;
const NO_ASKS: { id: string; text: string; at_unix_ms: number }[] = [];

/** The beat `at` falls in, as the scene marks it for a test and the gallery. */
function beatOf(at: number): string {
  if (at < PRESS) return "terminal";
  if (at < TURNED) return "turning";
  if (at < ATTACH) return at < BACKGROUND ? "conversation" : "background";
  if (at < SENT) return "answer";
  if (at >= OPENED && at < CLOSED) return "picture";
  return "sent";
}

/** The box's files at `at`: none, the two read in, then none once sent. */
function trayAt(at: number): ComposerTray {
  const files: TrayFile[] = at >= ATTACHED && at < SENT ? [
    { id: "picture", name: PICTURE, size: 212_000, preview: SCREENSHOT, state: "ready", read: 212_000 },
    { id: "log", name: LOG, size: LOG_BYTES, preview: null, state: "ready", read: LOG_BYTES },
  ] : [];
  return { files, add: noop, remove: noop, outgoing: () => null, clear: noop };
}

/** The reply as typed by `at`, a whole letter at a time. */
function typed(words: string, at: number): string {
  if (at < TYPE || at >= SENT) return "";
  const letters = Array.from(words);
  return letters.slice(0, Math.round(letters.length * Math.min(1, (at - TYPE) / (TYPED - TYPE)))).join("");
}

/** What the pointer goes to at `at`, by the part's mark in the scene, or null where it rests. */
function pointerTarget(at: number): string | null {
  if (at < ATTACH_POINT) return "[data-scene-toggle]";
  if (at < TYPED) return "[data-desk-composer-attach]";
  if (at < SENT + 300) return "[data-desk-composer-send]";
  if (at < OPENED + 600) return '[data-desk-sent-attachments] [data-desk-attachment-kind="image"]';
  return "[data-scene-picture-close]";
}

const POINTER_SHOWN = (at: number) => (at >= POINT && at < PRESS + 700) || (at >= ATTACH_POINT && at < CLOSED + 300);
const POINTER_PRESSED = (at: number) => [PRESS, ATTACH, SEND, THUMB, CLOSE].some((press) => at >= press && at < press + 500);
/** Before a part is measured: the bubble's place in the head. */
const POINTER_FALLBACK = { left: 94, top: 6 };

export function ConversationScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const scene = useRef<HTMLDivElement>(null);
  const turn = at < PRESS ? 0 : between(at, PRESS, TURNED);
  const prompt = t("whatsNewScene.conversation.prompt"), reply = t("whatsNewScene.conversation.reply"), tests = t("whatsNewScene.conversation.tests"), answer = t("whatsNewScene.conversation.answer");
  const letter = t("whatsNewScene.conversation.letter"), question = t("whatsNewScene.conversation.question");
  const background = at >= BACKGROUND, sent = at >= SENT;
  if (sent) keepScreenshot();
  const lines = useMemo(() => {
    const updates: AcpSessionUpdate[] = [
      { sessionUpdate: "user_message_chunk", content: { type: "text", text: prompt } },
      { sessionUpdate: "tool_call", toolCallId: "read", kind: "read", title: `Read ${READ}`, status: "completed", locations: [{ path: READ }] },
      { sessionUpdate: "tool_call", toolCallId: "test", kind: "execute", title: TEST, status: "completed", rawInput: { command: TEST } },
      { sessionUpdate: "tool_call", toolCallId: "shot", kind: "execute", title: `hide file open ${AGENT_SHOT}`, status: "completed", rawInput: { command: `hide file open ${AGENT_SHOT}` } },
      { sessionUpdate: "tool_call", toolCallId: "letter", kind: "execute", title: LETTER, status: "completed", rawInput: { command: LETTER } },
      { sessionUpdate: "agent_message_chunk", content: { type: "text", text: reply }, _meta: { hide: { at_ms: ANSWERED_AT } } },
    ];
    if (background) updates.push({ sessionUpdate: "tool_call", toolCallId: "bg:test", title: "", _meta: { hide: { background_end: { kind: "command", result: "ended", duration_ms: 15_000, description: tests, call: "test" } } } });
    // A composer's send: the files as the quoted paths it typed before the words, as the agent's record keeps them.
    if (sent) updates.push({ sessionUpdate: "user_message_chunk", content: { type: "text", text: `"${SENT_DIR}/${STAGE}-0-${PICTURE}" "${SENT_DIR}/${STAGE}-1-${LOG}" ${answer}` } });
    return threadLines(updates, { shot: AGENT_PART, letter: { kind: "letter", target: `letter:${REVIEWER}`, peer: { name: REVIEWER, mark: null, agent_kind: AGENT, pane_id: null }, body: letter, letterKind: "request" } });
  }, [prompt, reply, tests, answer, letter, background, sent]);
  // What it asks, once its tests have ended and until the answer is sent: one sentence Hide AI wrote that reads alone.
  const asks = useMemo(() => (background && !sent ? [{ id: "scene-ask", text: question, at_unix_ms: ANSWERED_AT + 20_000 }] : NO_ASKS), [background, sent, question]);
  const pointer = usePointerAt(scene, pointerTarget(at), POINTER_FALLBACK, at);
  const open = at >= PRESS;
  const picture = at >= OPENED && at < CLOSED ? 1 : at >= CLOSE && at < CLOSED ? 1 - between(at, CLOSE, CLOSED) : 0;
  const shownPicture = at >= OPENED && at < CLOSED ? (at < CLOSE ? between(at, OPENED, OPENED + 250) : picture) : 0;
  return (
    <div ref={scene} className={cn("relative flex min-w-0 flex-col overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="conversation" data-scene-beat={beatOf(at)} aria-hidden>
      <style>{SCENE_CSS}</style>
      <header className="flex h-(--size-pane-header) shrink-0 items-center gap-sm border-b border-border bg-card px-sm text-caption">
        <StatusMark mark="turn" />
        <AgentMark kind={AGENT} />
        <span className="min-w-0 flex-1 truncate">{t("whatsNewScene.conversation.title")}</span>
        <Button variant={open ? "tint" : "ghost"} size="icon-sm" aria-pressed={open} data-scene-toggle={open ? "on" : "off"}><MessageCircleMoreIcon /></Button>
      </header>
      <div className="relative min-h-0 flex-1">
        <Terminal turn={turn} prompt={prompt} reply={reply} />
        <div className="absolute inset-0 flex bg-background" style={{ opacity: turn, transform: `translateY(${(1 - turn) * 0.75}em)`, visibility: turn === 0 ? "hidden" : "visible" }} inert data-scene-conversation>
          <ThreadView job={null} agent={AGENT} lines={lines} composer={{ value: typed(answer, at), tray: trayAt(at), onChange: noop, onSend: noop }} onMission={noop} outputOf={(output) => output} onOutput={noop} onSession={noop} onCopy={() => Promise.resolve(true)} asks={asks} onAsk={noop} />
        </div>
        {shownPicture > 0 ? <LargePicture shown={shownPicture} /> : null}
      </div>
      <ScenePointer left={pointer.left} top={pointer.top} shown={POINTER_SHOWN(at)} pressed={POINTER_PRESSED(at)} />
    </div>
  );
}

/**
 * The sent picture opened large, as the conversation's viewer draws it
 * (`ImagePreview`: the scrim with its blur, the name on its small surface at
 * the top left, ✕ at the top right, the picture whole in its room), here over
 * the pane alone, since the scene is a drawing in a window and not the window.
 */
function LargePicture({ shown }: { shown: number }) {
  return (
    <div className="absolute inset-0 z-[1] flex flex-col bg-scrim backdrop-blur-(--blur-scrim)" style={{ opacity: shown }} data-scene-picture>
      <div className="flex shrink-0 items-center justify-between gap-sm p-sm">
        <span className="min-w-0 truncate rounded-full bg-popover px-sm py-xxs text-caption text-foreground shadow-overlay">{PICTURE}</span>
        <Button variant="outline" size="icon-sm" className="rounded-full shadow-overlay" data-scene-picture-close><XIcon aria-hidden="true" /></Button>
      </div>
      <div className="flex min-h-0 flex-1 items-center justify-center px-xl pb-md">
        <img src={SCREENSHOT} alt="" className="max-h-full max-w-full rounded-sm object-contain shadow-modal dark:shadow-overlay" style={{ transform: `scale(${0.9 + shown * 0.1})` }} />
      </div>
    </div>
  );
}

/**
 * The agent's own screen: the operator's line, the calls it ran and what they
 * printed, and its reply as the terminal prints it, monospace with its
 * Markdown marks. While the pane turns, the operator's line slides toward its
 * bubble, the calls fold away and the reply moves to where the conversation's
 * words come in.
 */
function Terminal({ turn, prompt, reply }: { turn: number; prompt: string; reply: string }) {
  const gone = 1 - turn;
  const fold: CSSProperties = { opacity: gone * gone, transform: `scaleY(${gone})`, transformOrigin: "top", maxHeight: `${gone * 1.6}em` };
  const [first, ...rest] = reply.split("\n").filter((line) => line.trim() !== "");
  return (
    <div className="absolute inset-0 flex flex-col gap-xxs overflow-hidden p-md font-mono text-caption text-subtle-foreground" style={{ opacity: gone, visibility: turn === 1 ? "hidden" : "visible" }} data-scene-terminal>
      {/* A spacer growing by the turn's fraction of the free width carries the line from the left edge to the bubble's place at the right. */}
      <span className="flex min-w-0">
        <span style={{ flexGrow: turn }} />
        <span className="truncate rounded-xs bg-secondary px-xs text-foreground">{`› ${prompt}`}</span>
      </span>
      <span className="truncate" style={fold}><span className="text-success">•</span>{` ${EXPLORED}`}</span>
      <span className="truncate whitespace-pre" style={fold}>{`  └ Read ${READ}`}</span>
      <span className="truncate" style={fold}><span className="text-success">•</span>{` Ran ${TEST}`}</span>
      <span className="truncate whitespace-pre" style={fold}>{`  └ ${TEST_OUT}`}</span>
      <span className="truncate" style={fold}><span className="text-success">•</span>{` Ran hide file open ${AGENT_SHOT}`}</span>
      <span className="truncate" style={fold}><span className="text-success">•</span>{` Ran ${LETTER}`}</span>
      <span className="flex flex-col text-foreground" style={{ transform: `translateY(${turn * 2.5}em)` }} data-scene-terminal-reply>
        <span className="break-keep whitespace-pre-wrap">{`• ${first ?? ""}`}</span>
        {rest.map((line, index) => <span key={index} className={cn("break-keep whitespace-pre-wrap pl-[2ch]")}>{line}</span>)}
      </span>
    </div>
  );
}
