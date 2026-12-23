// One invented conversation that both the phone and the desktop draw (mission-131 phone-rail): the operator's ask, a
// thought and a run of calls, the agent's words, a new session, a letter out and its answer in, that session's end, and
// the closing words. The phone's detail takes it as the phone's wire sends it; the desktop takes the lines the same
// reader makes of it, so the two screens draw one conversation.
import type { AcpSessionUpdate, DeskSessionRef, ThreadHidePart } from "../desk";
import { hidePart } from "../threadView";
import type { Conversation, PhoneThreadUpdate } from "../mobile/protocol";

const MINUTE = 60_000;

/** The conversation as the phone's wire sends it, its first words `minutes` ago. */
export function railConversation(now: number, minutes = 8): Conversation {
  const start = now - minutes * MINUTE;
  let id = 0;
  const at = (seconds: number) => ({ hide: { at_ms: start + seconds * 1000 } });
  const push = (update: AcpSessionUpdate): PhoneThreadUpdate => ({ id: (id += 1), update });
  const words = (who: "user_message_chunk" | "agent_message_chunk", text: string, seconds: number) => push({ sessionUpdate: who, content: { type: "text", text }, messageId: `m${id + 1}`, _meta: at(seconds) } as AcpSessionUpdate);
  const call = (toolCallId: string, kind: "read" | "edit" | "execute" | "search", title: string, seconds: number, command?: string) => push({ sessionUpdate: "tool_call", toolCallId, kind, title, status: "completed", ...(command ? { rawInput: { command } } : {}), _meta: at(seconds) } as AcpSessionUpdate);
  const updates: PhoneThreadUpdate[] = [
    words("user_message_chunk", "로그인 만료 버그 고쳐 주고, 고치면 리뷰 세션 하나 띄워서 봐 달라고 해 줘", 0),
    push({ sessionUpdate: "agent_thought_chunk", content: { type: "text", text: "만료 시간을 어디서 읽는지부터 본다." }, _meta: at(2) } as AcpSessionUpdate),
    call("c1", "search", "Grep expires_at", 6),
    call("c2", "read", "Read web/src/auth.ts", 9),
    call("c3", "edit", "Edit web/src/auth.ts", 30),
    call("c4", "execute", "Bash", 41, "pnpm --dir web test auth"),
    words("agent_message_chunk", "원인을 찾았어요. 세션 만료 시간을 초가 아니라 밀리초로 읽고 있었어요. 고쳤고 테스트도 통과했어요.", 60),
    call("h1", "execute", "Bash", 64, "hide agent spawn --parent here --name login-review …"),
    call("h2", "execute", "Bash", 66, "hide letter send login-review --kind request …"),
    push({ sessionUpdate: "user_message_chunk", content: { type: "text", text: "리뷰 끝났어요. 만료가 0일 때 바로 로그아웃되는 경우 하나만 고치면 돼요." }, _meta: { hide: { origin: "letter", from: "login-review", kind: "report", at_ms: start + 4 * MINUTE } } } as AcpSessionUpdate),
    push({ sessionUpdate: "user_message_chunk", content: { type: "text", text: "✓ login-review" }, _meta: { hide: { notice: { name: "login-review", stopped: false, reason: null }, at_ms: start + 4 * MINUTE + 5000 } } } as AcpSessionUpdate),
    call("c5", "edit", "Edit web/src/auth.ts", 4 * 60 + 20),
    call("c6", "execute", "Bash", 4 * 60 + 40, "pnpm --dir web test auth"),
    words("agent_message_chunk", "리뷰 지적까지 반영했어요. 만료가 0이면 이제 새 토큰을 받아요. PR을 열어 둘게요.", 5 * 60),
  ];
  return {
    messages: [],
    updates,
    parts: {
      h1: { kind: "spawn", name: "login-review", intent: "login-review", agent_id: "agent-412" },
      h2: { kind: "letter", to: "login-review", body: "auth.ts 만료 계산 고친 거 리뷰해 줘. 테스트는 통과했어요.", letter_kind: "request", reply_to: null },
    },
    sessions: {
      "agent-412": { pane_id: "p-review", machine: "gallery-mac", name: "login-review" },
      "login-review": { pane_id: "p-review", machine: "gallery-mac", name: "login-review" },
    },
    before: null,
  };
}

/** The same conversation as the desktop's session thread reads it: its updates, and each `hide` call as its part. */
export function railDeskThread(now: number): { updates: AcpSessionUpdate[]; parts: Record<string, ThreadHidePart> } {
  const conversation = railConversation(now);
  const session = (name: string): DeskSessionRef => ({ name: conversation.sessions[name]?.name ?? name, mark: "done", agent_kind: "claude", pane_id: conversation.sessions[name]?.pane_id ?? null });
  const parts = Object.fromEntries(Object.entries(conversation.parts).flatMap(([id, part]) => {
    const drawn = hidePart(part, { session, plan: null, missions: undefined });
    return drawn ? [[id, drawn] as const] : [];
  }));
  return { updates: conversation.updates.map(({ update }) => update), parts };
}

/**
 * Hide's own notices in a conversation (mission-135 hide-notice), as the phone's wire sends them: one notice and the
 * agent's answer to it, then three that came one after another with nothing between, and the agent's answer. Invented
 * text, so a capture shows no session of the operator's.
 */
export function noticeConversation(now: number): Conversation {
  const start = now - 12 * MINUTE;
  let id = 0;
  const push = (update: AcpSessionUpdate): PhoneThreadUpdate => ({ id: (id += 1), update });
  const words = (who: "user_message_chunk" | "agent_message_chunk", text: string, seconds: number) => push({ sessionUpdate: who, content: { type: "text", text }, messageId: `m${id + 1}`, _meta: { hide: { at_ms: start + seconds * 1000 } } } as AcpSessionUpdate);
  const notice = (kind: "progress" | "request" | "report", word: string, summary: string, seconds: number) => push({ sessionUpdate: "user_message_chunk", content: { type: "text", text: `🦉 Hide ${word}: ${summary} · hide inbox` }, messageId: `n${id + 1}`, _meta: { hide: { origin: "letter", from: "Hide", kind, summary, at_ms: start + seconds * 1000 } } } as AcpSessionUpdate);
  const updates: PhoneThreadUpdate[] = [
    words("user_message_chunk", "로그인 고친 PR이 main에 들어가면 다음 단계 시작해 줘", 0),
    words("agent_message_chunk", "네, PR이 들어가면 바로 이어서 할게요.", 20),
    notice("progress", "진행", "PR 4120 is in main (mission login-fix \"로그인 만료 고치기\", node expiry-fix)", 4 * 60),
    words("agent_message_chunk", "PR 4120이 main에 들어갔어요. 이제 폰 단계만 남았어요.", 4 * 60 + 15),
    notice("progress", "진행", "PR 4121 is in main (node phone-login)", 8 * 60),
    notice("request", "요청", "release-check 기다림 끝 · 다음 단계를 시작할 수 있어요", 9 * 60),
    notice("report", "보고", "CI passed on feat/login-expiry, ready to merge", 10 * 60),
    words("agent_message_chunk", "세 가지 다 확인했어요. 릴리스 점검을 시작할게요.", 10 * 60 + 20),
  ];
  return { messages: [], updates, parts: {}, sessions: {}, before: null };
}
