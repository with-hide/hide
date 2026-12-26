// What 모아보기 draws of the core's list of pages (docs/ui-behavior/dashboard.md):
// the pages of the Overview's device and project, in the core's own order, and
// the words a page is named and dated by. The list itself, its order and its
// rules are the core's (`hide-core/src/dashboard.rs`).

import type { TFunction } from "i18next";
import type { Dashboard, DashboardAnswer, DashboardPage } from "./generated/snapshot";
import { formatDateTime, formatRelativeTime } from "./i18n/format";
import type { InterfaceLanguage } from "./i18n/locale";
import { ageWords } from "./overviewLens";
import type { Workspace } from "./snapshot";

/** How many of the agents' pages show before the rest are asked for. */
export const MADE_SHOWN = 4;

export type Gathered = { pinned: DashboardPage[]; servers: DashboardPage[]; made: DashboardPage[] };

/** The project a page is of, by the checkout the core names; none for a page of no project, or of one not listed now. */
export function projectOfPage(page: DashboardPage, projects: readonly Workspace[]): Workspace | null {
  if (!page.checkout_path) return null;
  return projects.find((project) => project.checkouts.some((checkout) => checkout.path === page.checkout_path)) ?? null;
}

/**
 * The pages of `deviceId` in their groups, of project `projectId` alone when
 * one is chosen. A page of a checkout Hide no longer lists is drawn only when
 * the operator pinned it.
 */
export function gatheredPages(dashboard: Dashboard | undefined, deviceId: string, projects: readonly Workspace[], projectId: string | null): Gathered {
  const groups: Gathered = { pinned: [], servers: [], made: [] };
  for (const page of dashboard?.pages ?? []) {
    if (page.device_id !== deviceId) continue;
    const project = projectOfPage(page, projects);
    if (projectId !== null && project?.id !== projectId) continue;
    if (page.group === "pinned") groups.pinned.push(page);
    else if (!project && page.checkout_path) continue;
    else if (page.group === "server") groups.servers.push(page);
    else groups.made.push(page);
  }
  return groups;
}

/** A page's name: the one it was given, its project's for a web server, else what the page calls itself, else its file or address. */
export function pageName(page: DashboardPage, project: Workspace | null): string {
  return page.name ?? (page.served && project ? project.label : null) ?? page.title ?? page.label;
}

/** What stands at the right of a page's name: when an agent made it, else its file or address unless that is its name already. */
export function pageDetail(page: DashboardPage, name: string, now: number, language: InterfaceLanguage, t: TFunction<"translation">): string | null {
  if (page.group === "made") return ageWords(language, now - page.at_unix_ms, t);
  return page.label === name ? null : page.label;
}

/** `어제 23:10`: the day beside today by its word, another by its date, and the time. */
export function whenWords(language: InterfaceLanguage, at: number, now: number): string {
  const day = (ms: number) => {
    const date = new Date(ms);
    return Math.round(Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()) / 86_400_000);
  };
  const days = day(now) - day(at);
  const time = formatDateTime(language, at, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
  const date = days === 0 || days === 1 ? formatRelativeTime(language, -days, "day") : formatDateTime(language, at, { month: "short", day: "numeric" });
  return `${date} ${time}`;
}

/** What a stopped server's tile says, or null while there is nothing to say of the page. */
export function stoppedWords(page: DashboardPage, now: number, language: InterfaceLanguage, t: TFunction<"translation">): string | null {
  if (page.state !== "off") return null;
  return page.stopped_unix_ms ? t("gathered.stoppedAt", { when: whenWords(language, page.stopped_unix_ms, now) }) : t("gathered.stopped");
}

/** The core's answer to the ask `requestId`, once it came. */
export function answerOf(dashboard: Dashboard | undefined, requestId: string | null): DashboardAnswer | null {
  if (requestId === null) return null;
  return dashboard?.answers.find((answer) => answer.request_id === requestId) ?? null;
}

/** The words for a refused add, by the core's reason. */
export function addFailure(reason: string, t: TFunction<"translation">): string {
  switch (reason) {
    case "invalid_address":
      return t("gathered.failed.invalid_address");
    case "not_html":
      return t("gathered.failed.not_html");
    case "html_unavailable":
      return t("gathered.failed.file");
    case "outside_checkout":
    case "path_outside_checkout":
    case "outside_file_on_device":
      return t("gathered.failed.outside");
    case "pin_limit":
      return t("gathered.failed.pin_limit");
    default:
      return t("gathered.failed.other");
  }
}
