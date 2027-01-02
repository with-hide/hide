// The bot settings at the room's right, the new bot's window and the delete
// that asks once (PRD Hide Bot 2 B4, B6, B8, B9, B28, B29; drawing ⑪;
// mission-132), opened from the room's `⚙`, a tile's menu, the sidebar's `+`
// and the settings themselves (`deskRoom.settings`, `ui.botCreate`,
// `ui.botDelete`). Each save is one `desk_thread_call`
// the core answers to this window alone; a refusal is said under the fields,
// which stay until the core takes it.

import { useEffect, useState } from "react";
import type { Actions } from "./actions";
import { stageDeskFiles } from "./attachments";
import { botPhoto, pickPicture } from "./botPhoto";
import { BotDeleteDialog, BotSettings } from "./components/desk/bot-settings";
import { botDraft, botEditOf, botOf, botsOf, type BotDraft, TALK_LIMIT_DEFAULT } from "./deskBots";
import { DEFAULT_BOT } from "./deskRoom";
import { comeToBot } from "./deskSides";
import { callDeskThreads } from "./deskThreadCall";
import { useInterfaceTranslation } from "./i18n/client";
import { catalogWorkspaces, localDeviceId } from "./snapshot";
import { useShellStore } from "./store";
import { resendKey, STAGE_LOST } from "./resendKey";
import { useUiStore } from "./ui";
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "./components/ui/dialog";
import type { BotSettingsOpen } from "./deskRoom";

const REFUSALS = new Set([
  "desk_bot_name_empty", "desk_bot_name_long", "desk_bots_full", "desk_bot_photo_size", "desk_bot_photo_type", "desk_bot_project_unknown",
  "desk_bot_words_long", "desk_bot_answer_style_long", "desk_bot_value_long", "desk_bot_unknown", "desk_bot_default", "desk_bots_unreadable", "desk_bots_large", "agent_not_offered",
  "desk_bot_talk_limit",
]);

const PROFILE_REFUSAL_WORDS = {
  gone: "desk.profileRefusedHint.gone",
  removing: "desk.profileRefusedHint.removing",
  signed_out: "desk.profileRefusedHint.signed_out",
  program: "desk.profileRefusedHint.program",
} as const;

/** The new bot's window and the delete that asks once, over whatever screen asked for them (`ui.botCreate`, `ui.botDelete`). */
export function BotWindows({ actions }: { actions: Actions }) {
  const deleting = useUiStore((s) => s.botDelete);
  const creating = useUiStore((s) => s.botCreate);
  return <>
    {creating ? <BotCreateWindow actions={actions} /> : null}
    <BotDeleteWindow id={deleting} />
  </>;
}

/**
 * The sidebar's `+` (mission-132): the bot settings in their create form, the same form the room's right draws, in a
 * window over the screen in front; Escape, a press outside and its ✕ let the draft go, and a bot the core made has its
 * room come forward.
 */
function BotCreateWindow({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const close = () => useUiStore.getState().setBotCreate(false);
  return (
    <Dialog open onOpenChange={(next) => { if (!next) close(); }}>
      {/* The name field takes the keyboard itself, as a new bot starts from its name. */}
      <DialogContent showCloseButton aria-describedby={undefined} data-bot-create="true" onOpenAutoFocus={(event) => event.preventDefault()}>
        <DialogHeader><DialogTitle>{t("deskBots.settings.createTitle")}</DialogTitle></DialogHeader>
        <BotSettingsPanel open={null} actions={actions} onClose={close} standing={() => useUiStore.getState().botCreate} />
      </DialogContent>
    </Dialog>
  );
}

/** The words a bot edit the core refused says, under the fields or wherever the edit was asked. */
export function useRefusalWords(): (code: string) => string {
  const { t } = useInterfaceTranslation();
  return (code) => {
    // A profile the bot cannot take says why, as its line in the agent menu does (mission-132).
    if (code.startsWith("profile_") && code.slice("profile_".length) in PROFILE_REFUSAL_WORDS) return t(PROFILE_REFUSAL_WORDS[code.slice("profile_".length) as keyof typeof PROFILE_REFUSAL_WORDS]);
    return REFUSALS.has(code) ? t(`deskBots.refused.${code}` as "deskBots.refused.other") : t("deskBots.refused.other");
  };
}

/**
 * The bot settings, a bot's at its room's right (drawing ⑪) or a new one's in its window (`open` null): the fields
 * changed here, kept while they stand, every other one read from the bot as it is now, and the save the core answers;
 * at the room's right `‹ 개요` lets the draft go
 * (Escape does not, operator decision 2026-12-04), and a save that the core took closes them and brings a new bot's room
 * forward. `standing` says whether they still stand where they opened, so a save answered after the operator moved on
 * moves nothing.
 */
export function BotSettingsPanel({ open, actions, onClose, standing, back }: { open: BotSettingsOpen | null; actions: Actions; onClose: () => void; standing: () => boolean; /** In a room, the panel's tab under the settings, which `‹` goes back to. */ back?: string }) {
  const desk = useShellStore((s) => s.desk);
  const rest = useShellStore((s) => s.rest);
  const bot = open ? (botsOf(desk).find((one) => one.id === open.id) ?? null) : null;
  const start = botOf(desk, "hide");
  // A new bot's fields start here; an edited bot keeps only what was changed here over the bot as the core has it now.
  const [changed, setChanged] = useState<Partial<BotDraft>>(() => open ? {} : botDraft(null, { agent: start?.agent ?? desk?.selection.agent ?? null, model: start?.model ?? null, effort: start?.effort ?? null, talkLimit: desk?.bot_talk ? TALK_LIMIT_DEFAULT : null, answerStyle: start?.answer_style === undefined ? null : "" }));
  const draft: BotDraft = { ...botDraft(bot, { agent: null, model: null, effort: null }), ...changed };
  const change = (part: Partial<BotDraft>) => setChanged((now) => ({ ...now, ...part }));
  const [picture, setPicture] = useState<{ name: string; bytes: Uint8Array } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // One key per bot this window makes (B52): a create sent again unchanged, after a lost answer or a staging hided
  // emptied, keeps it and makes no second bot; a draft changed since takes a new one.
  const [makeKey] = useState(resendKey);
  const words = useRefusalWords();
  // Only these settings close: a save answered after the operator moved on leaves where they went.
  const close = onClose;
  // The bot this window edits was deleted elsewhere: the window has nothing to edit.
  const gone = open !== null && bot === null;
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
      if (!standing()) return;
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
        change({ look: null, photo: { kind: "new", url: URL.createObjectURL(new Blob([new Uint8Array(made.bytes)], { type: "image/png" })) } });
      } catch (failure) {
        useShellStore.getState().noteDiagnostic(`desk bot photo: ${String(failure)}`);
        setError(words("desk_bot_photo_type"));
      }
    });
  };
  return (
    <BotSettings
      bot={bot}
      rename={open?.rename === true}
      draft={draft}
      agents={desk.agents}
      onLoadModels={(agent, profile) => actions.deskModels(agent, profile, bot?.id)}
      projects={projects}
      busy={busy}
      error={error}
      onDraft={change}
      onPhoto={choosePhoto}
      onSave={() => save()}
      onDelete={() => bot && useUiStore.getState().setBotDelete(bot.id)}
      // The room's right goes back to the tab under it; a window has its own ✕ and title.
      onBack={open ? close : undefined}
      back={back}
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
