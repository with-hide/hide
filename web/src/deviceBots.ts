// A bot of another device wherever one is drawn (PRD bot-other-device): one lookup over this machine's bots and the
// devices' (`desk.device_bots`, a row's `device_bots`), the device named beside the bot, and the words for one that cannot
// be reached, a message that never reached it, a card that waits for its device and the work that went with it. The core
// says every state (`unreachable`, `reconnecting`, `lost`); this words it once for the desktop and the phone.

import type { TFunction } from "i18next";
import type { DeskBotFaceOf } from "./components/bot-mark";
import type { MessageKey } from "./i18n/catalogs";
import { withParticle } from "./i18n/particle";
import type { DeskBotUnreachable, DeskDeviceBot, DeskItem, DeskLostWork, DeskThreadRow } from "./snapshot";

type T = TFunction<"translation">;

/** A bot as a thread draws it: its face and name by its id, and the device it lives on when that is not this one. */
export type TalkBotFace = DeskBotFaceOf & { id: string; device?: string; device_id?: string; role?: string | null; unreachable?: DeskBotUnreachable };

/** What a thread's row says of the devices its bots live on. */
export type DeviceRow = Pick<DeskThreadRow, "device_bots" | "reconnecting">;

/** And of what each bot taking part does. */
export type WorkRow = DeviceRow & Pick<DeskThreadRow, "participants">;

/** A device's bot in the shape every face and name is drawn from: with no look it is that device's default bot, which wears Hide's icon. */
export function deviceBotFace(bot: DeskDeviceBot): TalkBotFace {
  return { id: bot.id, name: bot.name, default: bot.look == null, look: bot.look ?? null, photo: null, device: bot.device, device_id: bot.device_id, role: bot.role ?? null, ...(bot.unreachable ? { unreachable: bot.unreachable } : {}) };
}

/**
 * The bots a screen finds one in by its id: `own`, this machine's, then the devices' lists in turn, a bot in an earlier
 * list standing for it. A thread's own list comes first among the devices', since it keeps a bot that left and says
 * whether its seat there is reached.
 */
export function withDeviceBots(own: readonly TalkBotFace[], ...devices: (readonly DeskDeviceBot[] | undefined)[]): readonly TalkBotFace[] {
  if (!devices.some((list) => list?.length)) return own;
  const held = new Map(own.map((bot) => [bot.id, bot]));
  for (const list of devices) for (const bot of list ?? []) if (!held.has(bot.id)) held.set(bot.id, deviceBotFace(bot));
  return [...held.values()];
}

/** A bot by the name a list or a head says it by: `맥미니의 빌드` for another device's, its own name for this machine's. */
export function placedName(bot: Pick<TalkBotFace, "name" | "device">, t: T): string {
  return bot.device ? t("deviceBot.placed", { device: bot.device, name: bot.name }) : bot.name;
}

/** A bot's and its device's names as the sentences about them take each, with the Korean particle its last sound asks for. */
function nameWords(bot: { name: string; device: string }, language: string) {
  const device = (role: Parameters<typeof withParticle>[1]) => withParticle(bot.device, role, language);
  return { name: bot.name, subject: withParticle(bot.name, "subject", language), device: bot.device, deviceSubject: device("subject"), deviceObject: device("object"), deviceWith: device("with") };
}

/** Why the `@` menu's dimmed bot of another device cannot be called now, in words that name its device. */
export function unreachableWords(bot: { name: string; device?: string; unreachable: DeskBotUnreachable }, t: T, language: string): string {
  return t(`deviceBot.unreachable.${bot.unreachable}`, nameWords({ name: bot.name, device: bot.device ?? "" }, language));
}

const REFUSED = {
  machine_unavailable: "deviceBot.refused.machine_unavailable",
  machine_not_permitted: "deviceBot.refused.machine_not_permitted",
  update_needed: "deviceBot.refused.update_needed",
  desk_bot_unknown: "deviceBot.refused.desk_bot_unknown",
  desk_off: "deviceBot.refused.desk_off",
  agent_not_ready: "deviceBot.refused.agent_not_ready",
} as const satisfies Record<string, MessageKey>;

/** Why a message never reached a bot of another device (`bot_refused`), by the core's code; one it does not name says that alone. */
export function refusedWords(code: string | null, bot: { name: string; device: string }, t: T, language: string): string {
  const known = (Object.keys(REFUSED) as (keyof typeof REFUSED)[]).find((one) => one === code);
  return t(known ? REFUSED[known] : "deviceBot.refused.other", nameWords(bot, language));
}

const DEVICE_LINES = {
  /** Under a card whose device is away. */
  card: "deviceBot.card.waits",
  /** The hint of an empty box whose bot's device is away. */
  box: "deviceBot.box.waits",
  /** The one grey line in a thread that waits for its device (frame 4). */
  drop: "deviceBot.drop.line",
  /** The same in a list's one line. */
  short: "deviceBot.drop.short",
  /** The head of the question about lost work (frame 5). */
  lost: "deviceBot.lost.head",
} as const satisfies Record<string, MessageKey>;

/** What a thread says of device `device` while it is away, or once it came back without its work. */
export function deviceLine(line: keyof typeof DEVICE_LINES, device: string, t: T, language: string): string {
  return t(DEVICE_LINES[line], nameWords({ name: "", device }, language));
}

/** The title of a card that asks leave for work on another device (frame 3), and the question about work that went with one (frame 5). */
export function cardWords(kind: "approval" | "lost", bot: { name: string; device: string }, t: T, language: string): string {
  return t(kind === "approval" ? "deviceBot.approval.title" : "deviceBot.lost.question", nameWords(bot, language));
}

/**
 * What Hide's question about cut work says: what happened, to the bot's device or, with none, to this Hide, and what
 * stopped, by the bot's name for one that is not the thread's own (`bot` null).
 */
export function lostWords(bot: { name: string; device?: string } | null, t: T, language: string): { head: string; question: string } {
  return {
    head: bot?.device ? deviceLine("lost", bot.device, t, language) : t("deviceBot.lost.here"),
    question: bot ? cardWords("lost", { name: bot.name, device: bot.device ?? "" }, t, language) : t("deviceBot.lost.own"),
  };
}

/**
 * Whether what waits in thread `row`'s line goes only once the person answered Hide's question about cut work among
 * `items`: one about a bot of this computer, since work lost with a device holds no line here.
 */
export function waitsForAnswer(items: readonly DeskItem[], row: DeviceRow | null | undefined): boolean {
  return items.some((item) => item.kind === "ask" && item.lost !== undefined && !item.answer && !item.replaced && !row?.device_bots?.some((bot) => bot.id === item.bot));
}

/** The device a card of bot `bot` waits for: no answer reaches it until the two are connected again (`reconnecting`). */
export function cardWaitsFor(bot: string | undefined, bots: readonly TalkBotFace[], row: DeviceRow | null | undefined): string | null {
  const away = row?.reconnecting;
  return away && bot !== undefined && bots.find((one) => one.id === bot)?.device_id === away.device_id ? away.device : null;
}

/**
 * The device thread `row`'s seat bot `seat` is on, while it is away: a message with no `@` waits for it in the core and goes
 * once it is back (frame 4), which the empty box says; the box itself sends as any thread's.
 */
export function seatAway(row: DeviceRow, seat: string): string | null {
  const bot = row.device_bots?.find((one) => one.id === seat);
  return bot?.unreachable === "not_connected" ? bot.device : null;
}

/** Whether the work a thread's row says goes on or waits is only an away device's, whose bot leads the thread or is its guest and is not heard of meanwhile: the drop line stands for it, and a bot of a device that is here keeps its working line. */
export function workUnheard(row: WorkRow): boolean {
  const away = row.device_bots?.filter((bot) => bot.unreachable === "not_connected").map((bot) => bot.id) ?? [];
  const taking = row.participants ?? [];
  return taking.some((one) => away.includes(one.bot)) && !taking.some((one) => !away.includes(one.bot) && (one.state === "working" || one.state === "thinking" || one.state === "waiting"));
}

/**
 * Whether a bot of another device has work of the thread that a stop ends there (■ and the menu's), while `취소`, which
 * takes back a thread still waiting for a seat of this machine, has nothing to take back: its turn, a message of it that
 * waits, or an `approval` of its that stands, which holds its turn. A question it asked, or work it left running after its
 * turn (`working`), leaves no turn to stop, as with this machine's bots.
 */
export function deviceAtWork(row: WorkRow, approval = false): boolean {
  return row.participants?.some((one) => (one.state === "thinking" || one.state === "waiting" || (approval && one.state === "asking")) && row.device_bots?.some((bot) => bot.id === one.bot)) === true;
}

/** Whether ■ stands over a thread for a bot of another device: its work there, while that device is connected; the thread's menu stops it otherwise. */
export function deviceStops(row: WorkRow & Pick<DeskThreadRow, "reconnecting">, approval: boolean): boolean {
  return !row.reconnecting && deviceAtWork(row, approval);
}

/**
 * Whose question card `item` of a thread is and whether Hide asks it about lost work, read from the card itself: a phone's
 * page is told what waits without either (`question`), and words its line as the desktop's (`deskAskLine`).
 */
export function askedOnDevice(item: number | null, items: readonly DeskItem[], row: DeviceRow | null): { device_bot?: DeskDeviceBot; lost?: DeskLostWork } {
  const card = item === null ? undefined : items.find((one) => one.id === item);
  if (card?.kind !== "approval" && card?.kind !== "ask") return {};
  const bot = row?.device_bots?.find((one) => one.id === card.bot);
  return { ...(bot ? { device_bot: bot } : {}), ...(card.kind === "ask" && card.lost ? { lost: card.lost } : {}) };
}
