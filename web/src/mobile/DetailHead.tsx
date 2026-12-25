// The head of an agent's page (docs/ui-behavior/phone-app/conversation.md, An agent's page): the one every conversation's page has
// (`TalkHead`), with what an agent has for it.

import { MessageSquareIcon, TerminalIcon } from "lucide-react";
import { useMemo } from "react";
import { lineParts } from "../agentRow";
import { statusText } from "../agentStatus";
import { StatusMark } from "../components/status-mark";
import { Button } from "../components/ui/button";
import { useInterfaceTranslation } from "../i18n/translator";
import { closeDetail, openPrPage, setTab } from "./connection";
import { ChildrenList, childrenCounts, opensChildren } from "./ListRows";
import { agentLinks } from "./missionModel";
import { AgentLead, DeviceTag, PhoneHumanTurn } from "./parts";
import { agentSince, keyTag, type AgentKey, type DetailTab, type PhoneAgent } from "./protocol";
import { openMission, usePhone, type Detail } from "./store";
import { FindRow, HeadRow, MissionHeadRow, OpenedRow, PrHeadRow, TalkHead, type HeadSheet, type HeadState } from "./TalkHead";

/** `onFind` opens its conversation's find, null while that is not on screen. */
export function DetailHead({ agent, detail, tab, hasConversation, onFind, onBack }: { agent: PhoneAgent | null; detail: Detail | null; tab: DetailTab; hasConversation: boolean; onFind: (() => void) | null; onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  const title = agent?.title ?? detail?.offList ?? "";
  const looks = detail?.looks?.rows ?? [];
  const unseen = looks.filter((row) => row.unseen).length;
  return (
    <TalkHead
      // The sheet is one agent's: another opened from it draws its own head.
      key={detail ? keyTag(detail.key) : ""}
      back={{ label: t("mobile.list"), onClick: onBack, tag: "true" }}
      lead={agent ? <AgentLead agent={agent} /> : null}
      title={title}
      state={agent ? headState(t, agent) : null}
      unseen={unseen}
      action={<OtherView tab={tab} conversation={hasConversation} looks={looks.length > 0} />}
      sheet={useAgentSheet({ title, agent, agentKey: detail?.key ?? null, views: looks.length, unseen, onFind })}
    >
      {agent ? <PhoneHumanTurn agent={agent} inset="mt-sm" /> : null}
    </TalkHead>
  );
}

/** An agent asking the operator reads as their turn, not as the core's idle; one that waits for its children or for replies says so; asleep, it says that. */
function headState(t: ReturnType<typeof useInterfaceTranslation>["t"], agent: PhoneAgent): HeadState {
  if (agent.sleep) return { mark: "asleep", word: t(agent.sleep.state === "waking" ? "panes.sleep.waking" : "panes.sleep.sleeping"), since: null };
  const waiting = agent.line ? lineParts(t, agent.wait === "children" && agent.wait_count === undefined ? { ...agent, wait_count: agent.descendants_working } : agent, agent.line).lead : null;
  return { mark: agent.mark, word: waiting ?? (agent.mark === "turn" ? t("agents.mark.turn") : statusText(t, agent.status_code)), since: agentSince(agent) };
}

/** Shows the other of the agent's conversation and its terminal, and from 볼 것 the way back to them; nothing where it has no other. */
function OtherView({ tab, conversation, looks }: { tab: DetailTab; conversation: boolean; looks: boolean }) {
  const { t } = useInterfaceTranslation();
  const other = tab !== "conversation" && conversation ? "conversation" : tab === "conversation" || (tab === "looks" && looks) ? "terminal" : null;
  if (!other) return null;
  const Icon = other === "conversation" ? MessageSquareIcon : TerminalIcon;
  return (
    <Button variant="ghost" size="icon" className="-mr-sm size-(--size-touch-target) text-subtle-foreground" aria-label={t(other === "conversation" ? "mobile.tab.conversation" : "mobile.tab.terminal")} data-phone-view={other} onClick={() => setTab(other)}>
      <Icon aria-hidden="true" className="size-(--size-icon-lg)" />
    </Button>
  );
}

/**
 * What the head leaves out: what works under the agent, which the sheet turns to, the Views it opened, each open mission it conducts or
 * works a step of and each listed pull request that names it, by its own row only, its conversation's find, and where it works. A press
 * goes there, and that page's back comes back to the agent.
 */
function useAgentSheet({ title, agent, agentKey, views, unseen, onFind }: { title: string; agent: PhoneAgent | null; agentKey: AgentKey | null; views: number; unseen: number; onFind: (() => void) | null }): HeadSheet | null {
  const { t } = useInterfaceTranslation();
  const missions = usePhone((s) => s.missions);
  const prs = usePhone((s) => s.prs?.items ?? null);
  const notices = usePhone((s) => s.notices);
  const links = useMemo(() => (agentKey ? agentLinks(agentKey, missions, prs, notices) : { missions: [], prs: [] }), [agentKey, missions, prs, notices]);
  // The page says a sleeping agent sleeps, and nothing works under it.
  const under = agent && !agent.sleep ? childrenCounts(t, agent) : null;
  const works = under !== null && under.count + under.subagents > 0;
  if (!agent && views === 0 && links.missions.length === 0 && links.prs.length === 0) return null;
  const children = t("mobile.about.children");
  return {
    // An agent gone from the list has no title, and the sheet and its press still need a name.
    title: title || t("mobile.tab.conversation"),
    rows: (go, turn) => (
      <>
        {works ? (
          <HeadRow
            label={children}
            value={<>{under.first ? <StatusMark mark={under.first.mark} human={under.first.human_turn != null} /> : null}{under.count > 0 ? under.count : null}{under.subagents > 0 ? <span>{under.count > 0 ? "· " : ""}{t("agents.subagents.section", { count: under.subagents })}</span> : null}</>}
            name={under.words}
            onPress={agent && opensChildren(agent) ? turn : undefined}
            data-phone-head-children={under.count}
          />
        ) : null}
        {views > 0 ? <OpenedRow count={views} unseen={unseen} onPress={go(() => setTab("looks"))} data-phone-view="looks" /> : null}
        {links.missions.map(({ mission, node, turn }) => <MissionHeadRow key={mission.id} mission={mission} turn={turn} step={node?.title} onPress={go(() => { openMission(mission.id); closeDetail(); })} />)}
        {links.prs.map((pr) => <PrHeadRow key={pr.key} pr={pr} onPress={go(() => { openPrPage(pr.key); closeDetail(); })} />)}
        {onFind ? <FindRow onPress={go(onFind)} /> : null}
        {agent ? <PlaceRow agent={agent} /> : null}
      </>
    ),
    page: agent ? { title: children, body: <ChildrenList agent={agent} rail={false} /> } : undefined,
  };
}

/** Where it works: the tool whose work it is and its project, then its branch and the device it runs on. */
function PlaceRow({ agent }: { agent: PhoneAgent }) {
  const { place, project } = agent;
  const branch = place && project && place.startsWith(`${project} · `) ? place.slice(project.length + 3) : null;
  const where = branch ? project : place;
  if (!where && !agent.tool && !agent.device_label) return null;
  return <HeadRow half label={[agent.tool, where].filter(Boolean).join(" · ")} value={branch || agent.device_label ? <>{branch ? <span className="min-w-0 wrap-anywhere">{branch}</span> : null}{agent.device_label ? <DeviceTag label={agent.device_label} /> : null}</> : null} data-phone-head-place={place ?? ""} />;
}
