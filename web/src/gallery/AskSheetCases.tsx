// The sheet a pane's questions are answered on, in each state it can be in (docs/ui-behavior/pane-asks.md), over
// invented questions: the row before it, one question open with why it was asked, answers given, what stopped a send,
// one question alone, a narrow pane, and the turn's row after a send.
import { useEffect, useMemo, type ReactNode } from "react";
import type { Actions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import { cn } from "../lib/utils";
import { sessionAnswers } from "../deskQuote";
import { AskSheet, type SheetExample } from "../PaneAskSheet";
import { questionName } from "../paneAnswers";
import type { PaneAsks } from "../PaneAskRow";
import { exampleAsks } from "../components/whats-new-scenes/answer-sheet";
import { AgentLogo } from "../components/agent-logo";
import { PaneHeaderBand } from "../PaneHeaderBand";
import type { AgentRow, PaneBand, PaneHeader, SnapshotRest } from "../snapshot";
import { useShellStore } from "../store";

type Ask = NonNullable<AgentRow["open_asks"]>["items"][number];
const now = Date.now();
const AUTO = "알아서 정해 주세요";
const ASKS: Ask[] = [
  { id: "pay", text: "결제는 토스와 카카오페이 중 무엇을 먼저 붙일까요?", at_unix_ms: now - 12 * 60_000, quote: "어느 쪽을 먼저 할까요?" },
  { id: "picture", text: "상품 사진이 없는데 임시 그림으로 채울까요?", at_unix_ms: now - 12 * 60_000, quote: "나머지 15개는 임시 그림으로 채울까요?" },
  { id: "publish", text: "첫 화면을 이대로 공개해도 될까요?", at_unix_ms: now - 4 * 60_000, quote: "이대로 공개할까요?", operator_only: true },
];
const MESSAGES: Record<string, string> = {
  pay: "토스는 카드와 계좌이체가 한 번에 되고, 카카오페이는 앱에서 바로 결제돼요. 둘 다 붙일 수 있지만 한 번에 하나씩이 안전해요. 어느 쪽을 먼저 할까요?\n\n결제 자식이 두 곳의 문서를 읽고 비교했어요.\n\n- 토스: 붙이는 데 하루쯤, 카드와 계좌이체\n- 카카오페이: 하루쯤, 카카오톡 사용자에게 편해요\n\n추천은 토스예요. 손님이 쓰는 방법이 더 많아요.",
  picture: "상품 24개 가운데 사진이 있는 것은 9개예요. 빈칸으로 두면 목록이 휑해 보여요. 나머지 15개는 임시 그림으로 채울까요?\n\n나중에 사진을 올리면 임시 그림은 자동으로 바뀌게 만들어 둘게요.",
  publish: "첫 화면, 상품 목록, 장바구니까지 됐어요. 공개하면 주소를 아는 사람은 누구나 볼 수 있어요. 이대로 공개할까요?\n\n아직 결제는 시험용이라 실제로 돈이 나가지 않아요.",
};
const QUESTION = { kind: "answer", reason: ASKS[0]!.text, since_unix_ms: ASKS[0]!.at_unix_ms, action: null, more: 0, subject: { cause: "open_ask", id: "pay", line: ASKS[0]!.text } } as PaneBand;
const LOGIN = { kind: "answer", reason: "토스 상점 관리자", since_unix_ms: now - 60_000, action: null, more: 0, subject: { cause: "human_turn", id: "login", kind: "auth", place: "토스 상점 관리자", line: "토스 상점 관리자" } } as unknown as PaneBand;
const APPROVAL = { kind: "approval", reason: "npm install을 실행할까요?", since_unix_ms: now - 60_000, action: null, more: 0 } as PaneBand;
const name = (id: string) => questionName(ASKS.find((ask) => ask.id === id)!.text);
const done = (id: string, words: string) => ({ question: name(id), words, done: true });
const TWO = [done("pay", "토스 먼저요"), done("picture", AUTO)];

function asksOf(items: Ask[], band: PaneBand): PaneAsks {
  return exampleAsks(items, items.length > 1 ? `확인할 것 ${items.length}` : "확인할 것", {
    band, laid: band === QUESTION ? items[0]! : null, human: band === LOGIN ? { id: "login", kind: "auth", place: "토스 상점 관리자" } : null,
  } as Partial<PaneAsks>);
}

type Sheet = { id: string; label: string; items?: Ask[]; band?: PaneBand; held: SheetExample["held"]; whole?: boolean; narrow?: boolean; term?: string };
const SHEETS: Sheet[] = [
  { id: "open", label: "눌렀을 때", held: { drafts: [{ question: name("pay"), words: "토스 먼저요", done: false }], current: name("pay") } },
  { id: "whole", label: "맥락을 더 볼 때", held: { drafts: [], current: name("pay") }, whole: true },
  { id: "two", label: "두 개 답했을 때", held: { drafts: TWO, current: name("publish") } },
  { id: "all", label: "다 답했을 때", held: { drafts: [...TWO, done("publish", "네, 공개해 주세요")], current: null } },
  { id: "typed", label: "터미널에 쓰다 만 글이 있을 때", held: { drafts: TWO, current: name("publish"), refused: "terminal_holds" }, term: "❯ 상품 목록은" },
  { id: "approval", label: "승인 창이 떠 있을 때", band: APPROVAL, held: { drafts: TWO, current: name("publish"), refused: "agent_asking" }, term: "npm install을 실행할까요?\n❯ 1. 예\n  2. 아니요" },
  { id: "login", label: "로그인처럼 직접 할 일", band: LOGIN, items: ASKS.slice(0, 2), held: { drafts: [], current: name("pay") } },
  { id: "one", label: "질문이 하나", items: ASKS.slice(0, 1), held: { drafts: [], current: name("pay") } },
  { id: "narrow", label: "좁은 화면", held: { drafts: [TWO[0]!], current: name("picture") }, narrow: true },
];

type Row = { id: string; label: string; header: PaneHeader; items: Ask[]; waiting?: NonNullable<AgentRow["open_asks"]>["waiting"] };
const working = (progress: string) => ({ working: true, notice: null, band: null, progress }) as PaneHeader;
const ROWS: Row[] = [
  { id: "row-before", label: "누르기 전", header: { working: false, notice: null, band: QUESTION, progress: null }, items: ASKS },
  { id: "row-waiting", label: "일하는 중이었다면", header: working("상품 목록을 다듬는 중"), items: ASKS, waiting: [{ line: 1, session_id: "gallery", paused: false, text: sessionAnswers([{ question: ASKS[0]!.text, words: "토스 먼저요" }, { question: ASKS[1]!.text, words: AUTO }, { question: ASKS[2]!.text, words: "네" }], "질문에 답함") }] },
  { id: "row-waiting-approval", label: "답이 기다리는데 승인이 뜨면", header: { working: false, notice: null, band: APPROVAL, progress: null }, items: ASKS, waiting: [{ line: 1, session_id: "gallery", paused: false, text: sessionAnswers([{ question: ASKS[0]!.text, words: "토스 먼저요" }], "질문에 답함") }] },
  { id: "row-left", label: "두 개만 보냈다면", header: working("결제 화면을 붙이는 중"), items: ASKS.slice(2) },
];

const actions = new Proxy({}, { get: () => () => undefined }) as Actions;

export function AskSheetCases({ seed }: { seed: AgentRow }) {
  const agents = useMemo(() => ROWS.map((row): AgentRow => ({ ...seed, id: row.id, pane_id: row.id, open_asks: { session: { device_id: "local", agent: "claude", session_id: "gallery" }, items: row.items, waiting: row.waiting } })), [seed]);
  // After the scene's own layout effect has set the store, which it would overwrite.
  useEffect(() => {
    useShellStore.setState({ agents, rest: { ...useShellStore.getState().rest, terminal: { headers: Object.fromEntries(ROWS.map((row) => [row.id, row.header])) } } as SnapshotRest });
  }, [agents]);
  const pane = (id: string, label: string, narrow: boolean, row: ReactNode, term: string) => (
    <div key={id} className={cn("flex flex-col gap-xs", narrow ? "w-3xs" : "w-(--size-turn-card)")} data-ask-sheet-case={id}>
      <div className="text-micro text-muted-foreground">{label}</div>
      <div className="overflow-hidden rounded-md border border-border bg-background">
        <div className="flex h-(--size-pane-header) items-center gap-sm bg-card px-sm text-caption text-muted-foreground"><AgentLogo agent="claude" size="sm" /><span className="truncate">쇼핑몰 첫 버전 만들기</span></div>
        {row}
        <pre className="px-sm py-md font-mono text-caption text-muted-foreground">{term}</pre>
      </div>
    </div>
  );
  return (
    <TooltipProvider>
      <div className="flex flex-wrap items-start gap-lg bg-background p-xl text-foreground" data-gallery-scene="pane-header" data-gallery-state="ask-sheet">
        {ROWS.map((row) => pane(row.id, row.label, false, <PaneHeaderBand paneId={row.id} header={row.header} actions={actions} flow />, "❯"))}
        {SHEETS.map((sheet) => pane(sheet.id, sheet.label, sheet.narrow === true, (
          <div className="border-b border-hairline bg-card">
            <AskSheet paneId={sheet.id} agent={{ ...seed, thread_capability: "ready", thread_identity: "gallery", session_id: "gallery" }} asks={asksOf(sheet.items ?? ASKS, sheet.band ?? QUESTION)} actions={actions} writing={false} onPutAway={() => undefined} onClose={() => undefined} example={{ held: sheet.held, messages: MESSAGES, whole: sheet.whole }} />
          </div>
        ), sheet.term ?? "❯"))}
      </div>
    </TooltipProvider>
  );
}
