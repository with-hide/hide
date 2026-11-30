// What's new scene for a pane's conversation (1.3.0): an agent's pane shows
// its terminal, the agent's own screen with its tool calls and its words; the
// pointer presses the round bubble in the pane's head (`MessageCircleMore`,
// ⌘J), and the same words turn into the conversation, the operator's line
// sliding over to its bubble, the tool calls folding into one gray line and
// the agent's words staying as its rows. A moment later the bubble is pressed
// again and the conversation turns back into the terminal. The conversation
// is the pane's own (`ThreadView` over `threadLines`), and the work is an
// example, never the operator's.

import { MessageCircleMoreIcon } from "lucide-react";
import { useMemo, type CSSProperties } from "react";
import { AgentMark } from "../../AgentMark";
import { threadLines } from "../../desk";
import { useComposerTray } from "../../deskComposer";
import { useInterfaceTranslation } from "../../i18n/translator";
import { ThreadView } from "../desk/thread-view";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { ScenePointer } from "./pointer";
import { SCENE_CSS, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const CONVERSATION_LOOP_MS = 10_000;
/** The pointer comes to the bubble and presses it; the terminal turns into the conversation. */
const POINT = 500;
const PRESS = 1_300;
const TURNED = 2_300;
/** It presses the bubble again; the conversation turns back into the terminal. */
const BACK_POINT = 6_200;
const BACK = 7_000;
const BACK_DONE = 8_000;
/** The moment a still picture shows: the conversation standing. */
export const CONVERSATION_STILL_MS = 4_000;

/** The commands the agent ran, as its screen names them: code, in no language. */
const READ = "src/auth/session.ts";
const TEST = "pnpm test auth";
/** What they printed, as the agent's screen shows it. */
const READ_OUT = "Read 120 lines";
const TEST_OUT = "12 passed";

const ease = (x: number) => 1 - (1 - x) ** 3;
const between = (at: number, from: number, to: number) => ease(Math.min(1, Math.max(0, (at - from) / (to - from))));

/** How far the pane has turned into its conversation at `at`: 0 the terminal, 1 the conversation. */
function conversationTurn(at: number): number {
  if (at < BACK) return between(at, PRESS, TURNED);
  return 1 - between(at, BACK, BACK_DONE);
}

const noop = () => undefined;

export function ConversationScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const turn = conversationTurn(at);
  const prompt = t("whatsNewScene.conversation.prompt"), reply = t("whatsNewScene.conversation.reply"), ask = t("whatsNewScene.conversation.ask");
  const lines = useMemo(() => threadLines([
    { sessionUpdate: "user_message_chunk", content: { type: "text", text: prompt } },
    { sessionUpdate: "tool_call", toolCallId: "read", kind: "read", title: `Read ${READ}`, status: "completed", locations: [{ path: READ }] },
    { sessionUpdate: "tool_call", toolCallId: "test", kind: "execute", title: TEST, status: "completed", rawInput: { command: TEST } },
    { sessionUpdate: "agent_message_chunk", content: { type: "text", text: `${reply} ${ask}` } },
  ]), [prompt, reply, ask]);
  const tray = useComposerTray();
  // The bubble is pressed in from the first press to the second; the screen under it follows.
  const open = at >= PRESS && at < BACK;
  const pressed = (at >= PRESS && at < PRESS + 500) || (at >= BACK && at < BACK + 500);
  const beat = turn === 0 ? "terminal" : turn === 1 ? "conversation" : "turning";
  return (
    <div className="relative flex aspect-[2/1] min-w-0 flex-col overflow-hidden bg-background text-foreground" data-whats-new-scene="conversation" data-scene-beat={beat} aria-hidden>
      <style>{SCENE_CSS}</style>
      <header className="flex h-(--size-pane-header) shrink-0 items-center gap-sm border-b border-border bg-card px-sm text-caption">
        <StatusMark mark="turn" />
        <AgentMark kind="claude" />
        <span className="min-w-0 flex-1 truncate">{t("whatsNewScene.conversation.title")}</span>
        <Button variant={open ? "tint" : "ghost"} size="icon-sm" aria-pressed={open} data-scene-toggle={open ? "on" : "off"}><MessageCircleMoreIcon /></Button>
      </header>
      <div className="relative min-h-0 flex-1">
        <Terminal turn={turn} prompt={prompt} reply={reply} ask={ask} />
        <div className="absolute inset-0 flex bg-background" style={{ opacity: turn, transform: `translateY(${(1 - turn) * 0.75}em)`, visibility: turn === 0 ? "hidden" : "visible" }} inert data-scene-conversation>
          <ThreadView job={null} lines={lines} composer={{ value: "", tray, onChange: noop, onSend: noop }} onMission={noop} outputOf={(output) => output} onOutput={noop} onSession={noop} onCopy={() => Promise.resolve(true)} />
        </div>
      </div>
      <ScenePointer left={94} top={6} shown={(at >= POINT && at < PRESS + 700) || (at >= BACK_POINT && at < BACK + 700)} pressed={pressed} />
    </div>
  );
}

/**
 * The agent's own screen: the operator's line, the calls it ran and what they
 * printed, and its words. While the pane turns, the operator's line slides
 * toward its bubble, the calls fold away and the words stay where the
 * conversation's rows come in.
 */
function Terminal({ turn, prompt, reply, ask }: { turn: number; prompt: string; reply: string; ask: string }) {
  const gone = 1 - turn;
  const fold: CSSProperties = { opacity: gone * gone, transform: `scaleY(${gone})`, transformOrigin: "top", maxHeight: `${gone * 1.6}em` };
  return (
    <div className="absolute inset-0 flex flex-col gap-xxs overflow-hidden p-md font-mono text-caption text-subtle-foreground" style={{ opacity: gone, visibility: turn === 1 ? "hidden" : "visible" }} data-scene-terminal>
      {/* A spacer growing by the turn's fraction of the free width carries the line from the left edge to the bubble's place at the right. */}
      <span className="flex min-w-0">
        <span style={{ flexGrow: turn }} />
        <span className="truncate rounded-xs bg-secondary px-xs text-foreground">{`> ${prompt}`}</span>
      </span>
      <span className="truncate" style={fold}><span className="text-success">⏺</span>{` Read(${READ})`}</span>
      <span className="truncate" style={fold}>{`  ⎿  ${READ_OUT}`}</span>
      <span className="truncate" style={fold}><span className="text-success">⏺</span>{` Bash(${TEST})`}</span>
      <span className="truncate" style={fold}>{`  ⎿  ${TEST_OUT}`}</span>
      <span className="break-keep text-foreground" style={{ transform: `translateY(${turn * 2.5}em)` }}>{`⏺ ${reply} ${ask}`}</span>
    </div>
  );
}
