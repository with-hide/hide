// The head of an agent's page (docs/ui-behavior/phone-app/conversation.md, An agent's page).

import { MessageSquareIcon, TerminalIcon } from "lucide-react";
import { useMemo, type ReactNode } from "react";
import { lineParts } from "../agentRow";
import { statusText } from "../agentStatus";
import { pullLabel } from "../codeHost";
import { Elapsed } from "../components/elapsed";
import { MissionChipFace, TONE_TEXT } from "../components/mission-tone";
import { Button } from "../components/ui/button";
import { Tabs, TabsList, TabsTrigger } from "../components/ui/tabs";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { chipWords, missionStalled, missionToneOf } from "../missions";
import { PR_LOOK } from "../prMark";
import { closeDetail, openPrPage, setTab } from "./connection";
import { PageHead } from "./layout";
import { DetailChildrenChip } from "./ListRows";
import { LooksChip } from "./Looks";
import { agentLinks, progress } from "./missionModel";
import { AgentLead, PhoneChip, PhoneHumanTurn, PlaceParts } from "./parts";
import { agentSince, type AgentKey, type DetailTab, type PhoneAgent } from "./protocol";
import { openMission, usePhone, type Detail } from "./store";

/** A cell of the head's switch: a touch target wide, drawn a control tall and pressed a touch target tall through the band its `after` adds above and below. */
const CELL = "relative h-(--size-control-lg) w-(--size-touch-target) rounded-sm px-none after:absolute after:inset-x-0 after:-inset-y-sm after:content-['']";

export function DetailHead({ agent, detail, tab, hasConversation, find, onBack }: { agent: PhoneAgent | null; detail: Detail | null; tab: DetailTab; hasConversation: boolean; /** The way to its conversation's find, while that shows. */ find: ReactNode; onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  const asleep = Boolean(agent?.sleep);
  const hasLooks = (detail?.looks?.rows.length ?? 0) > 0;
  const unseen = detail?.looks?.rows.filter((row) => row.unseen).length ?? 0;
  return (
    <PageHead
      back={{ label: t("mobile.list"), onClick: onBack, tag: "true" }}
      lead={agent ? <AgentLead agent={agent} /> : null}
      title={agent?.title ?? detail?.offList ?? ""}
      action={(
        // Over the line under it, so a press at the cells' lower edge is theirs.
        <span className="relative flex items-center gap-xs">
          {find}
          {hasConversation || hasLooks ? <ViewSwitch tab={tab} conversation={hasConversation} /> : null}
        </span>
      )}
    >
      {detail ? (
        <AgentLine agent={agent} state={!asleep}>
          {agent && !asleep ? <DetailChildrenChip key={`${agent.device_id}|${agent.pane_id}`} agent={agent} /> : null}
          {hasLooks ? <LooksChip unseen={unseen} on={tab === "looks"} onPress={() => setTab("looks")} data-phone-view="looks" data-state={tab === "looks" ? "active" : "inactive"} /> : null}
          <DetailLinks agentKey={detail.key} />
        </AgentLine>
      ) : null}
      {/* As far under the chips as a finger that presses one, or the copy beside the place, reaches past its own line. */}
      {agent ? <PhoneHumanTurn agent={agent} inset="mt-xl" /> : null}
    </PageHead>
  );
}

/**
 * The missions and pull requests this agent belongs to, one chip each on the head's second line, in the desktop pane header's
 * order (mission-131): the desktop's mission face (its mark, `!` for the operator's turn, `k/n`) and a pull request's state mark and
 * `#number`; the chip's name says the mission's title and a worker's step. A chip opens that page on its tab and closes the detail,
 * and the page's back opens this detail again (`goBack`). Nothing at all, not even its room, when the agent belongs to nothing.
 */
function DetailLinks({ agentKey }: { agentKey: AgentKey }) {
  const { t } = useInterfaceTranslation();
  const missions = usePhone((s) => s.missions);
  const prs = usePhone((s) => s.prs?.items ?? null);
  const notices = usePhone((s) => s.notices);
  const links = useMemo(() => agentLinks(agentKey, missions, prs, notices), [agentKey, missions, prs, notices]);
  if (links.missions.length === 0 && links.prs.length === 0) return null;
  // Each chip sits inside a press area of a touch target's height, so a row of them stays light.
  const chip = "-my-sm h-auto min-h-(--size-touch-target) max-w-full px-none py-none font-normal hover:bg-transparent";
  return (
    <div className="flex max-w-full min-w-0 shrink-0 flex-wrap gap-x-sm gap-y-xl" data-phone-detail-links="true">
      {links.missions.map(({ mission, node, turn }) => {
        const { done, total } = progress(mission);
        return (
          <Button key={mission.id} variant="ghost" className={chip} data-phone-detail-mission={mission.id}
            aria-label={[t("mobile.tab.missions"), mission.title, node?.title, `${done}/${total}`].filter(Boolean).join(" · ")} onClick={() => { openMission(mission.id); closeDetail(); }}>
            <PhoneChip className={cn("font-mono", TONE_TEXT[missionToneOf(mission.status, turn, missionStalled(mission))])} data-phone-detail-mission-progress={`${done}/${total}`}>
              <MissionChipFace turn={turn} delay={false} status={mission.status} counts={chipWords(mission).counts} icon="size-(--size-icon)" />
            </PhoneChip>
          </Button>
        );
      })}
      {links.prs.map((pr) => {
        const { icon: Icon, tone } = PR_LOOK[pr.state];
        return (
          <Button key={pr.key} variant="ghost" className={chip} data-phone-detail-pr={pr.key}
            aria-label={`${pullLabel(pr)} ${pr.title}`} onClick={() => { openPrPage(pr.key); closeDetail(); }}>
            <PhoneChip className="font-mono text-subtle-foreground">
              <Icon aria-hidden="true" className={cn("size-(--size-pr-icon) shrink-0", tone)} />
              {pullLabel(pr)}
            </PhoneChip>
          </Button>
        );
      })}
    </div>
  );
}

/** The head's switch between the agent's conversation and its terminal, two small cells; neither is lit while 볼 것 stands. */
function ViewSwitch({ tab, conversation }: { tab: DetailTab; conversation: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <Tabs value={tab} onValueChange={(value) => setTab(value as DetailTab)}>
      <TabsList className="gap-none rounded-md" data-phone-views="">
        {conversation ? <TabsTrigger value="conversation" className={CELL} aria-label={t("mobile.tab.conversation")} data-phone-view="conversation"><MessageSquareIcon aria-hidden="true" className="size-(--size-icon-lg)" /></TabsTrigger> : null}
        <TabsTrigger value="terminal" className={CELL} aria-label={t("mobile.tab.terminal")} data-phone-view="terminal"><TerminalIcon aria-hidden="true" className="size-(--size-icon-lg)" /></TabsTrigger>
      </TabsList>
    </Tabs>
  );
}

/** The column the head's second line starts in: under the title, after the back button. */
const HEAD_INSET = "ml-[calc(var(--size-touch-target)-var(--spacing-md)+var(--spacing-xs))]";

/**
 * The head's second line, the head's width: where the agent stands, the state's word in its mark's colour and how long ago it
 * changed (`state`, not while it sleeps, which the page says), its chips (`children`), then its project · branch, which gives way
 * first and is cut with `…`. A chip takes no more height than the words, its press reaching past the line, so one that comes or goes
 * moves nothing under the head; those the line cannot hold go on under it, as far apart as two presses are tall.
 */
function AgentLine({ agent, state, children }: { agent: PhoneAgent | null; state: boolean; children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const waiting = agent?.line ? lineParts(t, agent.wait === "children" && agent.wait_count === undefined ? { ...agent, wait_count: agent.descendants_working } : agent, agent.line).lead : null;
  // An agent asking the operator reads as their turn, not as the core's idle; one that waits for its children or for replies says so.
  const word = agent && state ? (waiting ?? (agent.mark === "turn" ? t("agents.mark.turn") : statusText(t, agent.status_code))) : null;
  return (
    <div className={cn("-mt-xs flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xl text-body text-muted-foreground [&_button]:-my-md", HEAD_INSET)} data-phone-head-line="" data-phone-status={word ?? undefined}>
      {agent && word ? <span className={cn("shrink-0", STATE_TONE[agent.mark])}>{word}</span> : null}
      {agent && word ? <Elapsed since={agentSince(agent)} className="shrink-0 font-mono" /> : null}
      {children}
      {/* Where a few letters of it have no room it goes whole: they wrap under the empty first piece, out of the one line that shows. */}
      {agent ? (
        <span className="-my-xs flex h-(--size-control-sm) min-w-0 flex-1 basis-0 flex-wrap content-start overflow-hidden">
          <span className="h-full w-0" />
          <span className="flex h-full min-w-(--size-touch-target) flex-1 basis-0 items-center gap-xs">{word ? <span aria-hidden="true">·</span> : null}<PlaceParts agent={agent} alone /></span>
        </span>
      ) : null}
    </div>
  );
}

/** The state's word takes the colour of the row's mark; a resting agent's is as quiet as its place. */
const STATE_TONE: Partial<Record<PhoneAgent["mark"], string>> = {
  going: "text-status-working",
  waiting: "text-status-working",
  turn: "text-warning",
  look: "text-warning",
  done: "text-success",
};
