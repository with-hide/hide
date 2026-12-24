import { useOpenSession } from "./deskFront";
import { conductorLink } from "./missionParts";
import { MailIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import type { Actions } from "./actions";
import { AttentionChoices } from "./components/mission-attention";
import { useElapsed } from "./components/elapsed";
import { HumanTurnDone, HumanTurnLine } from "./components/human-turn";
import { MissionPrMark } from "./components/mission-pr";
import { MissionPutAway } from "./components/mission-put-away";
import { repoName } from "./missionRepos";
import { HeldRowMenu, NetHandBack } from "./components/safety-net-choices";
import { StatusMark } from "./components/status-mark";
import { Button } from "./components/ui/button";
import { useInterfaceTranslation } from "./i18n/client";
import { cn } from "./lib/utils";
import { DecisionBanner } from "./MissionDecision";
import { attentionReasonText, awaitsOperator, heldLettersText, heldReasonText, heldRowChoices, type HeldRowChoice, mergePull, missionPull, nodeRepo, pullRefs, safetyNetKey, safetyNetLine, safetyNetUnsettledText, safetyNetWayOut, type TurnItem, turnItems } from "./missions";
import { MissionTakeOver } from "./MissionTakeOver";
import { useWorkerEscalation, useWorkerHumanTurn } from "./missionWorkers";
import { useMissionListed } from "./notices";
import type { Mission, MissionHeldNode, MissionNode, MissionOperatorAction, MissionSafetyNet } from "./snapshot";

// What only the operator can do in a mission now, above its map (PRD
// mission-map-git-criteria D-03, D-18, B18, B20, B25; PRD mission-node-simple
// B14; the principle of 2026-11-11 in hide-private docs/missions.md): the
// Conductor's decision, answered here as it always was, the one safety net
// card for the raises the Conductor has not settled, a raise only the
// operator settles with the choices its reason takes, a worker the core raised
// past its Conductor, a step only a person can take that a worker declared,
// with Done (operator decision 2026-11-13), the order to merge or join what waits for main, and,
// while the mission runs, a ready pull request the plan left to the operator
// (PRD mission-destination D-11). A
// node raised to the Conductor is not here, nor is work an agent carries, and
// with nothing to do the section is gone.

export function MissionTurn({ mission, device, actions, onSelect }: { mission: Mission; device: string | null; actions: Actions; onSelect: (key: string) => void }) {
  const { t } = useInterfaceTranslation();
  const escalationOf = useWorkerEscalation();
  const listed = useMissionListed(mission.id);
  // A mission no Conductor holds says so on its Conductor row, with 지휘 다시 열기 there (PRD mission-tool B13), unless raises stand: then the safety net card says it.
  const items = turnItems(mission, escalationOf).filter((item) => item.kind !== "takeover" || item.net !== null);
  if (items.length === 0) return null;
  // `내 차례 N` counts only what waits on the operator; an answered decision alone, on its way to the Conductor, is no one's turn of theirs, so its banner stands with no head (B3).
  // The head stands while the core's notice list holds the mission in 내 차례: one the operator put away keeps its items here to answer, with no head (notice map hole 3).
  const owed = listed ? items.filter(awaitsOperator).length : 0;
  const single = owed === 1 ? items.find(awaitsOperator) : undefined;
  const boxed = single?.kind === "decision" || single?.kind === "safety_net" || (single?.kind === "takeover" && single.net !== null);
  const putAway = owed > 0 ? <MissionPutAway mission={mission} actions={actions} label={t(owed > 1 ? "mission.putAllAway" : "taskLens.menu.putAway")} /> : null;
  return (
    <section aria-label={owed > 0 ? t("mission.turn", { count: owed }) : undefined} className="flex min-w-0 flex-col gap-xs px-md pb-sm" data-mission-turn={items.map((item) => item.kind).join(" ")}>
      {owed > 0 ? (
        <div className="flex min-w-0 items-center gap-sm" data-mission-turn-head-row="true">
          <h3 className="text-caption font-semibold text-mission-hold" data-mission-turn-head="turn">{t("mission.turn", { count: owed })}</h3>
          {!boxed ? putAway : null}
        </div>
      ) : null}
      {items.map((item, index) => <MissionTurnItem key={`${item.kind}-${index}`} item={item} mission={mission} device={device} actions={actions} onSelect={onSelect} putAway={boxed && item === single ? putAway : null} />)}
    </section>
  );
}

/**
 * One thing the mission asks, drawn as the map's 내 차례 draws it; a Hide Bot thread's mission card draws the same rows
 * for what is not its decision (with-hide/hide issue 3802), so a gate, a merge or a held raise is answered alike in both.
 */
export function MissionTurnItem({ item, mission, device, actions, onSelect, putAway }: { item: TurnItem; mission: Mission; device: string | null; actions: Actions; onSelect: (key: string) => void; putAway?: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const openSession = useOpenSession(actions);
  const conversation = <ConductorButton mission={mission} actions={actions} />;
  switch (item.kind) {
    case "decision":
      // A new question is a new banner: nothing written for the one before carries over to it (B26).
      return <DecisionBanner key={mission.question?.key ?? 0} mission={mission} device={device} actions={actions} onNode={onSelect} putAway={putAway} />;
    case "letters": {
      // The letters the Conductor has not got, and what the operator does: the Conductor's pane is where each reason is lifted (hide-private issue 678).
      const text = heldLettersText(item.letters, t);
      return (
        <Row data-mission-turn-item="letters" data-mission-turn-reason={item.letters.reason}>
          <MailIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-mission-hold" />
          <span className="min-w-0 flex-1 truncate text-body" title={text}>{text}</span>
          {conversation}
        </Row>
      );
    }
    case "worker_blocked":
      return (
        <Row data-mission-turn-item="worker_blocked">
          <StatusMark mark="turn" />
          <NodeChip mission={mission} node={item.node} onSelect={onSelect} />
          <span className="min-w-0 flex-1 truncate text-body" title={item.line ?? undefined} data-mission-turn-cause={item.cause}>
            {t("mission.turn.workerBlocked")}: {item.line ?? t(`mission.turn.cause.${item.cause}`)}
          </span>
          {item.node.pane_id ? <Button size="sm" variant="ghost" onClick={() => openSession(item.node.pane_id!, { terminal: true })} data-mission-turn-terminal="true">{t("mission.toTerminal")}</Button> : null}
        </Row>
      );
    case "human_turn":
      return <HumanTurnItem mission={mission} node={item.node} actions={actions} onSelect={onSelect} />;
    case "takeover":
    case "safety_net":
      // A new card from the core is a new card: a press on the one before leaves nothing off on it.
      return item.net ? <SafetyNetCard key={safetyNetKey(item.net)} mission={mission} net={item.net} actions={actions} onSelect={onSelect} putAway={putAway} /> : null;
    case "attention": {
      // Only a raise the operator settles first comes here: the Conductor's own failure, or a gate reached with no Conductor, which says what to look at (PRD mission-human-gate D-23).
      const what = item.attention.reason === "human_gate" && item.node.gate ? item.node.gate.look : attentionReasonText(item.attention.reason, item.attention.pr, t, item.attention.unmet_nodes, pullRefs(mission.nodes), item.attention.repo ?? nodeRepo(item.node));
      return (
        <Row data-mission-turn-item="attention" data-mission-turn-reason={item.attention.reason}>
          <StatusMark mark="turn" />
          <NodeChip mission={mission} node={item.node} onSelect={onSelect} />
          <span className="min-w-0 shrink truncate text-body" title={what} data-mission-turn-what="true">{what}</span>
          <AttentionChoices key={`${item.node.key}-${item.attention.since_unix_ms}`} mission={mission} node={item.node} attention={item.attention} actions={actions} className="ml-auto" />
        </Row>
      );
    }
    case "landing":
      return (
        <Row data-mission-turn-item={item.git ? "join" : "merge"}>
          <span className="shrink-0 text-body font-semibold">{t(item.git ? "mission.turn.join" : item.due ? "mission.turn.mergeDue" : "mission.turn.merge")}</span>
          <span className="flex min-w-0 flex-1 flex-wrap items-center gap-xxs" data-mission-landing-order={item.nodes.map((node) => node.key).join(" ")}>
            {item.nodes.map((node, index) => (
              <span key={node.key} className="flex min-w-0 items-center gap-xxs">
                {index > 0 ? <span aria-hidden="true" className="text-muted-foreground">→</span> : null}
                <NodeChip mission={mission} node={node} onSelect={onSelect} merging={!item.git} />
              </span>
            ))}
          </span>
          {conversation}
        </Row>
      );
  }
}

/**
 * The mission's one card for the raises its Conductor has not settled (the
 * principle of 2026-11-11, hide-private docs/missions.md): how many stand
 * and since when, with no Conductor that it has none, a row per held node
 * with its own raise's reason and age, and the one way out (mission-144 E1,
 * E6, `safetyNetWayOut`): `Conductor에게 다시 맡기기`, the Conductor's pane
 * from an older core that lists no choice, or 지휘 다시 열기. A held row's
 * `⋯` offers what the core lists for it (E2). A press sends one
 * `mission_attention` event and leaves every choice off until the core's
 * next card. It stands for the Conductor row while no Conductor holds the
 * mission, so the screen says that once.
 */
function SafetyNetCard({ mission, net, actions, onSelect, putAway }: { mission: Mission; net: MissionSafetyNet; actions: Actions; onSelect: (key: string) => void; putAway?: ReactNode }) {
  const { t } = useInterfaceTranslation();
  // While the mission's device does not answer, nothing is counted on.
  const age = useElapsed(mission.stale ? null : net.since_unix_ms);
  const [sent, setSent] = useState(false);
  const count = net.nodes.length;
  const head = !net.conductor_present ? t("mission.net.noConductor", { count }) : age ? t("mission.net.title", { count, age }) : safetyNetLine(net, t);
  const way = safetyNetWayOut(net);
  const off = sent || mission.stale === true;
  const settle = (node: string, action: MissionOperatorAction, since: number) => {
    setSent(true);
    actions.settleMissionNode(mission.id, node, action, since);
  };
  const resolve = way === "takeover" ? (
    <MissionTakeOver mission={mission} actions={actions} disabled={mission.stale} />
  ) : way === "hand_back" ? (
    <NetHandBack disabled={off} onPress={() => settle("", "hand_back", net.since_unix_ms)} />
  ) : <ConductorButton mission={mission} actions={actions} />;
  return (
    <div className="tone-hold flex min-w-0 flex-col gap-xs rounded-md border border-mission-hold/30 bg-mission-hold/8 px-sm py-xs [&>:not(:first-child)]:ml-[calc(var(--size-agent-mark)+var(--spacing-sm))]" data-mission-turn-item="safety_net" data-mission-safety-net={net.conductor_present ? "present" : "absent"}>
      <div className={cn("flex min-w-0 gap-sm", putAway ? "items-start" : "items-center")}>
        {putAway ? <span className="flex h-lh shrink-0 items-center text-body"><StatusMark mark="turn" /></span> : <StatusMark mark="turn" />}
        <span className="flex min-w-0 flex-1 flex-col">
          <span className={cn("text-body font-semibold", putAway ? "break-keep" : "truncate")} title={head} data-mission-safety-net-head="true">{head}</span>
          {net.conductor_present && age ? <span className={cn("break-keep text-caption", net.parent_told && !net.notice_held ? "text-foreground" : "text-muted-foreground")} data-mission-safety-net-untold={net.notice_held ?? undefined} data-mission-safety-net-parent={net.parent_told ? (net.parent_told.thread ?? net.parent_told.name) : undefined}>{safetyNetUnsettledText(net, t)}</span> : null}
          {putAway ? <span className="self-start">{resolve}</span> : null}
        </span>
        {putAway ? <span className="ml-auto flex h-lh shrink-0 items-center text-body">{putAway}</span> : resolve}
      </div>
      <ul className="flex min-w-0 flex-col gap-xxs" data-mission-safety-net-nodes={count}>
        {net.nodes.map((held) => <HeldRow key={held.key} mission={mission} held={held} disabled={off} onChoose={(choice) => settle(held.key, choice, held.since_unix_ms)} onSelect={onSelect} />)}
      </ul>
    </div>
  );
}

/** One node the safety net holds: the node, its raise's reason, how long that raise stood, and its `⋯` with the choices the core lists for it. */
function HeldRow({ mission, held, disabled, onChoose, onSelect }: { mission: Mission; held: MissionHeldNode; disabled: boolean; onChoose: (choice: HeldRowChoice) => void; onSelect: (key: string) => void }) {
  const { t } = useInterfaceTranslation();
  const age = useElapsed(mission.stale ? null : held.since_unix_ms);
  const node = mission.nodes.find((one) => one.key === held.key) ?? null;
  const reason = heldReasonText(held, mission.nodes, t);
  return (
    <li className="flex min-w-0 items-center gap-sm text-body" data-mission-held-node={held.key} data-mission-turn-reason={held.reason}>
      {node ? <NodeChip mission={mission} node={node} onSelect={onSelect} /> : <span className="min-w-0 shrink truncate text-caption">{held.title}</span>}
      <span className="min-w-0 flex-1 truncate" title={reason}>{reason}</span>
      {age ? <span className="shrink-0 text-caption text-muted-foreground">{t("mission.net.age", { age })}</span> : null}
      <HeldRowMenu held={held} choices={heldRowChoices(held)} disabled={disabled} onChoose={onChoose} />
    </li>
  );
}

/**
 * A worker's person's turn (operator decision 2026-11-13): the turn mark, the
 * node, what and where as the agent wrote it with Copy and its device, and
 * Done, the one event every surface of the turn sends, which settles it in
 * Needs You and the pane's head too. The declaration is the one its worker
 * row leads with, the same row whose escalation made this item.
 */
function HumanTurnItem({ mission, node, actions, onSelect }: { mission: Mission; node: MissionNode; actions: Actions; onSelect: (key: string) => void }) {
  const { t } = useInterfaceTranslation();
  const openSession = useOpenSession(actions);
  const turn = useWorkerHumanTurn(node);
  if (!turn) return null;
  return (
    <Row data-mission-turn-item="human_turn">
      <StatusMark mark="turn" human label={t("agents.human.mark")} />
      <NodeChip mission={mission} node={node} onSelect={onSelect} />
      <HumanTurnLine turn={turn} copy={actions.copyText} className="flex-1 text-body" />
      <HumanTurnDone turn={turn} actions={actions} className="shrink-0" />
      {node.pane_id ? <Button size="sm" variant="ghost" onClick={() => openSession(node.pane_id!, { terminal: true })} data-mission-turn-terminal="true">{t("mission.toTerminal")}</Button> : null}
    </Row>
  );
}

function Row({ children, ...data }: { children: ReactNode } & Record<`data-${string}`, string>) {
  return <div className="flex min-w-0 items-center gap-sm" {...data}>{children}</div>;
}

/** A node named in 내 차례, which picks it on the map (B25): its title, with its pull request's mark when it has one (PRD mission-tool B18). */
function NodeChip({ mission, node, onSelect, merging = false }: { mission: Mission; node: MissionNode; onSelect: (key: string) => void; merging?: boolean }) {
  const number = node.pr ?? (node.external && "pr" in node.external ? node.external.pr : null);
  const pull = merging ? mergePull(node) : { number, repo: nodeRepo(node), state: node.pr_state, reference: number == null ? null : missionPull(number, pullRefs([node]), nodeRepo(node)).reference, more: 0 };
  return (
    <button type="button" onClick={() => onSelect(node.key)} title={node.title} className="flex min-w-0 max-w-(--size-flow-title) shrink items-center gap-xxs rounded-xs bg-muted px-xs text-caption outline-none hover:bg-accent focus-visible:ring-1 focus-visible:ring-ring" data-mission-turn-node={node.key}>
      <span className="min-w-0 truncate">{node.title}</span>
      {pull.number != null ? <MissionPrMark number={pull.number} reference={pull.reference} host={node.pr_reference?.repository.host} state={pull.state} repo={repoName(mission, pull.repo)} /> : null}
      {pull.more > 0 ? <span>+{pull.more}</span> : null}
    </button>
  );
}

function ConductorButton({ mission, actions }: { mission: Mission; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const link = conductorLink(mission, actions, t);
  return <Button size="sm" variant="ghost" onClick={link.open} data-mission-conversation="true">{link.label}</Button>;
}
