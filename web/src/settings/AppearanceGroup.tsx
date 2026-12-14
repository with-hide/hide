import { useEffect, useState } from "react";
import type { Actions } from "../actions";
import { RadioGroup, RadioGroupItem } from "../components/ui/radio-group";
import { Slider } from "../components/ui/slider";
import { Switch } from "../components/ui/switch";
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group";
import { Hint } from "../components/ui/tooltip";
import { Group, Note, Row } from "../components/settings-rows";
import {
  MARKDOWN_FONT_CHOICES,
  TEXT_TONE_MAX,
  TEXT_TONE_MIN,
  setMarkdownFont,
  setUiBackground,
  setUiForeground,
  textToneOf,
  usableMarkdownFont,
  useCustomAppearance,
  withTextTone,
} from "../customAppearance";
import { ACCENT_STORED_HEX } from "../generated/accents";
import { useInterfaceTranslation } from "../i18n/client";
import { INTERFACE_LANGUAGES, LANGUAGE_NAMES, isInterfaceLanguage } from "../i18n/locale";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../components/ui/select";
import { Input } from "../components/ui/input";
import { ACCENT_CHOICES, FONT_SIZE_BASE, FONT_SIZE_MAX, FONT_SIZE_MIN, usableAccent, usableFontSize } from "../settings";
import { useShellStore } from "../store";
import { COLOR_THEMES, THEME_CHOICES, accentNameOf, readColorTheme, readTheme, type AccentName, type ThemeChoice } from "../theme";
import { coreErrorText } from "../coreError";
import { useErrorSince } from "../errorSince";
import { composingKey } from "../keys";
import { BACKGROUND_PRESETS, ColorRow, TEXT_PRESETS, TextSizeRow, useDrawnColors } from "./AppearanceRows";

/** The displayed choice always comes from the core, never an optimistic edit. */
function LanguageRow({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const choice = useShellStore((state) => state.rest?.ui_state?.interface_language ?? null);
  const connected = useShellStore((state) => state.connection === "live");
  const [changedAt, setChangedAt] = useState<number | null>(null);
  const error = useErrorSince(changedAt, ["interface_language."]);
  return (
    <Row label={t("common.language")} data-appearance-row="language" detail={error ? <Note tone="error" data-core-error={error.kind}>{coreErrorText(error, t, "coreError.settings.notSaved")}</Note> : null}>
      <Select
        value={choice ?? "system"}
        disabled={!connected}
        onValueChange={(value) => {
          if (value !== "system" && !isInterfaceLanguage(value)) throw new Error("invalid_interface_language");
          const language = value === "system" ? null : value;
          if (language === choice) return;
          setChangedAt(Date.now());
          actions.setInterfaceLanguage(language);
        }}
      >
        <SelectTrigger aria-label={t("common.language")} data-interface-language={choice ?? "system"}>
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="system" data-language-option="system">
            {t("common.systemLanguage")}
          </SelectItem>
          {INTERFACE_LANGUAGES.map((language) => (
            <SelectItem key={language} value={language} data-language-option={language}>
              {LANGUAGE_NAMES[language]}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </Row>
  );
}

/** The swatch beside each color theme: its brand color, the same in Light and Dark (hide-color-theme D-15). */
const COLOR_THEME_SWATCH = { hide: "bg-swatch-hide", neutral: "bg-swatch-neutral" } as const;

/**
 * The App section's own look: background color, text color and its tone, and
 * the markdown views' font, kept in this browser (`customAppearance.ts`).
 * Nothing is set until one is chosen, and a reset returns it to the theme's.
 * The tone is the text color's OKLCH lightness, 0 to 100 with its hue kept,
 * so it moves the chosen color, or the theme's when none is chosen.
 */
function UiAppearanceRows() {
  const { t } = useInterfaceTranslation();
  const { ui } = useCustomAppearance();
  const drawn = useDrawnColors();
  const background = ui.backgroundHex ?? drawn.background;
  const foreground = ui.foregroundHex ?? drawn.foreground;
  const tone = textToneOf(foreground);
  const [toneDraft, setToneDraft] = useState(tone);
  const [toneField, setToneField] = useState(String(tone));
  useEffect(() => {
    setToneDraft(tone);
    setToneField(String(tone));
  }, [tone]);
  const commitTone = (next: number) => {
    const clamped = Math.min(TEXT_TONE_MAX, Math.max(TEXT_TONE_MIN, Math.round(next)));
    setToneDraft(clamped);
    setToneField(String(clamped));
    if (clamped !== tone) setUiForeground(withTextTone(foreground, clamped));
  };
  const commitToneField = () => {
    const parsed = Number(toneField);
    if (toneField.trim() === "" || !Number.isFinite(parsed)) setToneField(String(toneDraft));
    else commitTone(parsed);
  };
  return (
    <>
      <ColorRow
        label={t("settings.backgroundColor")}
        row="background-color"
        chosen={ui.backgroundHex}
        shown={background}
        presets={BACKGROUND_PRESETS}
        presetMarker="data-bg-preset"
        pickerLabel={t("settings.backgroundColorPicker")}
        codeLabel={t("settings.backgroundColorCode")}
        pickerMarker="data-bg-color-picker"
        codeMarker="data-bg-color-code"
        resetMarker="data-bg-color-reset"
        onChange={setUiBackground}
      />
      <ColorRow
        label={t("settings.textColor")}
        row="text-color"
        chosen={ui.foregroundHex}
        shown={foreground}
        presets={TEXT_PRESETS}
        presetMarker="data-fg-preset"
        pickerLabel={t("settings.textColorPicker")}
        codeLabel={t("settings.textColorCode")}
        pickerMarker="data-fg-color-picker"
        codeMarker="data-fg-color-code"
        resetMarker="data-fg-color-reset"
        onChange={setUiForeground}
      />
      <Row label={t("settings.textTone")} data-appearance-row="text-tone" detail={<Note>{t("settings.textToneDetail")}</Note>}>
        <Slider
          min={TEXT_TONE_MIN}
          max={TEXT_TONE_MAX}
          step={1}
          value={[toneDraft]}
          aria-label={t("settings.textToneAria")}
          data-text-tone="true"
          className="w-(--size-settings-control-w)"
          onValueChange={([next]) => {
            if (next === undefined) return;
            setToneDraft(next);
            setToneField(String(next));
          }}
          onValueCommit={([next]) => next !== undefined && commitTone(next)}
        />
        <Input
          mono
          type="number"
          inputMode="numeric"
          min={TEXT_TONE_MIN}
          max={TEXT_TONE_MAX}
          step={1}
          value={toneField}
          aria-label={t("settings.textToneField")}
          className="w-(--size-number-field-w)"
          data-text-tone-field="true"
          onChange={(event) => setToneField(event.target.value)}
          onBlur={commitToneField}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !composingKey(event)) commitToneField();
            if (event.key === "Escape") setToneField(String(toneDraft));
          }}
        />
      </Row>
      <Row label={t("settings.markdownFont")} data-appearance-row="markdown-font" detail={<Note>{t("settings.markdownFontDetail")}</Note>}>
        <Select value={ui.markdownFont} onValueChange={(value) => setMarkdownFont(usableMarkdownFont(value))}>
          <SelectTrigger aria-label={t("settings.markdownFont")} data-markdown-font={ui.markdownFont} className="w-(--size-settings-control-w)">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {MARKDOWN_FONT_CHOICES.map((fontId) => (
              <SelectItem key={fontId} value={fontId} data-markdown-font-option={fontId}>
                {t(`settings.markdownFont.${fontId}`)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </Row>
    </>
  );
}

/**
 * The App section: Language, color theme, mode, accent, the reader's own
 * background and text color and markdown font, and interface text, one
 * group (the terminals have theirs, `TerminalGroup`) (PRD settings-cleanup B2; hide-color-theme B1).
 */
export function AppearanceGroup({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const accent = useShellStore((s) => usableAccent(s.rest?.ui_state?.accent_hex));
  const theme = useShellStore((s) => readTheme(s.rest?.ui_state?.theme).choice);
  const colorTheme = useShellStore((s) => readColorTheme(s.rest?.ui_state?.color_theme).choice);
  const connected = useShellStore((s) => s.connection === "live");
  const railCounts = useShellStore((s) => s.rest?.ui_state?.rail_counts_shown ?? true);
  const fontSize = useShellStore((s) => usableFontSize(s.rest?.ui_state?.font_size)) ?? FONT_SIZE_BASE;
  const [changedAt, setChangedAt] = useState<number | null>(null);
  const error = useErrorSince(changedAt, ["ui_state."]);
  const chosenAccent = accentNameOf(accent);
  return (
    <Group title={t("settings.appearance")} data-settings-group="appearance">
      <LanguageRow actions={actions} />
      <Row label={t("settings.colorTheme")} data-appearance-row="color-theme">
        <ToggleGroup
          type="single"
          value={colorTheme}
          aria-label={t("settings.colorTheme")}
          data-color-theme-choice={colorTheme}
          // A choice made while the socket reconnects would be dropped; wait for it, as Language does.
          disabled={!connected}
          onValueChange={(value) => {
            // A second press on the chosen item would clear it; a color theme is always chosen.
            if (!value || value === colorTheme) return;
            const choice = COLOR_THEMES.find((name) => name === value);
            if (!choice) throw new Error(`unknown color theme ${value}`);
            setChangedAt(Date.now());
            actions.setColorTheme(choice);
          }}
        >
          {COLOR_THEMES.map((choice) => (
            <ToggleGroupItem key={choice} value={choice} aria-label={t(`settings.colorTheme.${choice}`)} data-color-theme-option={choice}>
              <span aria-hidden="true" className={`size-(--size-icon-sm) rounded-xs ring-1 ring-border ${COLOR_THEME_SWATCH[choice]}`} />
              {t(`settings.colorTheme.${choice}`)}
            </ToggleGroupItem>
          ))}
        </ToggleGroup>
      </Row>
      <Row label={t("settings.theme")} data-appearance-row="mode">
        <ToggleGroup
          type="single"
          value={theme}
          aria-label={t("settings.theme")}
          data-theme-choice={theme}
          onValueChange={(value) => {
            // A second press on the chosen item would clear it; a theme is always chosen.
            if (!value || value === theme) return;
            setChangedAt(Date.now());
            actions.setTheme(value as ThemeChoice);
          }}
        >
          {THEME_CHOICES.map((choice) => (
            <ToggleGroupItem key={choice.id} value={choice.id} aria-label={t(`settings.theme.${choice.id}`)} data-theme-option={choice.id}>
              {t(`settings.theme.${choice.id}`)}
            </ToggleGroupItem>
          ))}
        </ToggleGroup>
      </Row>
      <Row label={t("settings.accent")} data-appearance-row="accent" detail={error ? <Note tone="error" data-appearance-error="true" data-core-error={error.kind}>{coreErrorText(error, t, "coreError.settings.notSaved")}</Note> : null}>
        <RadioGroup
          aria-label={t("settings.accent")}
          value={chosenAccent ?? ""}
          className="flex items-center gap-sm"
          onValueChange={(name) => {
            const hex = ACCENT_STORED_HEX[name as AccentName];
            setChangedAt(Date.now());
            actions.setAccent(hex.toUpperCase());
          }}
        >
          {ACCENT_CHOICES.map((choice) => (
            <Hint key={choice.id} label={t("settings.accentName", { name: t(`settings.accent.${choice.id}`) })}>
              <RadioGroupItem
                value={choice.id}
                data-accent={choice.id}
                className={`border-0 ${choice.swatch} ring-1 ring-border data-[state=checked]:ring-2 data-[state=checked]:ring-foreground [&_svg]:hidden`}
              />
            </Hint>
          ))}
        </RadioGroup>
      </Row>
      <UiAppearanceRows />
      <TextSizeRow
        label={t("settings.interfaceText")}
        sliderLabel={t("settings.interfaceFontSize")}
        row="interface-text"
        marker="data-font-size"
        size={fontSize}
        min={FONT_SIZE_MIN}
        max={FONT_SIZE_MAX}
        onCommit={(size) => {
          setChangedAt(Date.now());
          actions.setFontSize(size);
        }}
      />
      <Row label={t("settings.railCounts")} data-appearance-row="rail-counts" detail={<Note>{t("settings.railCountsDetail")}</Note>}>
        <Switch aria-label={t("settings.railCounts")} checked={railCounts} disabled={!connected} onCheckedChange={actions.setRailCounts} data-rail-counts="true" />
      </Row>
    </Group>
  );
}
