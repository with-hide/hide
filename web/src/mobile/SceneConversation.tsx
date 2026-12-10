// A few messages as the phone's conversation draws them, for a page that shows the phone (What's new, a practice chapter): the
// desktop's conversation (`ThreadView`) at the phone's size, over the lines the phone's reader makes of them (`phoneLines`), as a
// session's detail draws its own (mission-135 tray-phone). Drawn only: no box, nothing to press.
import { useMemo } from "react";
import { ThreadView } from "../components/desk/thread-view";
import { keepSent, type SentAttachment } from "../deskComposer";
import { phoneLines } from "./messages";
import type { ConversationMessage, PhoneThreadUpdate } from "./protocol";

const NO_UPDATES: readonly PhoneThreadUpdate[] = [];
const noop = () => undefined;

/**
 * `messages` are read as a computer before the thread sends them, or `updates` as the thread a computer sends; `files` are the files
 * each operator's message attached, by its place in `messages`, each kept under a sent file's name so the message draws it as one
 * this phone sent, its picture included.
 */
export function SceneConversation({ messages, updates = NO_UPDATES, agent, files = [] }: { messages: readonly ConversationMessage[]; updates?: readonly PhoneThreadUpdate[]; agent: string | null; files?: readonly (readonly SentAttachment[] | undefined)[] }) {
  const lines = useMemo(() => {
    const said = messages.map((message, at) => {
      const attached = files[at];
      if (!attached?.length) return message;
      return { ...message, files: attached.map((file, index) => {
        const stage = `${sceneStage(at)}-${index}`;
        keepSent(stage, file.name, file.preview);
        return `${stage}-${file.name}`;
      }) };
    });
    return phoneLines({ messages: said, updates: [...updates], parts: {}, sessions: {}, before: null }, []).lines;
  }, [messages, updates, files]);
  return <ThreadView job={null} agent={agent} lines={lines} views={null} composer={null} size="phone" onMission={noop} outputOf={(output) => output} onOutput={noop} onSession={noop} onCopy={() => Promise.resolve(true)} />;
}

/** The stage a scene's message keeps its files under: a sent file's shape, one for each message. */
function sceneStage(at: number): string {
  return `5ce9e000-0000-4000-8000-${String(at).padStart(12, "0")}`;
}
