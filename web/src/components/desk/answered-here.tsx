// The answers written over a bot's main box that went to another thread's question (`answeredHere.ts`): each stands at the
// conversation's foot as the operator's own message until the conversation goes on, so the press is seen to have gone.

import type { AnsweredHere } from "../../answeredHere";
import { DeskUserMessage } from "./desk-chat";

export function AnsweredHereMessages({ answered, onThread }: { answered: readonly AnsweredHere[]; onThread: (thread: number) => void }) {
  return (
    <>
      {answered.map((one, index) => (
        <div key={index} className="flex min-w-0 flex-col items-end" data-answered-here={one.thread}>
          <DeskUserMessage text={one.text} mentions={one.mentions} mine onFind={() => onThread(one.thread)} />
        </div>
      ))}
    </>
  );
}
