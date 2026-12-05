// The time a 태스크 row shows, one rule for the desktop's row and the phone's (mission-131, operator 2026-12-05): a read ask's
// since it was asked (operator decision 2026-11-14), an ask the operator has not read since it began (`request_since`), and every
// other row its latest actual prompt. The desktop reads the facts from its sidebar row (`TaskLens.tsx`, `taskList.ts`), the phone
// from its list row (`agentSince`), so the two screens count one row from the same moment.

export type RowSinceFacts = {
  /** The row stands in 내 차례. */
  needsYou: boolean;
  /** Its ask was read and rests (`revisit.read_ask`). */
  read: boolean;
  /** When its ask began. */
  request: number | null | undefined;
  /** Since when it waits in 다시 볼 것 or its read ask rests. */
  revisit: number | null | undefined;
  /** Its latest actual prompt, the turn's start (`agent_turn::row_time`). */
  prompt: number | null | undefined;
};

export function taskRowSince({ needsYou, read, request, revisit, prompt }: RowSinceFacts): number | null | undefined {
  if (read) return revisit ?? prompt;
  if (needsYou) return request ?? prompt;
  return prompt;
}
