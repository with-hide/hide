// A bot connection in the same practice room as the lesson on giving a bot work.
// The code, clipboard and join all stay inside the practice window.
import type { AccessCall, MadeBot } from "../../accessCall";
import { BOT_NAME } from "../../externalTools";
import type { AccessSection } from "../../snapshot";
import { PRACTICE_COPY, type PracticeWorld } from "../world";
import { HIDE_BOTS_WORLD, INVEST, type HideBotsModel } from "./hide-bots";

export const CONNECTION = "nightly-connection";
export const SENT = "practice_bot_sent";
// Fixed practice-only invites from hide-relay-protocol/tests/fixtures/bot-relay.json.
const INVITE = "hb1-eyJ2IjoxLCJkZXZpY2Vfa2V5IjoiNmtwc1ktS2NVZ3EtOVZCN0V5N0YtWlZIZHE2LXZudVNRaDdxYVJSRzBpdyIsIm5vaXNlX2tleSI6IkNRa0pDUWtKQ1FrSkNRa0pDUWtKQ1FrSkNRa0pDUWtKQ1FrSkNRa0pDUWsiLCJyb29tIjoiX29Fc0V2T3JUT2FzWGJhYXcxTDVCc3NiRWU5RC16UGlVdTlfOVZJbU9JayIsImNvZGUiOiJFUkVSRVJFUkVSRVJFUkVSRVJFUkVRIn0";
const RENEWED_INVITE = "hb1-eyJ2IjoxLCJkZXZpY2Vfa2V5IjoiNmtwc1ktS2NVZ3EtOVZCN0V5N0YtWlZIZHE2LXZudVNRaDdxYVJSRzBpdyIsIm5vaXNlX2tleSI6IkNRa0pDUWtKQ1FrSkNRa0pDUWtKQ1FrSkNRa0pDUWtKQ1FrSkNRa0pDUWsiLCJyb29tIjoiX29Fc0V2T3JUT2FzWGJhYXcxTDVCc3NiRWU5RC16UGlVdTlfOVZJbU9JayIsImNvZGUiOiJJaUlpSWlJaUlpSWlJaUlpSWlJaUlnIn0";
const CODE_MS = 10 * 60_000;
const JOINS_AFTER_MS = 4_000;

export type BotsModel = {
  room: HideBotsModel;
  invite: MadeBot | null;
  copied: boolean;
  sentAt: number | null;
  joinedAt: number | null;
};

export const made = (model: BotsModel) => model.invite !== null;
export const copied = (model: BotsModel) => model.copied;
export const joined = (model: BotsModel) => model.joinedAt !== null;

function access({ invite, joinedAt }: BotsModel): AccessSection {
  const section: AccessSection = { machine: "practice", limit: 16, pending: [], invites: [], connections: [] };
  if (!invite) return section;
  const { id, name, mode, expires_ms } = invite;
  if (joinedAt === null) section.invites.push({ id, name, mode, created_ms: expires_ms - CODE_MS, expires_ms });
  else section.connections.push({ id, name, mode, program: null, created_ms: joinedAt, last_used_ms: joinedAt, post_count: 0, agent_count: 0, mission_count: 0 });
  return section;
}

function call(model: BotsModel, asked: AccessCall) {
  const refuse = (code: string) => ({ model: null, answer: { ok: false as const, code } });
  if (asked.call === "invite") {
    if (asked.mode.kind !== "bot" || asked.mode.bot !== INVEST || !BOT_NAME.test(asked.name)) return refuse("invalid_request");
    if (model.invite) return refuse("access_name_taken");
    const invite = { id: CONNECTION, name: asked.name, mode: asked.mode, code: INVITE, expires_ms: Date.now() + CODE_MS };
    return { model: { ...model, invite }, answer: { ok: true as const, value: invite } };
  }
  if (!model.invite || joined(model) || asked.id !== CONNECTION) return refuse("access_invite_gone");
  if (asked.call === "renew") {
    const invite = { ...model.invite, code: RENEWED_INVITE, expires_ms: Date.now() + CODE_MS };
    return { model: { ...model, invite }, answer: { ok: true as const, value: invite } };
  }
  return { model: null, answer: { ok: true as const, value: model.invite } };
}

export const BOTS_WORLD: PracticeWorld<BotsModel> = {
  room: INVEST,
  initial: () => ({ room: HIDE_BOTS_WORLD.initial(), invite: null, copied: false, sentAt: null, joinedAt: null }),
  snapshot: (model, now) => ({ ...HIDE_BOTS_WORLD.snapshot(model.room, now), frames: { access: access(model) } }),
  panes: (model) => HIDE_BOTS_WORLD.panes(model.room),
  screen: (model, pane, cols) => HIDE_BOTS_WORLD.screen(model.room, pane, cols),
  access: call,
  apply(model, event) {
    switch (event.kind) {
      case PRACTICE_COPY:
        return event.payload.what === "bot sentence" && made(model) && !copied(model) ? { ...model, copied: true } : null;
      case SENT:
        return copied(model) && model.sentAt === null ? { ...model, sentAt: Date.now() } : null;
      case "practice_bot_joins":
        return model.sentAt !== null && !joined(model) ? { ...model, joinedAt: Date.now() } : null;
      case "access_invite_cancel":
        return event.payload.id === CONNECTION && !joined(model) ? { ...model, invite: null, copied: false, sentAt: null } : null;
      default: {
        const room = HIDE_BOTS_WORLD.apply(model.room, event);
        return room ? { ...model, room } : null;
      }
    }
  },
  later: (model) => model.sentAt !== null && !joined(model)
    ? { at: model.sentAt + JOINS_AFTER_MS, event: { kind: "practice_bot_joins", payload: {} } }
    : null,
};
