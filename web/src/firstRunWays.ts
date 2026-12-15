// The first run's last step (operator decision 2026-12-09, Hide Bot thread 60;
// Doop page gXHqHAqJfg): two ways of working, side by side, each a card whose
// moving picture plays the same work on its own screen, then how to start in
// the way picked. The way picked only decides where the wizard takes the
// operator first; it turns nothing off. This module holds the rules and the
// one clock both pictures share; `components/first-run-ways.tsx` draws them.

import type { Actions } from "./actions";
import { deskOn, deskTakesMessage, type DeskAgent } from "./desk";
import { DEFAULT_BOT } from "./deskRoom";
import type { DeskSection, FirstRunWay } from "./snapshot";
import { useShellStore } from "./store";

export type { FirstRunWay } from "./snapshot";

/** The practice chapter each way opens: running several agents, or handing work to a bot until a first-ask chapter exists. */
export const WAY_PRACTICE: Record<FirstRunWay, string> = { terminal: "agents", bot: "hide-bots" };

// One loop of both pictures, in ms. The terminal and the bot do the same work
// at the same moments: the fix is typed and sent, Claude answers, the review
// goes to Codex, and a question comes back to the operator.
export const WAYS_LOOP_MS = 12_000;
/** The first words come in a letter at a time: Claude's prompt, and the bot room's box. */
export const TYPE_FROM = 400;
export const TYPE_TO = 1_600;
/** Sent: the post stands in the room and its thread opens beside it. */
export const SENT = 1_800;
/** Claude answers in its terminal; the bot says it handed the fix to Claude. */
export const ANSWERED = 3_200;
/** The keyboard moves to Codex's terminal and the review is typed there. */
export const SWITCHED = 4_800;
export const REVIEW_FROM = 5_000;
export const REVIEW_TO = 6_100;
/** Codex has reviewed; the bot says the review went to Codex. */
export const REVIEWED = 6_600;
/** A question comes back: in Codex's terminal, and on the bot's ask card; the rail marks the operator's turn. */
export const ASKED = 8_400;
/** The work fades out before the loop starts again. */
export const FADED = 11_400;
/** The moment a still picture holds: the whole work and its question on screen. */
export const WAYS_STILL_MS = 10_000;
/** Where each of the three steps under a card starts: they move with the pictures. */
const STEP_STARTS = [0, 2_800, 8_200] as const;

/** The step under the cards lit at `at`: 0, 1 or 2. */
export function wayStep(at: number): number {
  return at >= STEP_STARTS[2] ? 2 : at >= STEP_STARTS[1] ? 1 : 0;
}

/** `text` as typed by `at`, a letter at a time between `from` and `to`; whole letters only, so a Korean syllable never splits. */
export function typed(text: string, at: number, from: number, to: number): string {
  if (at <= from) return "";
  const letters = Array.from(text);
  if (at >= to) return text;
  return letters.slice(0, Math.round((letters.length * (at - from)) / (to - from))).join("");
}

/**
 * What talking to the bot now finds (Q2, Q3 of the thread): `off` while Hide
 * Bot is switched off, which the press turns on; `no_agent` while no agent
 * the bot can send to is on; `ready` otherwise. The room's own box says the
 * rest, as it does for any post.
 */
export type BotStart = "ready" | "off" | "no_agent";

export function botStart(desk: DeskSection | null | undefined): BotStart {
  if (!deskOn(desk)) return "off";
  const agents: readonly DeskAgent[] = desk?.agents ?? [];
  return agents.some((agent) => deskTakesMessage(agent.state)) ? "ready" : "no_agent";
}

/** How long a press waits for Hide Bot to come on before it gives up opening the room; the switch stays on. */
const TURN_ON_WAIT_MS = 10_000;

/**
 * Opens Hide's room. While Hide Bot is off the same press turns it on first
 * (one `desk_settings_set`, the operator's explicit choice), and the room opens
 * once the core says it is on; a core that never says so leaves the operator on
 * the empty Home, where Settings › 봇 shows the switch.
 */
export function talkToBot(actions: Actions): void {
  const desk = useShellStore.getState().desk;
  if (deskOn(desk)) {
    actions.openDeskBot(DEFAULT_BOT);
    return;
  }
  if (!desk) return;
  actions.deskSettings({ enabled: true, location: desk.settings.location, threads_cap: desk.settings.threads_cap });
  const stop = () => {
    window.clearTimeout(timer);
    unsubscribe();
  };
  const unsubscribe = useShellStore.subscribe((state) => {
    if (!deskOn(state.desk)) return;
    stop();
    actions.openDeskBot(DEFAULT_BOT);
  });
  const timer = window.setTimeout(stop, TURN_ON_WAIT_MS);
}
