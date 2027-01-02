import { ChevronDownIcon, ChevronLeftIcon, ChevronRightIcon, HouseIcon, PlusIcon } from "lucide-react";
import type { MentionFile, MentionMore, MentionProject, MentionRow, MentionSession, MentionThread, MentionTree } from "../../deskComposer";
import { THREAD_STATE, threadStateWord } from "../../deskThreads";
import { fileIcon, folderIcon } from "../../fileIcons";
import { FileMark } from "../file-mark";
import { AgentMark } from "../../AgentMark";
import { BotFace, type DeskBotFaceOf } from "../bot-mark";
import { rowBotFace } from "../../deskBots";
import { useShellStore } from "../../store";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { Elapsed } from "../elapsed";
import { SessionRowBody } from "../session-row";
import { StatusMark } from "../status-mark";
import { Command, CommandGroup, CommandItem, CommandSeparator, CommandShortcut } from "../ui/command";
import { Button } from "../ui/button";
import { Kbd } from "../ui/kbd";
import { DeskMenuList, MENTION_ROWS, type DeskMenuIds } from "./desk-menu";
import { mentionBotWords, type MentionBot } from "../../botTalk";
import type { MentionGroup } from "./composer-menus";

/** A menu whose groups all show whole. */
const NO_MORE: Readonly<Record<MentionGroup, MentionMore>> = { bots: 0, files: 0, sessions: 0, threads: 0, projects: 0 };

export type { MentionFile, MentionProject, MentionSession } from "../../deskComposer";

const NO_BOTS: readonly MentionBot[] = [];

/** A group of the menu: apart from the one over it by room, its title's `모두 보기` on the title's line. */
const GROUP = "relative mt-sm first:mt-none";

/** How far a child row sits in under its parent, by depth (D-84); a deeper one stays at the last. */
const INDENT = ["", "pl-xl", "pl-xxl", "pl-xxxl"] as const;

/**
 * The `@` menu (D-70, D-84, B18, B48), in the panel Desk's composer menus
 * share (`desk-menu.tsx`, feedback 1 frame P 가): the sessions as a tree of one-line
 * rows (its marks, its name, then its project, branch and state muted; operator 2026-12-04), parents first with their children folded under `▸ 하위 n`, then the
 * Hide Bot's threads in its own boxes (`스레드`, PRD hide-bot-threads B19: the face,
 * number, title and state), then the projects, all filtered by what follows `@`; a search adds a `하위 세션`
 * group of the children it found, each with its parent's name. `↵` on a
 * session hands the task to it, on a project starts a new thread there, and
 * `⇥` on a project enters it: then the menu lists its running sessions under
 * `＋ 새 스레드`, and `⇧⇥` or Esc goes back. `active` is the highlighted
 * row's value, `session:<pane>`, `thread:<n>`, `project:<path>` or `file:<path>`; the
 * composer moves it and folds a row with → and ←, and pressing `하위 n`
 * folds it here. A session's box lists its project's files that match above
 * the sessions (`files`, mission-106), each its mark, its name and its folder.
 */
export function DeskMentionMenu({ tree, bots = NO_BOTS, onBot, threadFace = null, files = [], browse, more = NO_MORE, searching = false, entered = null, active, onActive, onSession, onProject, onThread, onFile, onMore, onFold, onBack, onIds }: {
  tree: MentionTree;
  /** A Hide Bot box's other bots, first (PRD bot-to-bot-talk 3): each its face, its name and its role's first sentence, by when each was last called, a third one a thread cannot take dimmed with why. */
  bots?: readonly MentionBot[];
  onBot?: (bot: MentionBot) => void;
  /** What each group's title says at its right: `n개 모두 보기`, which opens the group in place, or `접기` once open (`mentionGroup`). */
  more?: Readonly<Record<MentionGroup, MentionMore>>;
  onMore?: (group: MentionGroup) => void;
  /** The bot whose threads the menu lists, whose face each wears (PRD Hide Bot 2 B6, B15); each thread's own bot's when null. */
  threadFace?: DeskBotFaceOf | null;
  files?: readonly MentionFile[];
  browse?: { heading: string; empty: string };
  /** Words follow `@`: the session group is the search's. */
  searching?: boolean;
  /** The project entered with ⇥, and its running sessions. */
  entered?: { project: MentionProject; sessions: readonly MentionSession[] } | null;
  active: string;
  onActive: (value: string) => void;
  onSession: (session: MentionSession) => void;
  onProject: (project: MentionProject) => void;
  onThread?: (thread: MentionThread) => void;
  onFile?: (file: MentionFile) => void;
  onFold: (session: MentionSession, open: boolean) => void;
  onBack: () => void;
  /** The list's and the highlighted row's ids, for the box (`DeskMenuList`). */
  onIds?: (ids: DeskMenuIds | null) => void;
}) {
  const { t, i18n } = useInterfaceTranslation();
  const moreOf = (group: MentionGroup) => {
    const held = more[group];
    if (held === 0) return null;
    return (
      <CommandItem value={`more:${group}`} onSelect={() => onMore?.(group)} className="absolute top-0 right-0 py-none! text-micro text-muted-foreground" data-desk-mention-more={group} data-desk-mention-more-open={held === "open" ? "true" : undefined}>
        {held === "open" ? t("desk.mention.less") : t("desk.mention.more", { count: held })}
      </CommandItem>
    );
  };
  const session = (row: MentionRow) => {
    const one = row.session;
    const line = [one.project, one.branch, one.detail].filter((part): part is string => Boolean(part)).join(" · ");
    return (
      <CommandItem key={one.id} value={`session:${one.id}`} onSelect={() => onSession(one)} className={INDENT[Math.min(row.depth, INDENT.length - 1)]} data-desk-mention-session={one.id} data-desk-mention-depth={row.depth}>
        <SessionRowBody
          size="menu"
          mark={<><StatusMark mark={one.mark} /><AgentMark kind={one.agent_kind} /></>}
          head={<>
            <span className="min-w-0 shrink truncate font-medium">
              {row.crumb ? <span className="font-normal text-muted-foreground" data-desk-mention-crumb="true">{t("desk.mention.crumb", { name: row.crumb })}</span> : null}
              {one.name}
            </span>
            <span className="min-w-0 flex-1 truncate text-caption text-muted-foreground" data-desk-mention-line={line ? "true" : undefined}>{line}</span>
            {row.children > 0 ? (
              <Button
                variant="text"
                size="inline"
                tabIndex={-1}
                className="shrink-0 gap-xxs text-micro text-muted-foreground"
                aria-expanded={row.open}
                aria-label={t(row.open ? "desk.mention.closeChildren" : "desk.mention.openChildren", { name: one.name, count: row.children })}
                onPointerDown={(event) => event.preventDefault()}
                onClick={(event) => {
                  event.stopPropagation();
                  onFold(one, !row.open);
                }}
                data-desk-mention-fold={row.open ? "open" : "closed"}
              >
                {row.open ? <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm)" /> : <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" />}
                {t("desk.mention.children", { count: row.children })}
              </Button>
            ) : <Elapsed since={one.last_prompt_at_unix_ms} className="shrink-0 font-mono text-micro text-muted-foreground" />}
          </>}
        />
      </CommandItem>
    );
  };
  const enteredRows = (entered?.sessions ?? []).map((one) => ({ session: one, depth: 0, children: 0, open: false, crumb: null }));
  return (
    <Command value={active} onValueChange={onActive} shouldFilter={false} loop aria-label={browse?.heading ?? t("desk.mention.menu")} className="bg-transparent" data-desk-mention-menu={entered ? "project" : "top"}>
      <DeskMenuList className={MENTION_ROWS} active={active} onIds={onIds}>
        {entered ? (
          <>
            <Button variant="ghost" size="sm" className="w-full justify-start gap-xs px-sm text-caption font-normal text-muted-foreground" onClick={onBack} data-desk-mention-back="true">
              <ChevronLeftIcon aria-hidden="true" className="size-(--size-icon-sm)" />
              <span className="font-medium text-foreground">{entered.project.name}</span>
              <span className="ml-auto flex items-center gap-xxs">{t("desk.mention.back")}<Kbd>⇧⇥</Kbd></span>
            </Button>
            <CommandItem value={`new:${entered.project.id}`} onSelect={() => onProject(entered.project)} data-desk-mention-new="true">
              <PlusIcon aria-hidden="true" />
              <span className="flex-1">{t("desk.mention.newThread")}</span>
              <CommandShortcut>↵</CommandShortcut>
            </CommandItem>
            <CommandSeparator />
            <CommandGroup heading={t("desk.mention.liveSessions", { count: enteredRows.length })}>
              {enteredRows.map(session)}
            </CommandGroup>
          </>
        ) : (
          <>
            {bots.length ? (
              <CommandGroup className={GROUP} heading={t("botTalk.menu.group")} data-desk-mention-group="bots">
                {moreOf("bots")}
                {bots.map((one) => (
                  <CommandItem key={one.bot.id} value={`bot:${one.bot.id}`} disabled={one.dimmed !== null} onSelect={() => onBot?.(one)} className={cn(one.dimmed && "opacity-(--opacity-disabled)")} data-desk-mention-bot={one.bot.id} data-desk-mention-bot-dimmed={one.dimmed ? "true" : undefined}>
                    <BotFace bot={one.bot} size="line" />
                    <span className="min-w-0 shrink-0 truncate font-medium">{one.bot.name}</span>
                    <span className="min-w-0 flex-1 truncate text-right text-caption text-muted-foreground" data-desk-mention-bot-role={one.dimmed ?? "role"}>{mentionBotWords(one, t, i18n.language)}</span>
                  </CommandItem>
                ))}
              </CommandGroup>
            ) : null}
            {files.length ? (
              <CommandGroup className={GROUP} heading={browse?.heading ?? t("desk.mention.files")} data-desk-mention-group="files">
                {moreOf("files")}
                {files.map((file) => {
                  const folder = file.relative_path.endsWith("/");
                  const path = folder ? file.relative_path.slice(0, -1) : file.relative_path;
                  const parts = path.split("/");
                  return (
                    <CommandItem key={file.relative_path} value={`file:${file.relative_path}`} onSelect={() => onFile?.(file)} data-desk-mention-file={file.relative_path}>
                      <FileMark icon={folder ? folderIcon(path, false) : fileIcon(path)} />
                      <span className="min-w-0 shrink truncate">{parts.at(-1)}</span>
                      <span className="min-w-0 flex-1 truncate text-micro text-muted-foreground">{parts.slice(0, -1).join("/")}</span>
                      {folder ? <Kbd>⇥</Kbd> : null}
                    </CommandItem>
                  );
                })}
              </CommandGroup>
            ) : null}
            {tree.rows.length ? <CommandGroup className={GROUP} heading={t(searching ? "desk.mention.matched" : "desk.mention.sessions")} data-desk-mention-group="sessions">{moreOf("sessions")}{tree.rows.map(session)}</CommandGroup> : null}
            {tree.found.length ? <CommandGroup className={GROUP} heading={t("desk.mention.childSessions")} data-desk-mention-group="children">{tree.found.map(session)}</CommandGroup> : null}
            {tree.threads.length ? (
              <CommandGroup className={GROUP} heading={t("desk.mention.threads")} data-desk-mention-group="threads">
                {moreOf("threads")}
                {tree.threads.map((thread) => <MentionThreadItem key={thread.number} thread={thread} face={threadFace} value={`thread:${thread.number}`} onSelect={() => onThread?.(thread)} />)}
              </CommandGroup>
            ) : null}
            {bots.length + files.length + tree.rows.length + tree.found.length + tree.threads.length + tree.projects.length === 0 ? <p className="px-sm py-md text-caption text-muted-foreground" data-desk-mention-empty="true">{browse?.empty ?? t("desk.mention.none")}</p> : null}
            {tree.projects.length ? (
              <CommandGroup className={GROUP} heading={t("desk.mention.projects")} data-desk-mention-group="projects">
                {moreOf("projects")}
                {tree.projects.map((project) => (
                  <CommandItem key={project.id} value={`project:${project.id}`} onSelect={() => onProject(project)} data-desk-mention-project={project.id}>
                    <HouseIcon aria-hidden="true" className="size-(--size-icon-sm) text-mention-project" />
                    <span className="min-w-0 flex-1 truncate">{project.name}</span>
                    <span className="shrink-0 text-micro text-muted-foreground">{t("desk.mention.projectSessions", { count: project.sessions.length })}</span>
                    <Kbd>⇥</Kbd>
                  </CommandItem>
                ))}
              </CommandGroup>
            ) : null}
          </>
        )}
      </DeskMenuList>
    </Command>
  );
}

/**
 * One Hide Bot thread in an `@` list (PRD hide-bot-threads B19): its bot's face, its number, its title and its state's
 * word, in a bot box's `@` and in a pane's alike (mission-132). `face` is the bot every row wears, else each thread's
 * own bot's; `value` is the row's value in its `Command`.
 */
export function MentionThreadItem({ thread, face = null, value, onSelect }: { thread: MentionThread; face?: DeskBotFaceOf | null; value: string; onSelect: () => void }) {
  const { t } = useInterfaceTranslation();
  const own = useShellStore((s) => (face ? null : rowBotFace(thread, s.desk)));
  return (
    <CommandItem value={value} onSelect={onSelect} data-desk-mention-thread={thread.number}>
      <BotFace bot={face ?? own!} size="line" />
      <span className="shrink-0 font-mono text-micro text-muted-foreground">{thread.number}</span>
      <span className="min-w-0 flex-1 truncate">{thread.title}</span>
      <span className={cn("shrink-0 text-micro", THREAD_STATE[thread.state].tone)}>{threadStateWord(thread.state, null, t)}</span>
    </CommandItem>
  );
}
