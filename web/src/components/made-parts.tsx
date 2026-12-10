import type { ReactNode } from "react";

/**
 * What a session made, in the one order every head draws it (operator decision 2026-12-04, Doop page `봇 스레드 위쪽
 * 정리 (12-04)`, frame ⑦): its views, then its work (the mission it conducts or its plan), then its pull requests. The
 * pane head, the head of the session at Desk's left (`SessionHead`) and the phone's thread head draw their parts through this, so
 * the order is written once.
 */
export function MadeParts({ views, work, pr }: { views: ReactNode; work: ReactNode; pr: ReactNode }) {
  return (
    <>
      {views}
      {work}
      {pr}
    </>
  );
}
