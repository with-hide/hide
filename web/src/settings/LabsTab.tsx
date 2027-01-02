import { useEffect, useRef, useState } from "react";
import type { Actions } from "../actions";
import { chooseAskHotkey, pauseAskHotkey, setAskHotkey, useAskHotkey } from "../askHotkey";
import { Group, Note, Row } from "../components/settings-rows";
import { Button } from "../components/ui/button";
import { Switch } from "../components/ui/switch";
import { keySystem } from "../host";
import { useInterfaceTranslation } from "../i18n/client";
import { chordRefusalText, useScreenShortcuts, type ChordRefusal } from "../shortcutLabels";
import { globalChordProblem } from "../shortcuts";
import { useShellStore } from "../store";
import { taskBoardOn } from "../todos";
import { AppNotes } from "./AppNotes";
import { ChordButton } from "./ChordButton";

/**
 * Features a person turns on themselves before they are everyone's (operator decision, 2026-12-15): the task board,
 * whose switch the core keeps, so every window has it, and Hide & Peek where the desktop app has it.
 */
export function LabsTab({ actions }: { actions: Pick<Actions, "setTaskBoard"> }) {
  return (
    <Group data-settings-group="labs">
      <TaskBoardRow actions={actions} />
      <HidePeekRows />
    </Group>
  );
}

/** The switch of the task board (docs/ui-behavior/task-board.md); off, nothing of it is seen. */
function TaskBoardRow({ actions }: { actions: Pick<Actions, "setTaskBoard"> }) {
  const { t } = useInterfaceTranslation();
  const on = useShellStore((s) => taskBoardOn(s.rest));
  const connected = useShellStore((s) => s.connection === "live");
  const name = t("taskBoard.title");
  return (
    <Row label={name} detail={<Note>{t("taskBoard.note")}</Note>}>
      <Switch aria-label={name} checked={on} disabled={!connected} onCheckedChange={actions.setTaskBoard} data-task-board-switch="true" />
    </Row>
  );
}

/**
 * Ask with a hotkey, shown as Hide & Peek, whose switch and chord the desktop app holds. Under its note the chord is its
 * own control, checked by the rules Settings › Shortcuts uses (`globalChordProblem`) before the app takes it; a chord
 * another app holds leaves the switch off, or the old chord in place, and says so on its row.
 */
function HidePeekRows() {
  const { t } = useInterfaceTranslation();
  const hotkey = useAskHotkey();
  const { registry } = useScreenShortcuts();
  const [refusal, setRefusal] = useState<ChordRefusal | null>(null);
  const [recording, setRecording] = useState(false);
  // While the chip records, the app's own chord stands aside so pressing it (or a near one) is recorded rather than opening a pick; every end
  // of the recording takes it back in the handler that ends it, before the row draws the outcome, and a page closed while recording does too.
  const recordingNow = useRef(false);
  const record = (on: boolean) => {
    recordingNow.current = on;
    setRecording(on);
    pauseAskHotkey(on);
  };
  useEffect(
    () => () => {
      if (recordingNow.current) pauseAskHotkey(false);
    },
    [],
  );
  if (!hotkey) return null;
  const name = t("settings.labs.askHotkey");
  return (
    <>
      <Row
        label={name}
        detail={
          <>
            <Note>{t("settings.labs.askHotkeyNote", { chord: hotkey.chord })}</Note>
            <div className="mt-sm flex flex-wrap items-center gap-sm text-body text-muted-foreground" data-ask-hotkey-key="true">
              {t("settings.labs.askHotkeyKey")}
              <ChordButton
                shows={<span data-ask-hotkey-chord="true">{hotkey.chord}</span>}
                ariaLabel={t("settings.shortcuts.changeAria", { command: name, chord: hotkey.chord })}
                recordAria={t("settings.shortcuts.recordAria", { command: name })}
                check={(chord) => globalChordProblem(chord, registry, keySystem())}
                onChord={chooseAskHotkey}
                onRefused={setRefusal}
                onRecording={record}
                data-ask-hotkey-record="true"
              />
              {recording ? null : (
                <Button
                  variant="text-link"
                  size="inline"
                  className="text-caption"
                  disabled={!hotkey.custom}
                  onClick={() => {
                    setRefusal(null);
                    chooseAskHotkey(null);
                  }}
                  data-ask-hotkey-reset="true"
                >
                  {t("settings.shortcuts.reset")}
                </Button>
              )}
            </div>
            {recording ? <Note>{t("settings.labs.askHotkeyEscape")}</Note> : null}
            {refusal ? <Note tone="error" data-ask-hotkey-refused="true">{chordRefusalText(refusal, t)}</Note> : null}
            {hotkey.taken ? <Note tone="warn" data-ask-hotkey-taken="true">{t("settings.labs.askHotkeyTaken", { chord: hotkey.taken })}</Note> : null}
          </>
        }
      >
        <Switch aria-label={name} checked={hotkey.on} onCheckedChange={setAskHotkey} data-ask-hotkey-switch="true" />
      </Row>
      {hotkey.on ? <AppNotes /> : null}
    </>
  );
}
