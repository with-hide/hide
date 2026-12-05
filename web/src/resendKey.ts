// The key a window sends with what the operator makes (PRD Hide Bot 2 B52):
// a new post, a new bot. The same call sent again after a lost answer, or
// after hided emptied its staging (`unknown_stage`), carries the key it
// first went with, so the core answers with what that first call made and
// makes nothing twice; anything the operator changed meanwhile is a new
// thing and takes a new key.

/** What `send` needs of the window's keys: one per thing sent, held until the core took it. */
export type ResendKey = {
  /** The key for a send of `what`: the one held for it when it is the same thing sent again, else a new one, held from now. */
  of: (what: string) => string;
  /** The core took it: the next send is a new thing. */
  taken: () => void;
};

export function resendKey(): ResendKey {
  let held: { what: string; key: string } | null = null;
  return {
    of: (what) => {
      if (held?.what !== what) held = { what, key: crypto.randomUUID() };
      return held.key;
    },
    taken: () => {
      held = null;
    },
  };
}

/** The refusal hided answers when the files a call names left its staging (a restart): stage them again and send the same key. */
export const STAGE_LOST = "unknown_stage";
