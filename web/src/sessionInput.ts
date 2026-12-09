// The input of a session opened beside Desk (mission-106): what its `@`
// menu lists, what a pick writes into its plain box, which of its agent's
// model and effort its bar can change, and its project's files read for
// `@`. The thread panel draws; these decide. Desk's composer and a session's
// share the menus themselves (`components/desk/composer-menus.tsx`).

import type { TFunction } from "i18next";
import { useEffect, useRef } from "react";
import { agentAdapter } from "./agentAdapters";
import { modelLabel, type ModelCatalog } from "./agentPicker";
import { referenceLands, referenceText, threadsLand } from "./agentReference";
import type { SessionBarSlot } from "./components/desk/desk-composer";
import type { MentionFile, MentionSession } from "./deskComposer";
import type { DeskChoice, DeskMentions, SessionThreadSection, SnapshotRest, ThreadChoiceValue } from "./snapshot";
import { useShellStore } from "./store";

/** The most of the project's files the `@` menu lists above the sessions. */
export const MENTION_FILES = 5;

/**
 * The sessions a session's `@` can name: Desk's list without the session
 * itself and without a session whose pane its agent could not address (a
 * device's pane named from another device's, `referenceLands`). A child
 * whose parent is left out stands at the top of the tree.
 */
export function sessionMentions(section: DeskMentions | null, rest: SnapshotRest | null, paneId: string | null): DeskMentions | null {
  if (!section || !paneId) return section;
  const kept = section.sessions.filter((session) => session.id !== paneId && referenceLands(rest, session.id, paneId));
  const ids = new Set(kept.map((session) => session.id));
  return {
    sessions: kept.map((session) => (session.parent !== null && !ids.has(session.parent) ? { ...session, parent: null } : session)),
    projects: section.projects,
    // This machine's Hide Bot threads, in a pane of this machine alone (`threadsLand`, mission-132).
    ...(section.threads && threadsLand(rest, paneId) ? { threads: section.threads } : {}),
  };
}

/** How a session's box names a picked session: its reference, as a sidebar row dropped on a terminal types it. */
export function sessionWords(session: Pick<MentionSession, "id" | "name">): string {
  return referenceText(session.name, session.id);
}

/** The command a switch line starts with (`/model`), which the bar's hint names. */
export function switchCommand(line: string | null | undefined): string | null {
  return line?.split(" ")[0] ?? null;
}

/**
 * What a session's agent changes in a running session (`switch` of its
 * adapter, from `[switch]` of its definition): none for an agent Hide has
 * no definition of.
 */
export function agentSwitch(kind: string | null) {
  return (kind ? agentAdapter(kind)?.switch : null) ?? null;
}

/**
 * The listed model `model` names: itself, or the listed model a session
 * started with records as `model` (`runs`: Claude Code's `opus` runs as
 * `claude-opus-5-5`), else `model` as written.
 */
function listedModel(catalog: ModelCatalog | null, model: string): string {
  if (catalog?.state !== "ready" || catalog.models.includes(model)) return model;
  return catalog.models.find((id) => catalog.runs?.[id] === model) ?? model;
}

/**
 * What a slot shows of one field of the session's choice, by where it came
 * from, the same rule for every agent and both slots: a value picked in Hide
 * is the session's (`Sonnet 5.5`); one a reply ran with is the default's,
 * shown beside it (`기본 · Opus 5.5`) and marked `기본` in the menu
 * (`byDefault`); one only recorded, or none, is the default alone, so no
 * name a reply has not shown is put on the bar (with-hide/hide#3823).
 */
function shownValue(choice: ThreadChoiceValue | undefined, listed: (value: string) => string, label: (id: string) => string, t: TFunction<"translation">): Pick<SessionBarSlot, "value" | "label" | "byDefault"> {
  if (!choice || choice.from === "recorded") return { value: null, label: null, byDefault: null };
  const id = listed(choice.value);
  if (choice.from === "picked") return { value: id, label: label(id), byDefault: null };
  return { value: id, label: t("desk.bar.defaultIs", { value: label(id) }), byDefault: id };
}

/**
 * Why the model menu has no list to offer (`SessionBarSlot.missing`): the
 * agent's list is still being read, it could not be read because the agent
 * is signed out (`signedOut`, Hide AI's one read of its sign-in), or it could
 * not be read for another reason, which the log keeps.
 */
function listMissing(catalog: ModelCatalog | null, signedOut: boolean): SessionBarSlot["missing"] {
  if (catalog?.state === "ready") return null;
  if (catalog?.state === "loading") return "loading";
  return signedOut ? "signed_out" : "unavailable";
}

/**
 * The model and effort slots of a session's bar: the value the session runs
 * with, the choices a change can make (the agent's own model list, as the
 * start surfaces read it, and the efforts its line takes), why the model menu
 * has no list while there is none, and, for a slot the agent changes only in
 * a menu of its own, why it cannot change here.
 */
export function sessionBarSlots(kind: string, choice: SessionThreadSection["choice"], catalog: ModelCatalog | null, signedOut: boolean, t: TFunction<"translation">): { model: SessionBarSlot; effort: SessionBarSlot } {
  const agent = agentAdapter(kind)?.picker_label ?? kind;
  const can = agentSwitch(kind);
  const model = shownValue(choice.model, (value) => listedModel(catalog, value), (id) => modelLabel(catalog, id), t);
  const effort = shownValue(choice.effort, (value) => value, (id) => id, t);
  const missing = can?.model ? listMissing(catalog, signedOut) : null;
  const listed = catalog?.state === "ready" ? catalog.models : [];
  const models: DeskChoice[] = missing ? [] : [...listed, ...(model.value && !listed.includes(model.value) ? [model.value] : [])].map((id) => ({ id, label: modelLabel(catalog, id) }));
  const efforts = can?.efforts ?? [];
  return {
    model: {
      ...model,
      choices: models,
      missing,
      fixed: can?.model ? null : t("desk.bar.modelFixed", { agent }),
    },
    effort: {
      ...effort,
      choices: efforts.map((id) => ({ id, label: id })),
      missing: null,
      // The core makes a line that names the model from any model the session names, proven or not.
      fixed: efforts.length === 0 ? t("desk.bar.effortFixed", { agent }) : can?.effort?.includes("{model}") && !choice.model ? t("desk.bar.effortNeedsModel", { agent }) : null,
    },
  };
}

/**
 * The files of the checkout `place` names that match `query`, while the
 * `@` menu is open (`query` not null): hided's index of the checkout, which
 * ⌘P reads too, asked once the typing rests and again while it is still
 * walking, at most `MENTION_FILES`.
 */
export function useMentionFiles(requestFileIndex: (root: string, query: string, device: string) => void, place: { device: string; root: string } | null, query: string | null): readonly MentionFile[] {
  const answer = useShellStore((s) => (place && query !== null && s.fileIndex && s.fileIndex.device_id === place.device && s.fileIndex.root_path === place.root && s.fileIndex.query === query ? s.fileIndex : null));
  const ask = useRef(requestFileIndex);
  ask.current = requestFileIndex;
  const device = place?.device ?? null;
  const root = place?.root ?? null;
  useEffect(() => {
    if (device === null || root === null || query === null) return undefined;
    // One request once the typing rests, as ⌘P's palette asks.
    const timer = window.setTimeout(() => ask.current(root, query, device), 120);
    return () => window.clearTimeout(timer);
  }, [device, root, query]);
  const indexing = answer?.indexing ?? false;
  useEffect(() => {
    if (device === null || root === null || query === null || !indexing) return undefined;
    const poll = window.setTimeout(() => ask.current(root, query, device), 250);
    return () => window.clearTimeout(poll);
  }, [device, root, query, indexing, answer]);
  return answer ? answer.files.slice(0, MENTION_FILES).map((file) => ({ relative_path: file.relative_path })) : NO_FILES;
}

const NO_FILES: readonly MentionFile[] = [];
