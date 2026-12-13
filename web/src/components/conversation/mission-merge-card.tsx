import { useInterfaceTranslation } from "../../i18n/translator";
import { missionNumber, nodeRepo, pullKey } from "../../missions";
import type { MissionBrief, MissionNodeBrief, MissionNodePr } from "../../snapshot";
import { remainingPulls } from "../../threadMission";
import { KindIcon } from "../kind-mark";
import { MissionPrMark } from "../mission-pr";
import { Button } from "../ui/button";

/** The phone has the mission page but no project address for opening a pull by number. */
export function MissionMergeCard<N extends MissionNodeBrief & { prs?: MissionNodePr[] }>({ mission, onOpen, onPull }: {
  mission: MissionBrief<N> & { title: string; github_stale?: boolean };
  onOpen: () => void;
  // The node and the pull request, so two repositories' #12 open apart (PRD mission-multi-repo D-18).
  onPull?: (node: N, pr: MissionNodePr) => void;
}) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-sm rounded-lg border border-border px-md py-sm" data-thread-mission-end="merge_wait" data-thread-mission-id={mission.id}>
      <KindIcon kind="mission" className="size-(--size-icon-sm)" />
      <Button variant="text-link" size="inline" className={onPull ? "max-w-full" : "min-h-(--size-touch-target) max-w-full"} onClick={onOpen} title={mission.title}>
        <span className="truncate">{missionNumber(mission.id) ?? mission.title}</span>
      </Button>
      <span className="break-keep text-body font-semibold">{t("mission.pill.mergeWait")}</span>
      {remainingPulls(mission).map(({ node, pr }) => {
        const mark = <MissionPrMark number={pr.number} reference={pr.reference} host={pr.host} state={pr.state} stale={mission.github_stale} />;
        const key = pullKey(pr.repo ?? nodeRepo(node), pr.number);
        return onPull ? (
          <Button key={key} variant="secondary" size="sm" onClick={() => onPull(node, pr)} data-thread-mission-pull={pr.number}>{mark}</Button>
        ) : <span key={key}>{mark}</span>;
      })}
    </div>
  );
}
