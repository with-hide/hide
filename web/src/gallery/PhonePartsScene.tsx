// The phone's shared parts alone, over invented words (`scene=mobile&state=phone-parts`, mission-184): a list's head at rest and with
// the list under it, a page's two-line head, and the reply field empty, with words, past its four lines and out of reach. What a finger
// does to a button, a row and a sheet is in the System gallery's Button, Row Button and Sheet.

import { MicIcon, PlusIcon } from "lucide-react";
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { StatusMark } from "../components/status-mark";
import { Button } from "../components/ui/button";
import { Composer, PageHead, ScreenHead, SectionHead } from "../mobile/layout";

const noop = () => undefined;
const ROWS = ["결제 재시도 로직 정리", "설치 가이드 다듬기", "윈도우 경로 테스트 고치기", "릴리스 노트 초안", "인프런 질문 답변", "광고 문구 후보"];
const LONG = "재시도 로직을 하나로 모아 주세요.\n실패한 결제만 다시 시도하고\n세 번까지만 해 주세요.\n그다음 테스트를 돌리고\n결과를 짧게 알려 주세요.";

function ListBox({ scrolled = 0 }: { scrolled?: number }) {
  const box = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => { box.current!.scrollTop = scrolled; }, [scrolled]);
  return (
    <div ref={box} className="h-[25vh] overflow-y-auto border-b border-border" data-phone-scroller="" data-phone-part={scrolled ? "head-scrolled" : "head"}>
      <ScreenHead title="모든 기기" line="컴퓨터 2대" action={<Button variant="ghost" size="icon" aria-label="추가" className="size-(--size-touch-target)"><PlusIcon className="size-(--size-icon-lg)" /></Button>} />
      <div className="px-xl"><SectionHead title="작업 중" count={ROWS.length} />{ROWS.map((row) => <p key={row} className="py-md text-title">{row}</p>)}</div>
    </div>
  );
}

function Reply({ name, value = "", away = false, trail, working = false }: { name: string; value?: string; away?: boolean; trail?: ReactNode; working?: boolean }) {
  const [text, setText] = useState(value);
  return (
    <div className="px-lg" data-phone-part={name}>
      <Composer value={text} onChange={setText} onSubmit={noop} placeholder="답장 보내기" disabled={false} away={away} sendDisabled={away || text.trim() === ""} lines trail={trail} onStop={working ? noop : undefined} input={{ "aria-label": name }} />
    </div>
  );
}

export function PhonePartsScene() {
  return (
    <div className="flex flex-col gap-lg pb-lg">
      <ListBox />
      <ListBox scrolled={90} />
      <PageHead back={{ label: "목록", onClick: noop, tag: "parts" }} lead={<StatusMark mark="going" />} title="윈도우에서 긴 경로를 여는 테스트를 고치고 문서도 맞추기" line="작업 중 · hide · fix/win-paths" action={<Button variant="ghost" size="icon" aria-label="찾기" className="size-(--size-touch-target)"><PlusIcon className="size-(--size-icon-lg)" /></Button>} />
      <Reply name="empty" />
      <Reply name="words" value="이대로 올려 주세요" />
      <Reply name="lines" value={LONG} working trail={<Button variant="ghost" size="icon" aria-label="말로 쓰기" className="size-(--size-touch-target) rounded-full"><MicIcon className="size-(--size-icon-lg)" /></Button>} />
      <Reply name="away" away />
    </div>
  );
}
