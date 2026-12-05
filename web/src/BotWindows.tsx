// The bot settings at the room's right and the delete that asks once (PRD
// Hide Bot 2 B4, B6, B8, B9, B28, B29; drawing ⑪), opened from the room's
// `⚙`, the sidebar's bot section, a tile's menu and the settings themselves
// (`deskRoom.settings`, `ui.botDelete`). Each save is one `desk_thread_call`
// the core answers to this window alone; a refusal is said under the fields,
// which stay until the core takes it.

import { useEffect, useState } from "react";
import type { Actions } from "./actions";
import { stageDeskFiles } from "./attachments";
import { botPhoto, pickPicture } from "./botPhoto";
import { BotDeleteDialog, BotSettings } from "./components/desk/bot-settings";
import { botDraft, botEditOf, botOf, botsOf, type BotDraft } from "./deskBots";
import { DEFAULT_BOT } from "./deskRoom";
import { comeToBot } from "./deskSides";
import { callDeskThreads } from "./deskThreadCall";
import { useInterfaceTranslation } from "./i18n/client";
import { catalogWorkspaces, localDeviceId } from "./snapshot";
import { useShellStore } from "./store";
import { resendKey, STAGE_LOST } from "./resendKey";
import { useUiStore } from "./ui";
import type { BotSettingsOpen } from "./deskRoom";

const REFUSALS = new Set([
  "desk_bot_name_empty", "desk_bot_name_long", "desk_bots_full", "desk_bot_photo_size", "desk_bot_photo_type", "desk_bot_project_unknown",
  "desk_bot_words_long", "desk_bot_value_long", "desk_bot_unknown", "desk_bot_default", "desk_bots_unreadable", "desk_bots_large", "agent_not_offered",
]);

/** The delete that asks once, over whatever screen asked for it (`ui.botDelete`). */
export function BotWindows() {
  const deleting = useUiStore((s) => s.botDelete);
  return <BotDeleteWindow id={deleting} />;
}

function useRefusalWords(): (code: string) => string {
  const { t } = useInterfaceTranslation();
  return (code) => (REFUSALS.has(code) ? t(`deskBots.refused.${code}` as "deskBots.refused.other") : t("deskBots.refused.other"));
}

/**
 * The bot settings standing at the room's right (drawing ⑪): the draft this window edits, kept while they stand, and
 * the save the core answers; `‹ 개요` lets the draft go (Escape does not, operator decision 2026-12-04), and a save that the core took brings 개요 back, a
 * new bot's room forward.
 */
export function BotSettingsPanel({ open, actions }: { open: BotSettingsOpen; actions: Actions }) {
  const desk = useShellStore((s) => s.desk);
  const rest = useShellStore((s) => s.rest);
  const bot = open.kind === "edit" ? (botsOf(desk).find((one) => one.id === open.id) ?? null) : null;
  const start = botOf(desk, "hide");
  const [draft, setDraft] = useState<BotDraft>(() => botDraft(bot, { agent: start?.agent ?? desk?.selection.agent ?? null, model: start?.model ?? null, effort: start?.effort ?? null }));
  const [picture, setPicture] = useState<{ name: string; bytes: Uint8Array } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // One key per bot this window makes (B52): a create sent again unchanged, after a lost answer or a staging hided
  // emptied, keeps it and makes no second bot; a draft changed since takes a new one.
  const [makeKey] = useState(resendKey);
  const words = useRefusalWords();
  // Only these settings close: a save answered after the operator moved on leaves where they went.
  const close = () => actions.closeBotSettings(open);
  // The bot this window edits was deleted elsewhere: the window has nothing to edit.
  const gone = open.kind === "edit" && bot === null;
  useEffect(() => {
    if (gone) close();
  }, [gone]);
  useEffect(() => () => {
    if (draft.photo.kind === "new") URL.revokeObjectURL(draft.photo.url);
  }, [draft.photo]);
  if (!desk || gone) return null;
  const projects = catalogWorkspaces(rest).filter((workspace) => workspace.device_id === localDeviceId(rest)).map((workspace) => ({ id: workspace.id, name: workspace.label, path: workspace.path }));
  const save = (restaged = false) => {
    setError(null);
    let stage: string | null = null;
    if (draft.photo.kind === "new" && picture) {
      const staged = stageDeskFiles([picture]);
      if (staged === null) return setError(words("other"));
      if ("refused" in staged) return setError(words("desk_bot_photo_size"));
      stage = staged.stages[0] ?? null;
    }
    const edit = botEditOf(bot, draft, stage);
    setBusy(true);
    // A core before many bots takes no `intent`.
    const intent = desk.bots !== undefined ? makeKey.of(JSON.stringify({ draft, picture: picture?.name ?? null })) : null;
    const call = bot ? callDeskThreads({ bot_edit: { ...edit, id: bot.id } }) : callDeskThreads({ bot_create: intent === null ? edit : { ...edit, intent } });
    void call.then((answer) => {
      setBusy(false);
      // Hided let its staging go (a restart): the picture is staged again and goes with the same key, once.
      if (!answer.ok && answer.code === STAGE_LOST && stage !== null && !restaged) return save(true);
      if (!answer.ok) {
        useShellStore.getState().noteDiagnostic(`desk bot save: ${answer.code}`);
        return setError(words(answer.code));
      }
      makeKey.taken();
      // The answer moves the room only while these settings still stand: once the operator went to a thread, another
      // room or other settings, the made bot waits in the sidebar (review round 1, S3).
      if (useUiStore.getState().deskRoom.settings !== open) return;
      close();
      // A new bot's room comes forward, as the press that made it asked for it (B4, B7).
      if (!bot) actions.openDeskBot(answer.value.bot);
    });
  };
  const choosePhoto = () => {
    void pickPicture().then(async (file) => {
      if (!file) return;
      try {
        const made = await botPhoto(file);
        setPicture(made);
        setDraft((now) => ({ ...now, look: null, photo: { kind: "new", url: URL.createObjectURL(new Blob([new Uint8Array(made.bytes)], { type: "image/png" })) } }));
      } catch (failure) {
        useShellStore.getState().noteDiagnostic(`desk bot photo: ${String(failure)}`);
        setError(words("desk_bot_photo_type"));
      }
    });
  };
  return (
    <BotSettings
      bot={bot}
      rename={open.kind === "edit" && open.rename === true}
      draft={draft}
      agents={desk.agents}
      projects={projects}
      busy={busy}
      error={error}
      onDraft={setDraft}
      onPhoto={choosePhoto}
      onSave={() => save()}
      onDelete={() => bot && useUiStore.getState().setBotDelete(bot.id)}
      onBack={close}
      onAgentSettings={() => {
        close();
        actions.openSettings("agents");
      }}
    />
  );
}

function BotDeleteWindow({ id }: { id: string | null }) {
  const bot = useShellStore((s) => (id === null ? null : (botsOf(s.desk).find((one) => one.id === id) ?? null)));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const words = useRefusalWords();
  const close = () => {
    setError(null);
    useUiStore.getState().setBotDelete(null);
  };
  const confirm = () => {
    if (!bot) return;
    setBusy(true);
    setError(null);
    void callDeskThreads({ bot_delete: { id: bot.id } }).then((answer) => {
      setBusy(false);
      if (!answer.ok) {
        useShellStore.getState().noteDiagnostic(`desk bot delete: ${answer.code}`);
        return setError(words(answer.code));
      }
      const ui = useUiStore.getState();
      ui.setBotDelete(null);
      // Its room was in front, its settings maybe at the right: the default bot's room comes forward as it was left.
      if (ui.deskRoom.bot === bot.id) ui.setDeskRoom((room) => comeToBot(room, DEFAULT_BOT));
    });
  };
  return <BotDeleteDialog bot={bot} busy={busy} error={error} onConfirm={confirm} onClose={close} />;
}
