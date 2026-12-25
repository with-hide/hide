// A Hide Bot room as a fake computer answers it to the phone (mission-135): the bots frame with the desktop's agents and
// each bot's pick, a room of threads, a thread's page read with `bot_thread`, and a pick from the box's agent bar
// (`bot_select`) kept as the core keeps it, the frame sent again. A bot with no pick shows and posts on the first agent
// switched on, as the core's `desk_box_selection` does, and with `off` none is on and its post is refused `no_agent`. The words are the gallery's Hide Bot room
// (`src/gallery/HideBotScene.tsx`), so the phone's thread is read beside the desktop's. With `made`, thread 42's sessions made two
// Views, led the fixture's mission and opened pull request 3741, as the core puts it on the thread's row, and a reply names the
// mission and the fixture's automation (phone-thread-head). With `talk` the bot has its lasting conversation, thread 40, whose
// messages the threads started from (mission-160); without it the computer is an older one, whose bots keep a list of posts.

import type { BotSelect, PhoneBot, PhoneFile, PhoneFileWire, PhoneItem, PhoneThreadMade, PhoneThreadPage, PhoneThreadRow, ServerFrame } from "../src/mobile/protocol";
import type { DeskAgent, DeskAgentId } from "../src/snapshot";

const MINUTE = 60_000;
/** The bot's lasting conversation with `talk`. */
const TALK = 40;

/** The pull request thread 42's session opened, as the computer's PR list holds it. */
export const MADE_PR = { number: 3741, title: "mention 버튼 정리", url: "https://github.com/with-hide/hide/pull/3741" };

/** What thread 42's sessions made: a note not looked at and a capture that was, the mission and the pull request. */
export const MADE: PhoneThreadMade = {
  outputs: [{ id: "v-notes", kind: "doc", label: "mention-버튼-정리.md", seen: false }, { id: "v-shot", kind: "image", label: "mention-before-after.png", seen: true }],
  missions: ["mission-one"],
  pulls: [{ url: MADE_PR.url, number: MADE_PR.number, title: MADE_PR.title, state: "pending", own: true, holders: ["mention"], stale: false, last_read_at_unix_ms: null }],
};

/** What thread 42's agent runs in the background with `tray`, as the core counts and names it on the row (`DeskRunningWork`). */
const TRAY_WORK: Partial<PhoneThreadRow> = {
  subagents: 1,
  subagent_rows: [{ id: "a-1", kind: "Explore", task: "mention 버튼 쓰는 곳 찾기", started_unix_ms: Date.now() - 3 * MINUTE }],
  background: 1,
  background_rows: [{ id: "b-1", task: "pnpm --dir web exec vitest run mention", started_unix_ms: Date.now() - 2 * MINUTE }],
};

const AGENTS: DeskAgent[] = [
  { id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "claude /login", profiles: [],
    models: [{ id: "opus", label: "Opus 5.5" }, { id: "sonnet", label: "Sonnet 5.5" }, { id: "haiku", label: "Haiku 5.5" }],
    efforts: [{ id: "low", label: "Low" }, { id: "medium", label: "Medium" }, { id: "high", label: "High" }] },
  { id: "codex", label: "Codex", state: "ready", detail: null, signed_in: true, login_command: "codex login", profiles: [],
    models: [{ id: "gpt-5.5", label: "GPT-5.5" }], efforts: [{ id: "medium", label: "Medium" }, { id: "high", label: "High" }] },
];

type Pick = { agent: DeskAgentId | null; model: string | null; effort: string | null; profile: string | null };

/**
 * `files` are the files of thread 41's message as the core names them, each with the name Hide kept it under (a computer before
 * stored names sends a name alone); a post that names
 * its uploaded files (`stages`, with the name each was uploaded under in `uploaded`) opens thread 49 with them as the core's
 * `PhoneFile`s, so the phone reads its thread back as hided's would.
 */
export function botRoom(off: () => boolean, files: () => readonly PhoneFileWire[] = () => [], uploaded: (stage: string) => string | undefined = () => undefined, made: () => boolean = () => false, tray: () => boolean = () => false, authors: () => boolean = () => false, talk: () => boolean = () => false, switches: () => boolean = () => false, checks: () => boolean = () => false) {
  const now = Date.now();
  const at = (minutes: number) => now - minutes * MINUTE;
  const picks: Record<string, Pick> = { hide: { agent: "claude", model: "opus", effort: "high", profile: null }, notes: { agent: null, model: null, effort: null, profile: null } };
  const threadPick: Pick = { agent: "claude", model: "opus", effort: "high", profile: null };
  // Another agent picked for thread 42's next turn on a computer that takes it (`switches`, mission-163).
  let waiting: Pick | null = null;
  const revs: Record<number, number> = {};
  /** The cards the operator folded, by thread, as the core keeps them (`desk_ask_fold`). */
  const folded: Record<number, number[]> = {};
  let posted: { text: string; files: PhoneFile[] } | null = null;
  // The thread the phone opened from a message of the conversation.
  let opened: { item: number; text: string } | null = null;
  // What the phone said in the conversation since.
  const told: PhoneItem[] = [];
  const from = (item: number, opened_by: "operator" | "bot" = "bot") => (talk() ? { origin: { conversation: TALK, item, opened_by, asked_in: "conversation" as const } } : {});
  const row = (number: number, title: string, minutes: number, over: Partial<PhoneThreadRow> = {}): PhoneThreadRow => ({
    number, bot: "hide", at_unix_ms: at(minutes + 2), last_at_unix_ms: at(minutes), last_reply_at_unix_ms: at(minutes), agent: "claude", title, files: 0, replies: 1, sessions: 0,
    state: "done", wait: null, unread: false, mark: "done", mark_read: false, blocked: null, rev: revs[number] ?? 1, line: null, ...over,
  });
  const rows = (): PhoneThreadRow[] => authors() ? [
    row(1, "오늘 회의에서 정한 일들을 정리해 줘", 22, { connection: "Hermes", line: { kind: "text", text: "결정한 일 세 가지를 정리했어요." } }),
    row(2, "내일 일정을 확인해 줘", 12, { from: "Muse", line: { kind: "text", text: "내일은 오전 10시에 팀 회의가 있어요." } }),
    row(3, "회의 전에 읽을 자료를 모아 줘", 2, { line: { kind: "text", text: "자료 두 건을 모았어요." } }),
  ] : [
    row(41, "release 노트 초안 써 줘", 40, { ...from(9), replies: 2, sessions: 1, line: { kind: "text", text: "notes.md에 초안을 씀 · 표현 검토 부탁" } }),
    row(42, "mention 버튼 정리하고 PR까지 올려 줘", 5, { ...from(28), replies: 3, sessions: 2, state: "working", mark: "going", line: { kind: "text", text: "테스트는 mention 세션에 이어서 맡겼어요." }, ...(made() || tray() ? { made: MADE } : {}), ...(tray() ? TRAY_WORK : {}) }),
    row(43, "갤러리 캡처 라이트·다크로 비교해 줘", 4, { replies: 4, sessions: 1, state: "asking", unread: true, mark: "turn", line: { kind: "text", text: "다크 모드도 찍을지 정해 주세요" } }),
    row(44, "어제 머지된 PR 요약해 줘", 3, { agent: "codex", unread: true, line: { kind: "text", text: "어제 머지된 PR은 6개예요. 대부분 Hide Bot 화면 정리예요." } }),
    row(48, "온보딩 문구 두 안 비교해 줘", 2, { replies: 2, state: "asking", mark: "turn", mark_read: true, line: { kind: "text", text: "A안과 B안 중 고르기" } }),
    ...(opened ? [row(50, opened.text, 0, { ...from(opened.item, "operator"), replies: 0, state: "thinking", mark: "going" })] : []),
    ...(posted ? [row(49, posted.text, 0, { files: posted.files.length, replies: 1, sessions: 0, line: { kind: "text", text: "로그를 읽고 있어요." } })] : []),
  ];
  const label = (agent: DeskAgentId | null, id: string | null, of: "models" | "efforts") => AGENTS.find((one) => one.id === agent)?.[of].find((one) => one.id === id)?.label ?? null;
  const shown = (id: string): Pick => {
    const pick = picks[id]!;
    return pick.agent !== null || off() ? pick : { ...pick, agent: AGENTS[0]!.id };
  };
  const bot = (id: string, name: string, look: { animal: "fox"; color: "teal" } | null) => {
    const pick = shown(id);
    return { id, name, default: id === "hide", look, agent: pick.agent, model: label(pick.agent, pick.model, "models"), effort: label(pick.agent, pick.effort, "efforts"), selection: pick,
      unread: id === "hide" && !authors(), turn: id === "hide" && !authors(), counts: id === "hide" && !authors() ? { asking: 2, active: 1 } : { asking: 0, active: 0 }, more: false, ...(talk() ? { rows_rev: 1, conversation: id === "hide" ? { number: TALK, rev: talkRow().rev, row: talkRow() } : null, listed: 6 } : {}), ...(id === "hide" && checks() ? { checks: waits } : {}) };
  };
  const talkRow = () => row(TALK, "Hide", 3, { source: "conversation", mark: "quiet" });
  /** What waits over the bot's main box, in the core's order: a thread's question with choices, two more and one that stopped. */
  const waits: NonNullable<PhoneBot["checks"]> = [
    { id: "desk:43:3", thread: 43, title: "갤러리 캡처 비교", since_unix_ms: at(9), folds: true, what: { kind: "question", question: "다크 모드도 찍을까요?", choices: ["네", "라이트만"], item: 3, writes: true } },
    { id: "desk:48:5", thread: 48, title: "온보딩 문구", since_unix_ms: at(8), folds: true, what: { kind: "question", question: "A안과 B안 중 어느 쪽으로 할까요?", choices: ["A안", "B안"], item: 5, writes: true } },
    { id: "desk:42:9", thread: 42, title: "mention 버튼", since_unix_ms: at(7), folds: true, what: { kind: "question", question: "테스트가 끝나면 PR까지 바로 올릴까요?", choices: [], item: 9, writes: true } },
    { id: "desk:44:2", thread: 44, title: "PR 요약", since_unix_ms: at(6), folds: true, what: { kind: "stopped" } },
  ];
  /** The conversation: thirty messages in turn, which fill more than a screen. */
  const said = (id: number): PhoneItem => (id % 2 === 0
    ? { kind: "user", id, text: `${id}번째 부탁이에요. 하나만 봐 줘.`, at_ms: at(40 - id), mentions: [], files: [] }
    : { kind: "reply", id, agent: "claude", text: `${id}번째 답이에요. 살펴보고 알려 드릴게요.`, at_ms: at(40 - id), state: "done", sessions: [], missions: [] });
  const talkPage = (): PhoneThreadPage => ({
    row: talkRow(), head: { item: 1, text: "", mentions: [], files: [], at_unix_ms: at(40), is_start: true },
    items: [...Array.from({ length: 28 }, (_, index) => said(index + 2)), ...told], more: false, queued: [], selection: threadPick,
  });
  const frame = (): ServerFrame => ({ type: "bots", agents: off() ? [] : AGENTS, bots: [bot("hide", "Hide", null), bot("notes", "메모", { animal: "fox", color: "teal" })], rows: rows(), asks: [], resting: [] } as ServerFrame);
  const page = (number: number): PhoneThreadPage => {
    if (number === TALK) return talkPage();
    if (number === 50 && opened) {
      const start = said(opened.item) as Extract<PhoneItem, { kind: "reply" }>;
      return { row: rows().find((one) => one.number === 50)!, head: { item: 1, text: opened.text, mentions: [], files: [], at_unix_ms: at(0) }, start: { item: start.id, text: start.text, mentions: [], files: [], at_unix_ms: start.at_ms, author: { kind: "bot", id: "hide", name: "Hide" }, agent: "claude" }, items: [], more: false, queued: [], selection: threadPick };
    }
    const shown = rows().find((one) => one.number === number)!;
    if (talk() && number === 43) return {
      row: shown,
      head: { item: 1, text: shown.title, mentions: [], files: [], at_unix_ms: shown.at_unix_ms },
      items: [{ kind: "ask", id: 3, question: "다크 모드도 찍을까요?", choices: ["네", "라이트만"], session: null, at_ms: at(4), answer: null, replaced: false }],
      more: false, queued: [], selection: threadPick,
      // Folded, the card is no longer the thread's question, as the core says it.
      ...(folded[43]?.includes(3) ? { folded_asks: [3] } : { question: { id: "desk:43:3", since_unix_ms: at(4), ask: { kind: "bot" as const, line: "다크 모드도 찍을까요?" } }, question_folds: true }),
    };
    if (authors() && shown.line?.kind === "text") return {
      row: shown,
      head: { item: 1, text: shown.title, mentions: [], files: [], at_unix_ms: shown.at_unix_ms },
      items: [{ kind: "reply", id: 2, agent: "claude", text: shown.line.text, at_ms: shown.last_at_unix_ms, state: "done", sessions: [], missions: [] }],
      more: false, selection: threadPick,
      queued: [{ id: 3, text: "자료도 찾아 줘", from: "Muse" }, { id: 4, text: "고마워" }, { id: 5, text: "정리해 줘", connection: "Hermes" }],
    } as PhoneThreadPage;
    if (number === 49 && posted) return {
      row: shown,
      head: { item: 1, text: posted.text, mentions: [], files: posted.files, at_unix_ms: shown.at_unix_ms },
      items: [{ kind: "reply", id: 2, agent: "claude", text: "로그를 읽고 있어요.", at_ms: at(0), state: "done", sessions: [], missions: [] }],
      more: false, queued: [], selection: threadPick,
    } as PhoneThreadPage;
    return {
      row: shown,
      head: { item: 1, text: shown.title, mentions: [], files: [], at_unix_ms: shown.at_unix_ms },
      items: [
        { kind: "reply", id: 2, agent: "claude", text: "두 세션을 띄울게요. 버튼 정리는 PR로 낼 일이라 새 worktree에서 해요.", at_ms: at(14), state: "done", sessions: [], missions: [] },
        { kind: "job", id: 3, title: "mention 버튼 정리", agent_kind: "claude", mark: "going" },
        { kind: "job", id: 4, title: "mention 테스트", agent_kind: "codex", mark: "going" },
        { kind: "user", id: 20, text: "테스트도 같이 돌려 줘", at_ms: at(6), files: number === 41 ? [...files()] : [] },
        { kind: "reply", id: 21, agent: "claude", text: "테스트는 mention 세션에 이어서 맡겼어요. 끝나면 여기 알려 드릴게요.", at_ms: at(5), state: "done", sessions: [], missions: [] },
        ...(number === 42 && made() ? [{ kind: "reply", id: 22, agent: "claude", text: "머지는 @mission(mission-one Ship the release)에 올렸고, 매일 아침 @automation(nightly Nightly build)이 다시 확인해요.", at_ms: at(4), state: "done", sessions: [], missions: [{ id: "mission-one", title: "Ship the release" }], automations: [{ id: "nightly", name: "Nightly build" }] }] : []),
      ],
      more: false,
      queued: [],
      context: { used: 45_210, size: 1_000_000 },
      selection: threadPick,
      ...(number === 42 && waiting ? { switch: waiting } : {}),
      // With `tray`, the reply Hide AI read as a question stands over thread 42's box until it is answered.
      ...(number === 42 && tray() ? { question: { id: "desk:42:21", since_unix_ms: at(5), ask: { kind: "question" as const, line: "테스트가 끝나면 PR까지 바로 올릴까요?" } }, question_folds: true } : {}),
    } as PhoneThreadPage;
  };
  /** hided's answer to one `bot_thread` call: a thread's page, the room's older rows (none), or a post taken. */
  const answer = (call: Record<string, Record<string, unknown>>): { ok: boolean; value?: unknown; code?: string } => {
    if (call.read) return { ok: true, value: page(Number(call.read.thread)) };
    if (call.list) return { ok: true, value: { rows: [], more: false } };
    // `새 주제로 시작`: the room gains its divider, read again on its next page (mission-163).
    if (call.topic && switches()) {
      told.push({ kind: "topic", id: 30 + told.length, at_ms: at(0) });
      revs[TALK] = told.length + 1;
      return { ok: true, value: { thread: TALK } };
    }
    // A search finds what the operator wrote in thread 41.
    if (call.threads) return { ok: true, value: call.threads.outside || !call.threads.find ? { rows: [], hits: [], next: null, rev: 1, unreadable: [] } : { rows: rows().filter((one) => one.number === 41), hits: [{ thread: 41, item: 20, text: "테스트도 같이 돌려 줘" }], next: null, rev: 1, unreadable: [] } };
    if (call.send) {
      if (call.send.thread === undefined && shown(String(call.send.bot ?? "hide")).agent === null) return { ok: false, code: "no_agent" };
      const stages = (call.send.stages ?? []) as string[];
      if (stages.some((stage) => uploaded(stage) === undefined)) return { ok: false, code: "attachment_lost" };
      const start = call.send.start as { item: number } | undefined;
      if (start) {
        opened = { item: start.item, text: String(call.send.text) };
        return { ok: true, value: { thread: 50 } };
      }
      if (call.send.thread === 43) return { ok: true, value: { thread: 43 } };
      if (call.send.source === "conversation") {
        told.push({ kind: "user", id: 30 + told.length, text: String(call.send.text), at_ms: at(0), mentions: [], files: [] });
        revs[TALK] = told.length + 1;
        return { ok: true, value: { thread: TALK } };
      }
      if (call.send.thread === undefined) posted = { text: String(call.send.text), files: stages.map((stage) => ({ name: uploaded(stage)!, stored: `${stage}-${uploaded(stage)}` })) };
      return { ok: true, value: { thread: 49 } };
    }
    return { ok: false, code: "invalid_request" };
  };
  /** A pick from a box's agent bar, as the core's `desk_select` keeps it: a thread's moves its row's revision, so the phone reads it again. */
  const select = (pick: BotSelect) => {
    // Another agent for a thread waits for its next turn on a computer that takes it (mission-163).
    if ("thread" in pick && pick.agent && switches()) {
      waiting = pick.agent === threadPick.agent ? null : { agent: pick.agent, model: null, effort: null, profile: null };
      revs[pick.thread] = (revs[pick.thread] ?? 1) + 1;
      return;
    }
    const into = "thread" in pick ? threadPick : picks[pick.bot]!;
    if ("agent" in pick && pick.agent) Object.assign(into, { agent: pick.agent, model: null, effort: null });
    if (pick.profile !== undefined) into.profile = pick.profile === "default" ? null : pick.profile;
    if (pick.model !== undefined) into.model = pick.model;
    if (pick.effort !== undefined) into.effort = pick.effort;
    if ("thread" in pick) revs[pick.thread] = (revs[pick.thread] ?? 1) + 1;
  };
  /** `×` or `다시 보기` on a card, as the core's `desk_ask_fold` keeps it: it moves the thread's row's revision, so the phone reads it again. */
  const fold = (id: string, status: string) => {
    const [, thread, item] = /^desk:(\d+):(\d+)$/.exec(id)!.map(Number);
    const now = (folded[thread!] ?? []).filter((one) => one !== item);
    folded[thread!] = status === "dismissed" ? [...now, item!] : now;
    revs[thread!] = (revs[thread!] ?? 1) + 1;
  };
  /** What was said in the conversation while the phone was away. */
  const say = (item: PhoneItem) => { told.push(item); revs[TALK] = told.length + 1; };
  return { frame, answer, select, fold, say };
}
