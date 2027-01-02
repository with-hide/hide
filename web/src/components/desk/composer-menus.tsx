import { rowBot } from "../../deskBots";
import type { DeskBotFaceOf } from "../bot-mark";
import { useCallback, useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { mentionBots, type MentionBot, type MentionPlace } from "../../botTalk";
import type { DraftMention } from "../../deskBoxes";
import { useShellStore } from "../../store";
import { chipTitle, commandAt, commandRows, mentionAt, mentionGroup, mentionTree, type MentionFile, type MentionMore, type MentionProject, type MentionSession, type MentionThread } from "../../deskComposer";
import { composingKey } from "../../keys";
import type { DeskCommand, DeskCommandsUnread, DeskMentions } from "../../snapshot";
import { DeskCommandMenu, type DeskCommandPanel } from "./desk-command-menu";
import { DeskMentionMenu } from "./desk-mention-menu";
import type { DeskMenuIds } from "./desk-menu";

/** A group of the `@` menu, in the order it lists them. */
export type MentionGroup = "bots" | "files" | "sessions" | "threads" | "projects";

/**
 * Where the `@` menu stands: the `@` Esc closed, the project ⇥ entered, the highlighted row, the operator's folds and
 * the groups whose `모두 보기` was pressed.
 */
type MenuPlace = { dismissed: number | null; entered: string | null; active: string; folds: Record<string, boolean>; more: readonly MentionGroup[] };

const NO_PLACE: MenuPlace = { dismissed: null, entered: null, active: "", folds: {}, more: [] };
const NO_COMMANDS: readonly DeskCommand[] = [];
const NO_MENTIONS: DeskMentions = { sessions: [], projects: [], threads: [] };

/** What one composer's `/` and `@` menus read, and what a pick writes into its box. */
export type ComposerMenuSource = {
  text: string;
  caret: number;
  /**
   * The `/` menu: the agent's name and its list, null before the agent ever sent one, with why (`unread`, the
   * core's; none for an agent Desk does not speak with); `opening` while Desk's session with it opens and the list
   * is on its way. None for a box with no agent.
   */
  commands: { agent: string; list: readonly DeskCommand[] | null; unread?: DeskCommandsUnread | null; opening?: boolean } | null;
  /** Called once each time the `/` menu opens, so the core can check whether the agent's list moved. */
  onCommandsOpen?: () => void;
  mentions: DeskMentions | null;
  /** Desk's `@` lists the projects and enters one with ⇥; a session's lists its project's files instead. */
  projects: boolean;
  /**
   * Hide Bot's two boxes list the threads of their bot too, whose face they wear (PRD hide-bot-threads D-14, B19; Hide
   * Bot 2 B15, D-18); a session's box lists every bot's its mentions hold (`all`), each in its own bot's face, whose
   * pick it types as the thread's reference (`sessionMentions` keeps them for a pane of this machine, mission-132).
   */
  threads?: (DeskBotFaceOf & { id: string }) | "all" | null;
  /**
   * Where a Hide Bot box writes, whose `@` lists the other bots first (PRD bot-to-bot-talk 3): a room's, or a thread's;
   * none for a box that takes no bot (a session's, a new thread's).
   */
  bots?: MentionPlace | null;
  /** The bots the words name already, by id: with them a thread may hold all it takes. */
  named?: readonly string[];
  /** The thread the box writes in, which its `@` does not offer as a thread to name. */
  ownThread?: number | null;
  /** The files of the session's project that match what follows `@`, listed above the sessions. */
  files?: readonly MentionFile[];
  /** A file-only picker can enter a folder and keep editing its path. */
  browse?: { at: ReturnType<typeof mentionAt>; heading: string; empty: string; enter: (file: MentionFile) => void };
  onCommand: (at: { query: string }, command: DeskCommand) => void;
  onMention: (at: { start: number; query: string }, mention: DraftMention) => void;
  onFile?: (at: { start: number; query: string }, file: MentionFile) => void;
};

/** One composer's menus: the panel to draw over the box, whether it is open, and the keys it takes before the box. */
export type ComposerMenus = {
  menu: ReactNode;
  menuOpen: boolean;
  /** The open menu's list and highlighted row, by their ids, which the box points at (review round 1, C5). */
  menuIds: DeskMenuIds | null;
  /** The open menu holds nothing to choose, so ↵ sends. */
  menuEmpty: boolean;
  onKeyDown: (event: KeyboardEvent<HTMLElement>) => void;
  onMenuOpenChange: (open: boolean) => void;
};

/**
 * The `/` and `@` menus of a composer (PRD Desk 1차 B18, B48; feedback 1
 * frame P 가), the same for Desk's box and a session's (mission-106): `/`
 * at the start of the words lists the agent's own commands, `@` the
 * sessions as a tree, with Desk's projects or the session's project's files.
 * ↑ ↓ move, ↵ picks, → and ← fold a parent, ⇥ enters a project, Esc closes;
 * a pick goes to the caller, which writes it into its box its own way.
 */
export function useComposerMenus(source: ComposerMenuSource): ComposerMenus {
  const { text, caret, commands, mentions, files = [] } = source;
  const [menu, setMenu] = useState<MenuPlace>(NO_PLACE);
  // The `/` menu's highlighted row, and whether Esc closed it for the `/` word the box starts with now.
  const [commandMenu, setCommandMenu] = useState<{ active: string; dismissed: boolean }>({ active: "", dismissed: false });
  const [menuIds, setMenuIds] = useState<DeskMenuIds | null>(null);
  const shareIds = useCallback((next: DeskMenuIds | null) => setMenuIds((now) => (now?.list === next?.list && now?.option === next?.option ? now : next)), []);

  // The `@` menu: open while the caret ends an `@` word Esc did not close; when nothing matches it says so in one row.
  const at = source.browse ? source.browse.at : mentionAt(text, caret);
  const entered = source.projects && menu.entered !== null ? mentions?.projects.find((project) => project.id === menu.entered) ?? null : null;
  // A box that lists bots opens its menu before the core's mention list came, with the bots alone.
  const found = at && (mentions || source.bots || source.browse) ? mentionTree(mentions ?? NO_MENTIONS, at.query, menu.folds) : null;
  const listed = source.threads ?? null;
  // A bot's lasting conversation is no thread to name, nor the thread the box writes in.
  const lasting = useShellStore((s) => s.deskThreads?.bots);
  const named = (thread: MentionThread) => thread.number !== source.ownThread && !lasting?.some((one) => one.conversation?.number === thread.number);
  const tree = found ? { ...found, projects: source.projects ? found.projects : [], threads: (listed === "all" ? found.threads : listed ? found.threads.filter((thread) => rowBot(thread) === listed.id) : []).filter(named) } : found;
  const shownFiles = at && !source.projects ? files : [];
  const desk = useShellStore((s) => (source.bots ? s.desk : null));
  const held = useShellStore((s) => (source.bots ? s.deskThreads : null));
  const shownBots: MentionBot[] = at && source.bots ? mentionBots(desk, source.bots, at.query, held ? [...held.live_rows, ...held.rows] : [], source.named) : [];
  const enteredSessions = entered && mentions ? mentions.sessions.filter((session) => entered.sessions.includes(session.id)) : [];
  // With nothing after `@`, each group shows its first rows and its title's `n개 모두 보기`, which opens it in place, so
  // every group stands on first open; a search lists every match.
  const searching = at !== null && at.query !== "";
  const cap = <T,>(group: MentionGroup, rows: readonly T[], counts?: (row: T) => boolean) => mentionGroup(rows, { whole: searching, open: menu.more.includes(group), counts });
  const botRows = cap("bots", shownBots);
  const fileRows = source.browse ? { rows: shownFiles, more: 0 as const } : cap("files", shownFiles);
  const sessionRows = cap("sessions", tree?.rows ?? [], (row) => row.depth === 0);
  const threadRows = cap("threads", tree?.threads ?? []);
  const projectRows = cap("projects", tree?.projects ?? []);
  const shownTree = tree ? { ...tree, rows: [...sessionRows.rows], threads: [...threadRows.rows], projects: [...projectRows.rows] } : null;
  const more: Record<MentionGroup, MentionMore> = { bots: botRows.more, files: fileRows.more, sessions: sessionRows.more, threads: threadRows.more, projects: projectRows.more };
  // The keys go down the panel as it reads: a group's `모두 보기` on its title, then its rows.
  const moreValue = (group: MentionGroup) => (more[group] !== 0 ? [`more:${group}`] : []);
  const values = entered
    ? [`new:${entered.id}`, ...enteredSessions.map((session) => `session:${session.id}`)]
    : shownTree
      ? [
        // A dimmed bot takes the highlight and is not picked (PRD 3), so ↵ on the bot a person typed never picks another row.
        ...moreValue("bots"), ...botRows.rows.map((one) => `bot:${one.bot.id}`),
        ...moreValue("files"), ...fileRows.rows.map((file) => `file:${file.relative_path}`),
        ...moreValue("sessions"), ...[...shownTree.rows, ...shownTree.found].map((row) => `session:${row.session.id}`),
        ...moreValue("threads"), ...shownTree.threads.map((thread) => `thread:${thread.number}`),
        ...moreValue("projects"), ...shownTree.projects.map((project) => `project:${project.id}`),
      ]
      : [];

  // The `/` menu: open while the box starts with a `/` word the caret is in. It lists the agent's commands that match;
  // with none matching it says so, and before the agent ever sent a list it says that Hide is reading it or why it
  // has none. An agent whose session sent an empty list has no menu; ↵ sends when it lists nothing.
  const slash = commandAt(text, caret);
  const list = commands?.list ?? null;
  const commandHits = slash && list ? commandRows(list, slash.query) : NO_COMMANDS;
  const unread = commands?.unread ?? null;
  const commandPanel: DeskCommandPanel | null = !slash || !commands ? null
    : list === null ? (unread === "reading" || commands.opening ? { kind: "waiting" } : unread ? { kind: "unread", why: unread } : { kind: "unknown" })
    : list.length === 0 ? null
    : commandHits.length > 0 ? { kind: "rows", commands: commandHits }
    : { kind: "none" };
  const commandOpen = commandPanel !== null && !commandMenu.dismissed;
  const commandActive = commandHits.some((command) => command.name === commandMenu.active) ? commandMenu.active : (commandHits[0]?.name ?? "");
  const inSlash = slash !== null;
  useEffect(() => {
    if (!inSlash && commandMenu.dismissed) setCommandMenu({ active: "", dismissed: false });
  }, [inSlash, commandMenu.dismissed]);
  // An `@` Esc closed is forgotten once its word is gone, so the next `@` typed in the same place opens the menu again.
  const atStart = at?.start ?? null;
  useEffect(() => {
    if (atStart === null && menu.dismissed !== null) setMenu((now) => ({ ...now, dismissed: null }));
  }, [atStart, menu.dismissed]);
  // Once per opening of the `/` word, never per key typed after it.
  const hasCommands = commands !== null;
  const onCommandsOpen = useRef(source.onCommandsOpen);
  onCommandsOpen.current = source.onCommandsOpen;
  useEffect(() => {
    if (inSlash && hasCommands) onCommandsOpen.current?.();
  }, [inSlash, hasCommands]);
  const menuOpen = commandOpen || (at !== null && menu.dismissed !== at.start && (values.length > 0 || tree !== null || botRows.rows.length > 0));
  const menuEmpty = commandOpen ? commandHits.length === 0 : menuOpen && values.length === 0;
  // The menu opens on its first row, never on a group's `모두 보기`, nor, before anything is typed after `@`, on a dimmed bot.
  const opensOn = (value: string) => !value.startsWith("more:") && (searching || !botRows.rows.some((one) => one.dimmed && value === `bot:${one.bot.id}`));
  const active = values.includes(menu.active) ? menu.active : (values.find(opensOn) ?? values[0] ?? "");

  const pickCommandRow = (name: string) => {
    const command = commandHits.find((one) => one.name === name);
    if (!slash || !command) return;
    setCommandMenu({ active: "", dismissed: true });
    source.onCommand(slash, command);
  };
  const pick = (mention: DraftMention) => {
    if (!at) return;
    setMenu(NO_PLACE);
    source.onMention(at, mention);
  };
  const pickSession = (session: MentionSession) => pick({ kind: "session", id: session.id, name: session.name, mark: session.mark, agent_kind: session.agent_kind });
  const pickProject = (project: MentionProject) => pick({ kind: "project", id: project.id, name: project.name });
  // A thread's chip name is its title without brackets or line breaks, so the `@thread(<n> <title>)` token holds (D-14, B20).
  const pickThread = (thread: MentionThread) => pick({ kind: "thread", id: String(thread.number), name: chipTitle(thread.title) });
  const pickBot = (one: MentionBot) => (one.dimmed ? undefined : pick({ kind: "bot", id: one.bot.id, name: one.bot.name }));
  const pickFile = (file: MentionFile) => {
    if (!at) return;
    setMenu(NO_PLACE);
    source.onFile?.(at, file);
  };
  // `n개 모두 보기` opens its group in place, with the first row it brought in highlighted; `접기` folds it again and
  // stays highlighted.
  const openGroup = (group: MentionGroup) => {
    if (menu.more.includes(group)) return setMenu({ ...menu, more: menu.more.filter((one) => one !== group), active: `more:${group}` });
    const next = group === "bots" ? shownBots.slice(botRows.rows.length).filter((one) => !one.dimmed).map((one) => `bot:${one.bot.id}`)
      : group === "files" ? shownFiles.slice(fileRows.rows.length).map((file) => `file:${file.relative_path}`)
      : group === "sessions" ? (tree?.rows ?? []).slice(sessionRows.rows.length).map((row) => `session:${row.session.id}`)
      : group === "threads" ? (tree?.threads ?? []).slice(threadRows.rows.length).map((thread) => `thread:${thread.number}`)
      : (tree?.projects ?? []).slice(projectRows.rows.length).map((project) => `project:${project.id}`);
    setMenu({ ...menu, more: [...menu.more, group], active: next[0] ?? `more:${group}` });
  };
  const choose = (value: string) => {
    const [kind, ...rest] = value.split(":");
    const id = rest.join(":");
    if (kind === "more") {
      openGroup(id as MentionGroup);
    } else if (kind === "bot") {
      const one = shownBots.find((row) => row.bot.id === id);
      if (one) pickBot(one);
    } else if (kind === "session") {
      const session = mentions?.sessions.find((one) => one.id === id);
      if (session) pickSession(session);
    } else if (kind === "thread") {
      const thread = tree?.threads.find((one) => String(one.number) === id);
      if (thread) pickThread(thread);
    } else if (kind === "file") {
      const file = shownFiles.find((one) => one.relative_path === id);
      if (file) pickFile(file);
    } else {
      const project = mentions?.projects.find((one) => one.id === id);
      if (project) pickProject(project);
    }
  };
  const fold = (session: MentionSession, open: boolean) => setMenu({ ...menu, active: `session:${session.id}`, folds: { ...menu.folds, [session.id]: open } });

  // The `/` menu's keys: ↑ ↓ move, ↵ writes the command into the box, Esc closes it.
  const onCommandKey = (event: KeyboardEvent<HTMLElement>) => {
    const key = event.key;
    // With no rows the panel's only key is Esc; ↵ sends the words.
    if (commandHits.length === 0 && key !== "Escape") return;
    if (key === "ArrowDown" || key === "ArrowUp") {
      event.preventDefault();
      const names = commandHits.map((command) => command.name);
      const index = names.indexOf(commandActive);
      setCommandMenu({ ...commandMenu, active: names[(index + (key === "ArrowDown" ? 1 : names.length - 1)) % names.length]! });
    } else if ((key === "Enter" && !event.shiftKey) || (key === "Tab" && !event.shiftKey)) {
      event.preventDefault();
      pickCommandRow(commandActive);
    } else if (key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      setCommandMenu({ ...commandMenu, dismissed: true });
    }
  };

  // The `@` menu's keys; the composer sends on ↵ when the menu is closed.
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (composingKey(event) || !menuOpen) return;
    if (commandOpen) return onCommandKey(event);
    const key = event.key;
    // With nothing to choose the menu has no keys of its own but Esc, which closes it; ↵ sends the words.
    if (menuEmpty) {
      if (key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        setMenu({ ...menu, dismissed: at!.start });
      }
      return;
    }
    const row = tree?.rows.find((one) => `session:${one.session.id}` === active);
    if (key === "ArrowDown" || key === "ArrowUp") {
      event.preventDefault();
      const index = values.indexOf(active);
      const next = (index + (key === "ArrowDown" ? 1 : values.length - 1)) % values.length;
      setMenu({ ...menu, active: values[next]! });
    } else if (key === "ArrowRight" && row && row.children > 0 && !row.open) {
      // → opens a folded parent and ← folds it again, as the sidebar's tree does (D-84).
      event.preventDefault();
      fold(row.session, true);
    } else if (key === "ArrowLeft" && row && (row.open || row.session.parent !== null)) {
      event.preventDefault();
      if (row.open) fold(row.session, false);
      else setMenu({ ...menu, active: `session:${row.session.parent}` });
    } else if (key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      choose(active);
    } else if (key === "Tab" && !event.shiftKey && source.browse && active.startsWith("file:") && active.endsWith("/")) {
      event.preventDefault();
      const folder = shownFiles.find((file) => `file:${file.relative_path}` === active);
      if (folder) {
        setMenu(NO_PLACE);
        source.browse.enter(folder);
      }
    } else if (key === "Tab" && !event.shiftKey && active.startsWith("project:")) {
      event.preventDefault();
      const id = active.slice("project:".length);
      setMenu({ ...menu, entered: id, active: `new:${id}` });
    } else if ((key === "Tab" && event.shiftKey) || key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      setMenu(menu.entered !== null ? { ...menu, entered: null, active: "" } : { ...menu, dismissed: at!.start });
    }
  };

  const panel = commandOpen && commandPanel ? (
    <DeskCommandMenu
      agent={commands?.agent ?? ""}
      panel={commandPanel}
      query={slash?.query ?? ""}
      active={commandActive}
      onActive={(name) => setCommandMenu({ ...commandMenu, active: name })}
      onPick={(command) => pickCommandRow(command.name)}
      onIds={shareIds}
    />
  ) : menuOpen && at && shownTree ? (
    <DeskMentionMenu
      tree={shownTree}
      bots={botRows.rows}
      onBot={pickBot}
      threadFace={source.threads === "all" ? null : (source.threads ?? null)}
      files={fileRows.rows}
      browse={source.browse}
      more={more}
      onMore={openGroup}
      searching={searching}
      entered={entered ? { project: entered, sessions: enteredSessions } : null}
      active={active}
      onActive={(value) => setMenu({ ...menu, active: value })}
      onSession={pickSession}
      onProject={pickProject}
      onThread={pickThread}
      onFile={pickFile}
      onFold={fold}
      onBack={() => setMenu({ ...menu, entered: null, active: "" })}
      onIds={shareIds}
    />
  ) : null;

  return {
    menu: panel,
    menuOpen,
    menuIds: panel ? menuIds : null,
    menuEmpty,
    onKeyDown,
    onMenuOpenChange: (open) => {
      if (open) return;
      if (commandOpen) setCommandMenu({ ...commandMenu, dismissed: true });
      else if (at) setMenu({ ...menu, dismissed: at.start });
    },
  };
}
