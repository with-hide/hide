// A bot named with `@` in a line of words (PRD bot-to-bot-talk 3; Doop frames 2, 3, 7): `@<name>` in the accent and a
// step bolder, with no box, in a box's words where it was picked and in a message that names it. It is only drawn: the
// bot a person picks goes to the core by its id.

import type { ReactNode } from "react";

export function BotMention({ name }: { name: string }) {
  return <span className="font-semibold text-primary" data-mention-chip="bot">@{name}</span>;
}

/**
 * `text` with each `@<name>` of the bots in `names` drawn as `BotMention`, the longest name first so `@Hide2` is not read
 * as `@Hide`; a Korean particle after the name stays plain words (`@마케팅이`). The words as they were when no bot is named.
 */
export function botMentionParts(text: string, names: readonly string[]): (string | { bot: string })[] {
  const tokens = names.filter(Boolean).map((name) => `@${name}`).sort((a, b) => b.length - a.length);
  if (tokens.length === 0 || !text.includes("@")) return [text];
  const parts: (string | { bot: string })[] = [];
  let plain = "";
  for (let at = 0; at < text.length;) {
    const hit = text[at] === "@" && (at === 0 || /\s|[(“"'[]/u.test(text[at - 1]!)) ? tokens.find((token) => text.startsWith(token, at)) : undefined;
    if (!hit) {
      plain += text[at];
      at += 1;
      continue;
    }
    if (plain) parts.push(plain);
    plain = "";
    parts.push({ bot: hit.slice(1) });
    at += hit.length;
  }
  if (plain) parts.push(plain);
  return parts;
}

/** `botMentionParts` drawn. */
export function BotMentionText({ text, names }: { text: string; names: readonly string[] }): ReactNode {
  return botMentionParts(text, names).map((part, index) => (typeof part === "string" ? part : <BotMention key={index} name={part.bot} />));
}

