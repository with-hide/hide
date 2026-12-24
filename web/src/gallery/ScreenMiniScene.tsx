// The screen mini (mission-156 takeover, Doop ③), each state it shows, drawn
// from the production line at the mini window's width: the question, Hide
// using the screen, the step done and the same line fading, stopped and
// failed, then a step that is hard to undo: asked about with everything that
// goes with it, made, and how it ended. `theme` and `lang` as every scene takes them.
import { useLayoutEffect } from "react";
import { doneTitle, MiniConfirmCard, MiniLine } from "../ask/MiniApp";
import { MINI_WINDOW, type MiniActionKind, type MiniFinalKind, type MiniOutcome, type MiniView, type MiniWhy } from "../ask/hostMini";
import { CARD_SHADOW } from "../hostAsk";
import { Button } from "../components/ui/button";
import { TooltipProvider } from "../components/ui/tooltip";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useFollowInterfaceLanguage, useInterfaceTranslation } from "../i18n/translator";

const LINE = { ko: "카카오톡 ‘검색’ 버튼을 직접 눌러야 해요", en: "KakaoTalk: Hide needs to press “Search” itself" } as const;
const TITLE = { ko: "캘린더에 일정 넣기", en: "Add it to the calendar" } as const;

function done(outcome: "unconfirmed" | "stopped" | "failed", action: MiniActionKind): Extract<MiniView, { kind: "done" }> {
  return { kind: "done", id: "s-1", threadId: 4, line: "", outcome, action, label: "검색" };
}

const ended = (outcome: MiniOutcome, action: MiniFinalKind, why?: MiniWhy): Extract<MiniView, { kind: "done" }> => ({ kind: "done", id: "s-1", threadId: 4, line: "", outcome, action, label: "전송", ...(why ? { why } : {}) });

const LONG = Array.from({ length: 14 }, (_, n) => `${n + 1}. 회의에서 정한 내용을 한 줄로 적은 것이에요. 담당과 날짜는 아래 표에 있어요.`).join("\n");
/** What each card asks, as the host writes it in Korean (`confirmWords`): a message, a form, a delete, a payment, a text longer than its box and one not read whole. */
const CONFIRMS: { name: string; question: string; yes: string }[] = [
  { name: "confirm-message", question: "카카오톡 ‘나와의 채팅’에 이 글을 보낼까요?\n\n내일 10시 회의 자료 올려 뒀어요.\n확인하고 의견 주세요!", yes: "보내기" },
  { name: "confirm-form", question: "Chrome ‘시험 문의 양식’에서 ‘등록’ 버튼으로 이 내용을 제출할까요?\n\n이름: 김하나\n제목: 배송 날짜 문의\n내용: 금요일에 받을 수 있을까요?\n비밀번호: (가렸어요)", yes: "제출" },
  { name: "confirm-delete", question: "Finder ‘여행 사진’에서 이 항목을 삭제할까요?\n\n해변 3.jpg · 2.4MB · 12월 3일", yes: "삭제" },
  { name: "confirm-pay", question: "Chrome ‘시험 상점 주문서’에서 결제할까요?\n\n무선 키보드 1개 59,000원 배송비 0원", yes: "결제" },
  { name: "confirm-long", question: `Slack ‘나 (DM)’에 이 글을 보낼까요?\n\n${LONG}`, yes: "보내기" },
  { name: "confirm-partial", question: "Slack ‘나 (DM)’에 이 글을 보낼까요?\n글을 전부 읽지 못했어요. 화면에서 확인하고 골라 주세요.\n\n초안은 여기까지 읽었어요", yes: "보내기" },
];

function Lines({ korean, platform }: { korean: boolean; platform: string }) {
  const { t } = useInterfaceTranslation();
  const line = korean ? LINE.ko : LINE.en;
  const title = korean ? TITLE.ko : TITLE.en;
  const states: { name: string; node: React.ReactNode }[] = [
    {
      name: "asking",
      node: <MiniLine platform={platform} tone="asking" title={t("ask.mini.asking")} line={line} onExpand={() => undefined} actions={<><Button size="sm">{t("ask.mini.allow")}</Button><Button variant="ghost" size="sm">{t("ask.mini.myself")}</Button></>} />,
    },
    { name: "using", node: <MiniLine platform={platform} tone="using" title={t("ask.mini.using")} line={title} onExpand={() => undefined} actions={<Button variant="outline" size="sm">{t("ask.mini.stop")}</Button>} /> },
    { name: "done", node: <MiniLine platform={platform} tone="done" title={doneTitle(done("unconfirmed", "click"), t)} line={title} onExpand={() => undefined} /> },
    { name: "done-fading", node: <MiniLine platform={platform} tone="done" title={doneTitle(done("unconfirmed", "scroll"), t)} line={title} onExpand={() => undefined} faded /> },
    { name: "stopped", node: <MiniLine platform={platform} tone="stopped" title={doneTitle(done("stopped", "click"), t)} line={title} onExpand={() => undefined} /> },
    ...(korean ? CONFIRMS.map(({ name, question, yes }) => ({ name, node: <MiniConfirmCard platform={platform} question={question} yes={yes} myself={t("ask.mini.myself")} onAnswer={() => undefined} onExpand={() => undefined} /> })) : []),
    // Unfolded from the folded small window's pill (Doop `Hide & Peek 최종 UI (12-17)`, 03 ②).
    ...(korean ? [{ name: "confirm-at-pill", node: <MiniConfirmCard platform={platform} question={"ChatGPT에 이 글을 보낼까요?\n\n안녕하세요"} yes="보내기" myself={t("ask.mini.myself")} onAnswer={() => undefined} onExpand={() => undefined} onSmall={() => undefined} /> }] : []),
    { name: "final-doing", node: <MiniLine platform={platform} tone="using" title={t("ask.mini.final.doing.send")} line={title} onExpand={() => undefined} /> },
    ...([["final-done", ended("done", "send"), "done"], ["final-check", ended("unconfirmed", "send"), "asking"], ["final-changed", ended("failed", "send", "text"), "failed"], ["final-by-hand", ended("failed", "pay", "by_hand"), "failed"]] as const).map(([name, view, tone]) => ({ name, node: <MiniLine platform={platform} tone={tone} title={doneTitle(view, t)} line={title} onExpand={() => undefined} /> })),
    { name: "failed", node: <MiniLine platform={platform} tone="failed" title={doneTitle(done("failed", "click"), t)} line={title} onExpand={() => undefined} /> },
  ];
  return (
    <div className="flex flex-col gap-lg p-lg">
      {states.map(({ name, node }) => (
        <div key={name} className="flex flex-col gap-xs" data-gallery-mini={name}>
          <span className="text-caption text-muted-foreground">{name}</span>
          <div className="flex" style={{ width: MINI_WINDOW.width + CARD_SHADOW.side * 2 }}>{node}</div>
        </div>
      ))}
    </div>
  );
}

export function ScreenMiniScene({ params }: { params: URLSearchParams }) {
  const language = requireInterfaceLanguage(params.get("lang") ?? "ko");
  useFollowInterfaceLanguage(language);
  const theme = params.get("theme") === "dark" ? "dark" : "light";
  useLayoutEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
  }, [theme]);
  return (
    <TooltipProvider>
      <div className="min-h-screen bg-background" data-gallery-scene="screen-mini">
        <Lines korean={language === "ko"} platform={params.get("platform") ?? "darwin"} />
      </div>
    </TooltipProvider>
  );
}
