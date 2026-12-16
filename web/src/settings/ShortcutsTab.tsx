import { ChevronRightIcon, RotateCcwIcon, XIcon } from "lucide-react";
import { useState } from "react";
import type { Actions } from "../actions";
import { useAskHotkey } from "../askHotkey";
import { Button } from "../components/ui/button";
import { RowButton } from "../components/ui/row-button";
import { Kbd } from "../components/ui/kbd";
import { Hint } from "../components/ui/tooltip";
import { Disclosure, Group, Note, Row, Status } from "../components/settings-rows";
import { commandTitle } from "../commandTitle";
import { keySystem, type HostKind } from "../host";
import { useInterfaceTranslation } from "../i18n/client";
import {
  AREA_COMMANDS,
  EDITABLE_PANE_COMMANDS,
  bindingProblem,
  chordEquals,
  defaultChord,
  displayChord,
  familyModifiers,
  hostChord,
  modifierLabel,
  numberedCommand,
  serializeStoredChord,
  sheetRows,
  storedKey,
  type Chord,
  type CommandId,
  type KeySystem,
} from "../shortcuts";
import { chordRefusalText, sheetRowTitle, useScreenShortcuts, type ChordRefusal, type ScreenShortcuts } from "../shortcutLabels";
import { ChordButton } from "./ChordButton";
import { ownMachineName } from "../screenMachine";
import { useUiStore } from "../ui";
import { coreErrorText } from "../coreError";
import { useRefusalSince } from "../errorSince";

export function ShortcutsTab({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  // Each host edits its own set: the desktop app the macOS set, the browser
  // its own (user decision 2026-09-26). Another computer's screen runs the
  // set of the window showing it, which is edited in that window, so it lists
  // that set and edits nothing here (`screenShortcuts`).
  const system = keySystem();
  const { host, registry, diagnostic, stored, follows } = useScreenShortcuts();
  const [sentAt, setSentAt] = useState<number | null>(null);
  const [sent, setSent] = useState<Record<string, string> | null>(null);
  const saveError = useRefusalSince(sentAt, ["ui_state."]);
  const saving = sent !== null && JSON.stringify(sent) !== JSON.stringify(stored ?? {}) && saveError === null;
  const apply = (bindings: Record<string, string>) => {
    setSent(bindings);
    setSentAt(Date.now());
    actions.setPaneShortcuts(host, bindings);
  };
  const current = (): Record<string, string> => Object.fromEntries(Object.entries(diagnostic && !diagnostic.includes("retired and was ignored") ? {} : stored ?? {}).filter(([key]) => !["project_home", "toggle_sidebar_view"].includes(key)));
  const rowsFor = (ids: readonly CommandId[]) =>
    ids.map((id) => follows ? <FollowedRow key={id} id={id} host={host} system={system} registry={registry} /> : (
      <ShortcutRow
        key={id}
        id={id}
        host={host}
        system={system}
        registry={registry}
        overridden={!diagnostic && stored?.[storedKey(id, host)] !== undefined}
        onApply={(chord) => {
          const next = current();
          const fallback = defaultChord(id, host, system);
          const text = serializeStoredChord(chord, host, system);
          if ((fallback && chordEquals(fallback, chord)) || text === null) delete next[storedKey(id, host)];
          else next[storedKey(id, host)] = text;
          apply(next);
        }}
        onClear={() => {
          const next = current();
          next[storedKey(id, host)] = "none";
          apply(next);
        }}
        onReset={() => {
          const next = current();
          delete next[storedKey(id, host)];
          apply(next);
        }}
      />
    ));
  // The eight area commands have no chord until the operator sets one, so
  // they fold into one line that says how many still have none (design 8, 9).
  const areaUnset = AREA_COMMANDS.filter((id) => {
    const command = registry.find((row) => row.id === id);
    return !command || hostChord(command, host) === null;
  }).length;
  return (
    <>
      {follows ? (
        <div className="mb-lg">
          <Note data-shortcut-follows="true">{t("settings.shortcuts.followsWindow", { machine: ownMachineName(null, t) })}</Note>
        </div>
      ) : null}
      <Group title={t("settings.shortcuts.paneAndNavigation")}>
        {rowsFor(EDITABLE_PANE_COMMANDS.filter((id) => !(AREA_COMMANDS as readonly CommandId[]).includes(id)))}
        <Disclosure
          title={t("settings.shortcuts.areaTitle")}
          summary={areaUnset > 0 ? t("settings.shortcuts.areaUnset", { count: areaUnset }) : t("settings.shortcuts.areaAllSet")}
          data-settings-fold="area-commands"
        >
          {rowsFor(AREA_COMMANDS)}
        </Disclosure>
      </Group>
      <Group title={t("settings.shortcuts.fixedTitle")} data-settings-group="numbered-chords">
        {sheetRows("Tabs", registry, host, system)
          .concat(sheetRows("Navigate", registry, host, system))
          .filter((row) => row.id.startsWith("select_"))
          .map((row) => {
            // A browser host has no numbered chords, so there is nothing to hold.
            const modifiers = row.chord === null ? null : familyModifiers(numberedCommand(row.id)!.family, registry, host);
            return (
              <Row
                key={row.id}
                label={
                  <span className="flex min-w-0 flex-col">
                    <span>{sheetRowTitle(row, t)}</span>
                    {modifiers ? <span className="text-caption text-muted-foreground">{t("settings.shortcuts.holdToSee", { modifier: modifierLabel(modifiers, system) })}</span> : null}
                  </span>
                }
              >
                <Kbd data-shortcut-effective={row.id}>{row.chord ?? "-"}</Kbd>
                {row.chord === null ? <Status tone="muted">{t("settings.shortcuts.notOnHost")}</Status> : null}
              </Row>
            );
          })}
      </Group>
      <PeekRow />
      {diagnostic ? <Note tone="warn" data-shortcut-diagnostic="true">{diagnostic}</Note> : null}
      {saving ? <Note tone="pending">{t("workspace.saving")}</Note> : null}
      {saveError ? <Note tone="error" data-shortcut-save-error="true" data-core-error={saveError.kind}>{coreErrorText(saveError, t, "coreError.settings.notSaved")}</Note> : null}
      {follows ? null : (
        <div className="mt-sm flex justify-end">
          <Button variant="secondary" disabled={!stored || Object.keys(stored).length === 0} onClick={() => apply({})} data-shortcut-reset-all="true">
            {t("settings.shortcuts.restoreDefaults")}
          </Button>
        </div>
      )}
    </>
  );
}

/**
 * Hide & Peek's chord, which every app hands to Hide: one line that names it and goes to its row in Settings › Labs,
 * where it is changed; there is none where this app has no Hide & Peek.
 */
function PeekRow() {
  const { t } = useInterfaceTranslation();
  const hotkey = useAskHotkey();
  if (!hotkey) return null;
  return (
    <Group data-settings-group="peek">
      <RowButton className="gap-md px-md py-sm" onClick={() => useUiStore.getState().openSettings("labs")} data-shortcut-peek="true">
        <span className="min-w-0 flex-1 text-subhead text-foreground">{t("settings.labs.askHotkey")}</span>
        <span className="text-body text-muted-foreground">{t("settings.shortcuts.peekAnywhere")}</span>
        <Kbd>{hotkey.chord}</Kbd>
        <ChevronRightIcon aria-hidden="true" className="size-(--size-icon) text-muted-foreground" />
      </RowButton>
    </Group>
  );
}

/** One editable command as the showing window binds it, on another computer's screen: its chord, with no control. */
function FollowedRow({ id, host, system, registry }: { id: CommandId; host: HostKind; system: KeySystem; registry: ScreenShortcuts["registry"] }) {
  const { t } = useInterfaceTranslation();
  const command = registry.find((row) => row.id === id);
  if (!command) return null;
  const effective = hostChord(command, host);
  return (
    <Row label={commandTitle(id, t)}>
      <Kbd data-shortcut-effective={id}>{effective ? displayChord(effective, system) : "-"}</Kbd>
    </Row>
  );
}

// The restore and clear controls show on hover or keyboard focus of their row,
// and always where there is no hover (B61); they stay in the layout either
// way, so the chip does not move when they appear.
const ROW_CONTROL = "opacity-0 group-hover/shortcut:opacity-100 group-focus-within/shortcut:opacity-100 [@media(hover:none)]:opacity-100";

/**
 * One editable command: its chord is the control. Pressing it (or Enter on it)
 * waits for the next chord, which applies at once; Escape cancels (B61).
 */
function ShortcutRow({
  id,
  host,
  system,
  registry,
  overridden,
  onApply,
  onReset,
  onClear,
}: {
  id: CommandId;
  host: HostKind;
  system: KeySystem;
  registry: ScreenShortcuts["registry"];
  overridden: boolean;
  onApply: (chord: Chord) => void;
  onReset: () => void;
  onClear: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const command = registry.find((row) => row.id === id);
  const [problem, setProblem] = useState<ChordRefusal | null>(null);
  // Hide & Peek's chord, which the desktop app takes before this window hears it; null where this app has none.
  const peek = useAskHotkey()?.keys ?? null;
  if (!command) return null;
  const title = commandTitle(id, t);
  const effective = hostChord(command, host);
  const chordText = effective ? displayChord(effective, system) : null;
  return (
    <Row
      className="group/shortcut"
      label={title}
      detail={
        problem ? (
          <Note tone="error" data-shortcut-problem={id}>
            {chordRefusalText(problem, t)} {chordText ? t("settings.shortcuts.previousChord", { chord: chordText }) : ""}
          </Note>
        ) : null
      }
    >
      <ChordButton
        shows={<span data-shortcut-effective={id}>{chordText ?? "-"}</span>}
        ariaLabel={chordText ? t("settings.shortcuts.changeAria", { command: title, chord: chordText }) : t("settings.shortcuts.setAria", { command: title })}
        recordAria={t("settings.shortcuts.recordAria", { command: title })}
        check={(chord) => bindingProblem(id, chord, registry, host, system, peek)}
        onChord={onApply}
        onRefused={setProblem}
        data-shortcut-record={id}
      />
      {overridden ? (
        <Hint label={t("settings.shortcuts.reset")}>
          <Button variant="ghost" size="icon-sm" className={ROW_CONTROL} aria-label={t("settings.shortcuts.resetAria", { command: title })} onClick={onReset} data-shortcut-reset={id}>
            <RotateCcwIcon />
          </Button>
        </Hint>
      ) : (
        <span aria-hidden="true" className="size-(--size-control-sm)" />
      )}
      {effective ? (
        <Hint label={t("settings.shortcuts.clear")}>
          <Button variant="ghost" size="icon-sm" className={ROW_CONTROL} aria-label={t("settings.shortcuts.clearAria", { command: title })} onClick={onClear} data-shortcut-clear={id}>
            <XIcon />
          </Button>
        </Hint>
      ) : (
        <span aria-hidden="true" className="size-(--size-control-sm)" />
      )}
    </Row>
  );
}
