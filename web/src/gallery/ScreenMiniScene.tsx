// The screen mini (mission-156 takeover, Doop ③), each state it shows, drawn
// from the production line at the mini window's width: the question, Hide
// using the screen, the step done and the same line fading, stopped and
// failed. `theme` and `lang` as every scene takes them.
import { useLayoutEffect } from "react";
import { doneTitle, MiniLine } from "../ask/MiniApp";
import { MINI_WINDOW, type MiniActionKind, type MiniView } from "../ask/hostMini";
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
