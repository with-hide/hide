// What's new scene for going on past a usage limit: in Settings an agent has
// two accounts, and a press turns on the switch that goes on in the next one.
// In its pane the agent fixes twelve tests one by one, reaches the first
// account's limit and moves to the other by itself, its conversation kept.
// That one runs out too, and 이어하기 hands the work to another agent, which
// reads the conversation and finishes the tests in the same pane. It is drawn from the screens' own parts and
// words (`AgentRow`, `InlineProfiles`, the limit row's words and the menu's
// styles; the menu stands in the picture, since the real one opens in a layer
// outside it), and the work and the accounts are invented, never the
// operator's.

import { useRef } from "react";
import type { Actions } from "../../actions";
import { agentProductName } from "../../agentAdapters";
import { AgentMark } from "../../AgentMark";
import { continueName, movingWords } from "../../agentRow";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { AgentRow } from "../../settings/AgentRow";
import type { Device, KitAgent, KitPiece } from "../../snapshot";
import { resetTime } from "../../usage";
import { AddProfileButton, InlineProfiles, type AgentProfilesView, type ProfileView } from "../agent-profiles";
import { Group } from "../settings-rows";
import { Button } from "../ui/button";
import { menuContent, menuItem, menuLabel, menuSeparator, menuTrailing } from "../ui/menu-styles";
import { ScenePointer, usePointerAt } from "./pointer";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const LIMIT_CONTINUE_LOOP_MS = 15_000;
/** In Settings the pointer comes to the switch and turns it on. */
const POINT = 500;
const ON = 1_500;
/** The pane: the agent works, then its account's limit stops it and it moves by itself. */
const PANE = 2_900;
const LIMIT = 4_300;
/** It goes on in the other account, under the same conversation. */
const MOVED = 6_100;
/** That account runs out too: the row says so and holds 이어하기. */
const SPENT = 8_000;
const MENU_POINT = 8_500;
const MENU = 9_300;
/** The other agent is picked and takes the work over. */
const PICK_POINT = 9_900;
const PICK = 10_900;
const TAKEN = 12_300;
const DONE = 13_300;
/** The moment a still picture shows: every account used up, and the menu of where the work can go. */
export const LIMIT_CONTINUE_STILL_MS = 10_500;

/** How long the pointer's press rings before it leaves. */
const RING = 500;
const TAKER = "codex";
const OTHERS = [{ kind: TAKER, left: 82 }, { kind: "antigravity", left: 64 }] as const;
/** The tests the agent fixes, as its screen names them: code, in no language. The first account reaches the fifth, the next the ninth. */
const TESTS = ["checkout/card", "checkout/transfer", "refund/full", "refund/partial", "coupon/stack", "coupon/expired", "tax/rounding", "receipt/email", "webhook/retry", "webhook/signature", "limit/daily", "currency/krw"];
const BY_FIRST = 5;
const BY_NEXT = 9;
/** Whose sign-ins the two accounts are, as a row names them: invented, at domains nobody can own. */
const WHO = "mina@example.com";
const WHO_NEXT = "mina@work.example";
const NONE = () => undefined;
const NO_ACTIONS = {} as Actions;
/** No machine's id, so a row reads nothing of the operator's own. */
const DEVICE = { id: "whats-new" } as Device;

const IN_PLACE: KitPiece = { state: "installed", why: null, location: null, repairs: false };
const kit = (id: string, label: string): KitAgent => ({ id, label, availability: "available", enabled: true, chosen: true, skill: IN_PLACE, hook: IN_PLACE, partial: false, features: [], sessions: 0, doc_url: "", update: null });
const AGENTS = ["claude-code", TAKER, "antigravity", "grok", "pi", "omp", "opencode", "hermes"].map((id) => kit(id, agentProductName(id)));

type Beat = "off" | "on" | "working" | "moving" | "moved" | "spent" | "menu" | "handing" | "taken" | "done";

function beatAt(at: number): Beat {
  if (at >= DONE) return "done";
  if (at >= TAKEN) return "taken";
  if (at >= PICK) return "handing";
  if (at >= MENU) return "menu";
  if (at >= SPENT) return "spent";
  if (at >= MOVED) return "moved";
  if (at >= LIMIT) return "moving";
  if (at >= PANE) return "working";
  return at >= ON ? "on" : "off";
}

/** What the pointer goes to at this moment, and whether it presses it. */
function pointerAt(at: number): { target: string | null; shown: boolean; pressed: boolean } {
  if (at < PANE) return { target: "[data-auto-switch] button", shown: at >= POINT && at < ON + RING, pressed: at >= ON };
  if (at < MENU + RING) return { target: at >= MENU_POINT ? "[data-scene-continue]" : null, shown: at >= MENU_POINT, pressed: at >= MENU };
  return { target: at >= PICK_POINT && at < PICK ? `[data-scene-continue-to="${TAKER}"]` : null, shown: at < PICK + RING, pressed: at >= PICK };
}

export function LimitContinueScene({ at }: SceneProps) {
  const scene = useRef<HTMLDivElement>(null);
  const beat = beatAt(at);
  const { target, shown, pressed } = pointerAt(at);
  const place = usePointerAt(scene, target, { left: 88, top: 40 }, at);
  return (
    <div ref={scene} className={cn("relative flex flex-col overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="limit-continue" data-scene-beat={beat} aria-hidden inert>
      <style>{SCENE_CSS}</style>
      {beat === "off" || beat === "on" ? <Accounts on={beat === "on"} /> : <Pane beat={beat} at={at} />}
      <ScenePointer {...place} shown={shown} pressed={pressed} />
    </div>
  );
}

/** Settings › Agents: the installed agents, the first with its two accounts and the switch at the box's foot. */
function Accounts({ on }: { on: boolean }) {
  const { t } = useInterfaceTranslation();
  const account = { program: null, account: null, envKeys: [], install: null, login: "signed_in", sameAs: null, wrapperFolder: false, shares: false } satisfies Partial<ProfileView>;
  const view: AgentProfilesView = {
    agent: "claude-code",
    label: agentProductName("claude-code"),
    way: "folder",
    program: "claude",
    profiles: [
      { ...account, id: "default", name: "", who: WHO, builtIn: true, isDefault: true, usageLeft: 6 },
      { ...account, id: "work", name: t("whatsNewScene.limitContinue.account"), who: WHO_NEXT, builtIn: false, isDefault: false, usageLeft: 88 },
    ],
  };
  return (
    <div className="wns-fade p-lg">
      <Group title={t("agents.builtinCount", { count: AGENTS.length })}>
        {AGENTS.map((agent) => (
          <div key={agent.id}>
            <AgentRow device={DEVICE} agent={agent} actions={NO_ACTIONS} onAct={NONE} accounts={agent.id === view.agent ? null : <AddProfileButton agent={agent.id} label={agent.label} short />} />
            {agent.id === view.agent ? <InlineProfiles view={view} autoSwitch={{ on, skipped: () => false }} /> : null}
          </div>
        ))}
      </Group>
    </div>
  );
}

/** The agent's pane: its head wears the account it runs in, the row under it says the limit, and its words stay through the first move. */
function Pane({ beat, at }: { beat: Exclude<Beat, "off" | "on">; at: number }) {
  const { t, i18n } = useInterfaceTranslation();
  const account = t("whatsNewScene.limitContinue.account");
  const taken = beat === "taken" || beat === "done";
  const first = beat === "working" || beat === "moving";
  const spent = beat === "spent" || beat === "menu";
  const stop = beat === "moving" ? { moving: { to: account } } : beat === "handing" ? { moving: { agent: TAKER, to: null } } : null;
  const moving = movingWords(t, stop as Parameters<typeof movingWords>[1]);
  const opens = new Date();
  opens.setHours(3, 0, 0, 0);
  const limit = t("agents.continue.until", { time: resetTime(requireInterfaceLanguage(i18n.language), opens.getTime(), opens) });
  return (
    <>
      <div className="wns-fade flex h-(--size-pane-header) shrink-0 items-center gap-sm bg-card px-sm text-caption text-muted-foreground">
        <span key={taken ? "taker" : first ? "first" : "next"} className={cn("flex", !first && "wns-pop")} data-scene-runs-in={taken ? TAKER : first ? "default" : "work"}>
          <AgentMark kind={taken ? TAKER : "claude"} profile={taken || first ? null : account} />
        </span>
        <span className="min-w-0 flex-1 truncate">{t("whatsNewScene.limitContinue.agent")}</span>
      </div>
      <div className="relative shrink-0">
        {moving ? (
          <div className="wns-fade flex h-(--size-pane-header) items-center border-t border-border bg-card px-sm text-caption text-muted-foreground" data-scene-row="moving"><span className="truncate">{moving}</span></div>
        ) : spent ? (
          <div className="wns-fade flex h-(--size-pane-header) items-center gap-sm border-b border-hairline bg-card px-sm text-caption" data-scene-row="spent">
            <span className="shrink-0 font-medium text-open-ask">{t("agentSessions.tag.blocked")}</span>
            <span className="min-w-0 flex-1 truncate text-body font-medium">{t("agents.continue.spent")}</span>
            <Button size="sm" className="shrink-0" data-scene-continue="true">{t("agents.continue.action")}</Button>
          </div>
        ) : null}
        {beat === "menu" ? <ContinueMenu /> : null}
      </div>
      <div className="min-h-0 flex-1 overflow-hidden px-md py-md font-mono text-body text-muted-foreground" key={taken ? "taker" : "agent"}>
        {taken ? (
          <Lines lines={[["●", t("whatsNewScene.limitContinue.read")], ...fixed(at, TAKEN + 300, DONE - 100, 0, TESTS.length), ...(beat === "done" ? [["●", t("whatsNewScene.limitContinue.done")] as const] : [])]} />
        ) : (
          <Lines
            lines={[
              ["❯", t("whatsNewScene.limitContinue.request")],
              ["●", t("whatsNewScene.limitContinue.first")],
              ...fixed(at, PANE + 200, LIMIT - 200, 0, BY_FIRST),
              ...(beat === "working" ? [] : [["■", limit] as const]),
              ...(first ? [] : [["●", t("whatsNewScene.limitContinue.next")] as const]),
              ...(first ? [] : fixed(at, MOVED + 400, SPENT - 200, BY_FIRST, BY_NEXT)),
              ...(first || beat === "moved" ? [] : [["■", limit] as const]),
            ]}
          />
        )}
      </div>
    </>
  );
}

type Line = readonly [mark: "❯" | "●" | "✓" | "■", words: string];

/** The tests from `after` to `last` that pass by the moment `at`, one after another between `from` and `to`. */
function fixed(at: number, from: number, to: number, after: number, last: number): Line[] {
  const passed = Math.min(last - after, Math.max(0, Math.floor(((at - from) / (to - from)) * (last - after)) + 1));
  return at < from ? [] : TESTS.slice(after, after + passed).map((name) => ["✓", `${name}.test.ts`]);
}

/** The agent's own screen, a line at a time; ✓ is a test that passes now and ■ where a limit stopped it. */
function Lines({ lines }: { lines: readonly Line[] }) {
  return lines.map(([mark, words], index) => (
    <p key={index} className={cn("wns-rise mb-sm flex gap-sm", mark === "■" ? "text-warning" : mark === "✓" ? "pl-md text-muted-foreground" : "text-foreground")} data-scene-line={mark}>
      <span className={cn("shrink-0", mark === "✓" && "text-success")}>{mark}</span>
      <span className="min-w-0">{words}</span>
    </p>
  ));
}

/** 이어하기's menu as the pane opens it: the agent's other account, used up too, then the other agents. */
function ContinueMenu() {
  const { t } = useInterfaceTranslation();
  const left = (percent: number) => <span className={menuTrailing}>{t("agentProfiles.state.left", { percent })}</span>;
  return (
    <div className={cn(menuContent, "wns-fade absolute top-full right-sm z-0 mt-xxs")} data-scene-menu="true">
      <div className={menuLabel}>{t("agents.continue.accounts")}</div>
      <div className={menuItem}><AgentMark kind="claude" />{WHO}{left(0)}</div>
      <div className={menuSeparator} />
      <div className={menuLabel}>{t("agents.continue.agents")}</div>
      {OTHERS.map(({ kind, left: percent }) => (
        <div key={kind} className={menuItem} data-highlighted={kind === TAKER ? "" : undefined} data-scene-continue-to={kind}><AgentMark kind={kind} />{continueName(t, { agent: kind, to: null })}{left(percent)}</div>
      ))}
    </div>
  );
}
