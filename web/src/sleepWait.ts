// The line under a sleeping agent's row while it waits (PRD core-wait D-15,
// B18): what it waits on in a few words, `#12 CI 기다림`, `메모리 여유 기다림`
// with `확인 못 함` while its machine's memory cannot be read, `명령 기다림 ·
// <command>` with how its last run ended (mission-151), and under a
// day before its deadline the hours left; the row's hover holds the whole line
// a narrow sidebar cuts. Pure, so the sidebar row, the sleeping
// session row and their tests read one value.

import type { TFunction } from "i18next";
import { lastRunWords, shortCommand, waitUnreadWords } from "./missionLine";
import type { SleepWait } from "./snapshot";

const DAY_MS = 24 * 60 * 60 * 1000;
const HOUR_MS = 60 * 60 * 1000;

/** None for a target this build does not know, whose row then shows no wait line. */
export function sleepWaitWords(wait: SleepWait, now: number, t: TFunction<"translation">): string | null {
  const target = wait.target;
  // A pull request is named as its code host writes it (`#12`, `!12`).
  const pr = (number: number) => wait.reference?.label || `#${number}`;
  const what = "ci" in target ? t("agents.sleep.wait.ci", { pr: pr(target.ci) })
    : "pr" in target ? t("agents.sleep.wait.pr", { pr: pr(target.pr) })
      : "branch" in target ? t("agents.sleep.wait.branch", { branch: target.branch })
        : "mission" in target ? t("agents.sleep.wait.mission", { mission: target.mission })
          : "memory" in target ? (target.memory === true ? t("agents.sleep.wait.memory") : t("agents.sleep.wait.memorySize", { size: target.memory }))
            : "node" in target ? t("agents.sleep.wait.node", { mission: target.node.mission, node: target.node.node })
              : "run" in target ? t("agents.sleep.wait.run", { command: shortCommand(target.run.command) })
                : null;
  if (what === null) return null;
  const parts = [what];
  if (wait.unread) parts.push(waitUnreadWords(wait.unread, t));
  if ("run" in target) {
    const seen = wait.last_run ?? null;
    parts.push(lastRunWords(target.run, seen ? { seen, agoMs: Math.max(0, now - seen.at_unix_ms) } : null, t));
  }
  const left = wait.until_unix_ms - now;
  if (left > 0 && left < DAY_MS) parts.push(t("mission.wait.left", { hours: String(Math.max(1, Math.ceil(left / HOUR_MS))) }));
  return parts.join(" · ");
}
