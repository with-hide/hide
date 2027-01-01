// The input of a session opened beside Desk (mission-106): what its `@`
// menu lists, what a pick writes into its plain box, which of its agent's
// model and effort its bar can change, and its project's files read for
// `@`. The thread panel draws; these decide. Desk's composer and a session's
// share the menus themselves (`components/desk/composer-menus.tsx`).

import type { TFunction } from "i18next";
import { type RefObject, useEffect, useLayoutEffect, useRef } from "react";
import { agentAdapter, agentShortName } from "./agentAdapters";
import { defaultEffort, defaultModelId, effortsTaken, modelLabel, type AgentKind, type ModelCatalog } from "./agentPicker";
import { referenceLands, referenceText, threadsLand } from "./agentReference";
import type { SessionBarSlot } from "./components/desk/desk-composer";
import type { MentionFile, MentionSession } from "./deskComposer";
import type { DeskChoice, DeskMentions, SessionThreadSection, SnapshotRest } from "./snapshot";
import { type FileIndexResult, useShellStore } from "./store";
import { shownValue } from "./threadChoice";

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
    threads: threadsLand(rest, paneId) ? section.threads : [],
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
  const agent = agentShortName(kind);
  const can = agentSwitch(kind);
  const listed = catalog?.state === "ready" ? catalog.models : [];
  const runs = catalog?.state === "ready" ? catalog.runs : undefined;
  const model = shownValue(choice.model, listed.map((id) => ({ id, runs: runs?.[id] })), (id) => modelLabel(catalog, id), defaultModelId(catalog));
  // A model the session does not name is not taken for the default one, so its effort's default is not known either.
  const effort = shownValue(choice.effort, [], (id) => id, model.value === null ? null : defaultEffort({ kind: kind as AgentKind, model: model.value }, catalog));
  const missing = can?.model ? listMissing(catalog, signedOut) : null;
  const models: DeskChoice[] = missing ? [] : [...listed, ...(model.value && !listed.includes(model.value) ? [model.value] : [])].map((id) => ({ id, label: modelLabel(catalog, id) }));
  // A model the session does not name is not taken for the default one.
  const efforts = model.value === null ? (can?.efforts ?? []) : effortsTaken(can?.efforts ?? [], catalog, model.value);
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
      fixed: !can?.efforts.length ? t("desk.bar.effortFixed", { agent }) : efforts.length === 0 ? t("desk.bar.effortNone", { model: modelLabel(catalog, model.value ?? "") }) : can?.effort?.includes("{model}") && !choice.model ? t("desk.bar.effortNeedsModel", { agent }) : null,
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
  const answer = useMentionAnswer(place, query);
  useRequestMentionIndex(requestFileIndex, place, query, answer);
  return answer ? answer.files.slice(0, MENTION_FILES).map((file) => ({ relative_path: file.relative_path })) : NO_FILES;
}

type MentionPlace = { device: string; root: string } | null;

/** A concurrent file filter or palette never sees Start's folders, even for the same query. */
export function useMentionAnswer(place: MentionPlace, query: string | null, browse = false) {
  return useShellStore((s) => {
    const answer = browse ? s.browseIndex : s.fileIndex;
    return place && answer?.device_id === place.device && answer.root_path === place.root && answer.query === query ? answer : null;
  });
}

export function useRequestMentionIndex(requestFileIndex: (root: string, query: string, device: string, browse?: boolean) => void, place: MentionPlace, query: string | null, answer: FileIndexResult | null, browse = false) {
  const ask = useRef(requestFileIndex);
  ask.current = browse ? (root, query, device) => requestFileIndex(root, query, device, true) : requestFileIndex;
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
}

/** Restore the caret after React writes the new text. Refocusing scrolls a long draft to the pick. */
export function useComposerWrite(box: RefObject<HTMLTextAreaElement | null>, text: string, caret: number, setText: (value: string, caret: number, picked?: number) => void, setCaret: (caret: number) => void) {
  const placed = useRef<number | null>(null);
  useLayoutEffect(() => {
    const at = placed.current;
    if (at === null) return;
    placed.current = null;
    box.current?.blur();
    box.current?.setSelectionRange(at, at);
    box.current?.focus();
  }, [box, text, caret]);
  return (next: { text: string; caret: number }, picked?: number) => {
    placed.current = next.caret;
    setText(next.text, next.caret, picked);
    setCaret(next.caret);
  };
}

const NO_FILES: readonly MentionFile[] = [];
