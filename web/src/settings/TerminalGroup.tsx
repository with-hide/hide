import { useEffect, useMemo, useState } from "react";
import type { Actions } from "../actions";
import { Button } from "../components/ui/button";
import { Input } from "../components/ui/input";
import { Slider } from "../components/ui/slider";
import { Group, Note, Row, Value } from "../components/settings-rows";
import {
  TERMINAL_LINE_HEIGHT_DEFAULT,
  TERMINAL_LINE_HEIGHT_MAX,
  TERMINAL_LINE_HEIGHT_MIN,
  TERMINAL_LINE_HEIGHT_STEP,
  setTerminalBackground,
  setTerminalForeground,
  setTerminalLineHeight,
  useCustomAppearance,
} from "../customAppearance";
import { useInterfaceTranslation } from "../i18n/client";
import { TERMINAL_FONT_SIZE_BASE, TERMINAL_FONT_SIZE_MAX, TERMINAL_FONT_FAMILY_MAX_CHARS, TERMINAL_FONT_SIZE_MIN, usableTerminalFontFamily, usableTerminalFontSize } from "../settings";
import { fontInstalled } from "../terminalFonts";
import { commandLabel } from "../shortcutLabels";
import { useShellStore } from "../store";
import { coreErrorText } from "../coreError";
import { useErrorSince } from "../errorSince";
import { composingKey } from "../keys";
import { BACKGROUND_PRESETS, ColorRow, TEXT_PRESETS, TextSizeRow, useDrawnColors } from "./AppearanceRows";

/**
 * The installed font terminals draw in, by name: it is sent when the field
 * is left or Enter is pressed, and Escape puts the stored name back. A name
 * this machine does not have says so, since the terminals then draw in the
 * default font; otherwise the note says icons are fitted to the chosen font.
 */
function TerminalFontRow({ actions, onCommit }: { actions: Actions; onCommit: () => void }) {
  const { t } = useInterfaceTranslation();
  const stored = useShellStore((s) => usableTerminalFontFamily(s.rest?.ui_state?.terminal_font_family));
  const connected = useShellStore((s) => s.connection === "live");
  const [draft, setDraft] = useState(stored);
  useEffect(() => setDraft(stored), [stored]);
  const missing = useMemo(() => stored !== "" && !fontInstalled(stored), [stored]);
  const commit = () => {
    const family = draft.trim();
    if (family === stored) {
      setDraft(stored);
      return;
    }
    onCommit();
    actions.setTerminalFontFamily(family);
  };
  return (
    <Row
      label={t("settings.terminalFont")}
      data-appearance-row="terminal-font"
      detail={missing
        ? <Note tone="warn" data-terminal-font-missing="true">{t("settings.terminalFontMissing")}</Note>
        : <Note>{t("settings.terminalFontDescription")}</Note>}
    >
      <Input
        mono
        value={draft}
        disabled={!connected}
        maxLength={TERMINAL_FONT_FAMILY_MAX_CHARS}
        spellCheck={false}
        placeholder={t("settings.terminalFontDefault")}
        aria-label={t("settings.terminalFont")}
        className="w-(--size-settings-control-w)"
        data-terminal-font="true"
        onChange={(event) => setDraft(event.target.value)}
        onBlur={commit}
        onKeyDown={(event) => {
          if (event.key === "Enter" && !composingKey(event)) commit();
          if (event.key === "Escape") setDraft(stored);
        }}
      />
    </Row>
  );
}

/**
 * The terminals' own look, one group beside Appearance's App group: text size
 * and font, which the core keeps as it always did (`terminal_font_size`,
 * `terminal_font_family`), and the line height and colors, which this browser
 * keeps (`customAppearance.ts`). Nothing local is set until one is chosen, and
 * its reset returns it to the design's own. The line height moves with its
 * slider and is applied once, on release, since each value refits every pane.
 * A terminal color not chosen follows the App group's, then the theme's.
 */
export function TerminalGroup({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const custom = useCustomAppearance();
  const drawn = useDrawnColors();
  const terminalFontSize = useShellStore((s) => usableTerminalFontSize(s.rest?.ui_state?.terminal_font_size)) ?? TERMINAL_FONT_SIZE_BASE;
  const textLarger = useShellStore((s) => commandLabel("text_larger", s.rest?.ui_state));
  const textSmaller = useShellStore((s) => commandLabel("text_smaller", s.rest?.ui_state));
  const [changedAt, setChangedAt] = useState<number | null>(null);
  const error = useErrorSince(changedAt, ["ui_state."]);
  const [lineDraft, setLineDraft] = useState(custom.terminal.lineHeight ?? TERMINAL_LINE_HEIGHT_DEFAULT);
  useEffect(() => setLineDraft(custom.terminal.lineHeight ?? TERMINAL_LINE_HEIGHT_DEFAULT), [custom.terminal.lineHeight]);
  const { terminal } = custom;
  return (
    <Group title={t("settings.terminalGroup")} data-settings-group="terminal">
      <TextSizeRow
        label={t("settings.terminalText")}
        sliderLabel={t("settings.terminalFontSize")}
        row="terminal-text"
        marker="data-terminal-font-size"
        size={terminalFontSize}
        min={TERMINAL_FONT_SIZE_MIN}
        max={TERMINAL_FONT_SIZE_MAX}
        detail={
          <>
            <Note>{t("settings.terminalTextDescription", { larger: textLarger, smaller: textSmaller })}</Note>
            {error ? <Note tone="error" data-appearance-error="true" data-core-error={error.kind}>{coreErrorText(error, t, "coreError.settings.notSaved")}</Note> : null}
          </>
        }
        onCommit={(size) => {
          setChangedAt(Date.now());
          actions.setTerminalFontSize(size);
        }}
      />
      <TerminalFontRow actions={actions} onCommit={() => setChangedAt(Date.now())} />
      <Row label={t("settings.terminalLineHeight")} data-appearance-row="terminal-line-height" detail={<Note>{t("settings.terminalLineHeightDetail")}</Note>}>
        <Slider
          min={TERMINAL_LINE_HEIGHT_MIN}
          max={TERMINAL_LINE_HEIGHT_MAX}
          step={TERMINAL_LINE_HEIGHT_STEP}
          value={[lineDraft]}
          aria-label={t("settings.terminalLineHeightAria")}
          data-terminal-line-height="true"
          className="w-(--size-settings-control-w)"
          onValueChange={([next]) => next !== undefined && setLineDraft(next)}
          onValueCommit={([next]) => next !== undefined && setTerminalLineHeight(next === TERMINAL_LINE_HEIGHT_DEFAULT ? null : next)}
        />
        <Value>{lineDraft.toFixed(2)}</Value>
        {terminal.lineHeight !== null ? (
          <Button variant="ghost" size="sm" onClick={() => setTerminalLineHeight(null)} data-terminal-line-height-reset="true">
            {t("settings.customAppearanceReset")}
          </Button>
        ) : null}
      </Row>
      <ColorRow
        label={t("settings.terminalBackground")}
        row="terminal-background"
        chosen={terminal.backgroundHex}
        shown={terminal.backgroundHex ?? drawn.background}
        presets={BACKGROUND_PRESETS}
        presetMarker="data-terminal-bg-preset"
        pickerLabel={t("settings.terminalBackgroundPicker")}
        codeLabel={t("settings.terminalBackgroundCode")}
        pickerMarker="data-terminal-bg-picker"
        codeMarker="data-terminal-bg-code"
        resetMarker="data-terminal-bg-reset"
        onChange={setTerminalBackground}
      />
      <ColorRow
        label={t("settings.terminalTextColor")}
        row="terminal-text-color"
        chosen={terminal.foregroundHex}
        shown={terminal.foregroundHex ?? drawn.foreground}
        presets={TEXT_PRESETS}
        presetMarker="data-terminal-fg-preset"
        pickerLabel={t("settings.terminalTextColorPicker")}
        codeLabel={t("settings.terminalTextColorCode")}
        pickerMarker="data-terminal-fg-picker"
        codeMarker="data-terminal-fg-code"
        resetMarker="data-terminal-fg-reset"
        onChange={setTerminalForeground}
      />
    </Group>
  );
}
