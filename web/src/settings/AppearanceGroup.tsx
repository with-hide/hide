import { useEffect, useMemo, useState, type ReactNode } from "react";
import type { Actions } from "../actions";
import { Button } from "../components/ui/button";
import { ColorPicker } from "../components/ui/color-picker";
import { Input } from "../components/ui/input";
import { RadioGroup, RadioGroupItem } from "../components/ui/radio-group";
import { Slider } from "../components/ui/slider";
import { Switch } from "../components/ui/switch";
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group";
import { Hint } from "../components/ui/tooltip";
import { Group, Note, Row, Value } from "../components/settings-rows";
import {
  TERMINAL_LINE_HEIGHT_DEFAULT,
  TERMINAL_LINE_HEIGHT_MAX,
  TERMINAL_LINE_HEIGHT_MIN,
  TERMINAL_LINE_HEIGHT_STEP,
  computedCssHex,
  parseColorCode,
  rgbHex,
  setCustomBackground,
  setCustomForeground,
  setCustomTerminalLineHeight,
  useCustomAppearance,
} from "../customAppearance";
import { ACCENT_STORED_HEX } from "../generated/accents";
import { useInterfaceTranslation } from "../i18n/client";
import { INTERFACE_LANGUAGES, LANGUAGE_NAMES, isInterfaceLanguage } from "../i18n/locale";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../components/ui/select";
import { ACCENT_CHOICES, FONT_SIZE_BASE, FONT_SIZE_MAX, FONT_SIZE_MIN, TERMINAL_FONT_SIZE_BASE, TERMINAL_FONT_SIZE_MAX, TERMINAL_FONT_FAMILY_MAX_CHARS, TERMINAL_FONT_SIZE_MIN, usableAccent, usableFontSize, usableTerminalFontFamily, usableTerminalFontSize } from "../settings";
import { fontInstalled } from "../terminalFonts";
import { commandLabel } from "../shortcutLabels";
import { useShellStore } from "../store";
import { COLOR_THEMES, THEME_CHOICES, accentNameOf, readColorTheme, readTheme, type AccentName, type ThemeChoice } from "../theme";
import { coreErrorText } from "../coreError";
import { useErrorSince } from "../errorSince";
import { composingKey } from "../keys";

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
 * One text size slider: the value moves under the thumb while it drags and is
 * sent to the core once, on release.
 */
function TextSizeRow({ label, sliderLabel, row, marker, size, min, max, detail, onCommit }: {
  label: string;
  sliderLabel: string;
  row: string;
  /** The slider's own data attribute, the handle tests and other screens find it by. */
  marker: "data-font-size" | "data-terminal-font-size";
  size: number;
  min: number;
  max: number;
  detail?: ReactNode;
  onCommit: (size: number) => void;
}) {
  const { t } = useInterfaceTranslation();
  const [draft, setDraft] = useState(size);
  useEffect(() => setDraft(size), [size]);
  return (
    <Row label={label} data-appearance-row={row} detail={detail}>
      <Slider
        min={min}
        max={max}
        step={1}
        value={[draft]}
        aria-label={sliderLabel}
        {...{ [marker]: "true" }}
        className="w-(--size-settings-control-w)"
        onValueChange={([next]) => next !== undefined && setDraft(next)}
        onValueCommit={([next]) => next !== undefined && next !== size && onCommit(next)}
      />
      <Value>{t("settings.fontPoints", { size: draft })}</Value>
    </Row>
  );
}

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
 * A color typed as a code. It is taken on Enter or on leaving the field; a
 * code that is not a color puts the color in use back.
 */
function ColorCodeField({ value, label, marker, onCommit }: {
  value: string;
  label: string;
  marker: "data-bg-color-code" | "data-fg-color-code";
  onCommit: (hex: string) => void;
}) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const commit = () => {
    const hex = parseColorCode(draft);
    if (hex && hex !== value) onCommit(hex);
    else setDraft(value);
  };
  return (
    <Input
      mono
      value={draft}
      maxLength={7}
      spellCheck={false}
      aria-label={label}
      className="w-(--size-number-field-w)"
      {...{ [marker]: "true" }}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === "Enter" && !composingKey(event)) commit();
        if (event.key === "Escape") setDraft(value);
      }}
    />
  );
}

/** Background or text color: the system's picker, a code field and a reset while one is chosen. */
function ColorRow({ label, row, chosen, shown, pickerLabel, codeLabel, pickerMarker, codeMarker, resetMarker, onChange }: {
  label: string;
  row: string;
  chosen: string | null;
  /** The color drawn now, which the picker and the code start from. */
  shown: string;
  pickerLabel: string;
  codeLabel: string;
  pickerMarker: "data-bg-color-picker" | "data-fg-color-picker";
  codeMarker: "data-bg-color-code" | "data-fg-color-code";
  resetMarker: "data-bg-color-reset" | "data-fg-color-reset";
  onChange: (hex: string | null) => void;
}) {
  const { t } = useInterfaceTranslation();
  return (
    <Row label={label} data-appearance-row={row}>
      <ColorPicker aria-label={pickerLabel} {...{ [pickerMarker]: "true" }} value={shown} onChange={(event) => onChange(event.target.value)} />
      <ColorCodeField value={shown} label={codeLabel} marker={codeMarker} onCommit={onChange} />
      {chosen ? (
        <Button variant="ghost" size="sm" onClick={() => onChange(null)} {...{ [resetMarker]: "true" }}>
          {t("settings.customAppearanceReset")}
        </Button>
      ) : null}
    </Row>
  );
}

/**
 * Terminal line height, background color and text color, kept in this
 * browser (`customAppearance.ts`): nothing is set until one is chosen, and a
 * reset returns it to the design's own. The line height moves with its
 * slider and is applied once, on release, since each value refits every pane.
 */
function CustomAppearanceRows() {
  const { t } = useInterfaceTranslation();
  const custom = useCustomAppearance();
  const [lineDraft, setLineDraft] = useState(custom.terminalLineHeight ?? TERMINAL_LINE_HEIGHT_DEFAULT);
  useEffect(() => setLineDraft(custom.terminalLineHeight ?? TERMINAL_LINE_HEIGHT_DEFAULT), [custom.terminalLineHeight]);
  const theme = useShellStore((s) => readTheme(s.rest?.ui_state?.theme).choice);
  const colorTheme = useShellStore((s) => readColorTheme(s.rest?.ui_state?.color_theme).choice);
  // What the theme draws while nothing is chosen, which a picker starts from. `App` sets the
  // document's classes and the chosen colors in its own effect, which runs after this component's,
  // so the colors are read once that effect is done.
  const [drawn, setDrawn] = useState({ background: rgbHex(0, 0, 0), foreground: rgbHex(0, 0, 0) });
  useEffect(() => {
    let live = true;
    queueMicrotask(() => {
      if (live) setDrawn({ background: computedCssHex("--background"), foreground: computedCssHex("--foreground") });
    });
    return () => {
      live = false;
    };
  }, [custom.backgroundHex, custom.foregroundHex, theme, colorTheme]);
  const background = custom.backgroundHex ?? drawn.background;
  const foreground = custom.foregroundHex ?? drawn.foreground;
  return (
    <>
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
          onValueCommit={([next]) => next !== undefined && setCustomTerminalLineHeight(next === TERMINAL_LINE_HEIGHT_DEFAULT ? null : next)}
        />
        <Value>{lineDraft.toFixed(2)}</Value>
        {custom.terminalLineHeight !== null ? (
          <Button variant="ghost" size="sm" onClick={() => setCustomTerminalLineHeight(null)} data-terminal-line-height-reset="true">
            {t("settings.customAppearanceReset")}
          </Button>
        ) : null}
      </Row>
      <ColorRow
        label={t("settings.backgroundColor")}
        row="background-color"
        chosen={custom.backgroundHex}
        shown={background}
        pickerLabel={t("settings.backgroundColorPicker")}
        codeLabel={t("settings.backgroundColorCode")}
        pickerMarker="data-bg-color-picker"
        codeMarker="data-bg-color-code"
        resetMarker="data-bg-color-reset"
        onChange={setCustomBackground}
      />
      <ColorRow
        label={t("settings.textColor")}
        row="text-color"
        chosen={custom.foregroundHex}
        shown={foreground}
        pickerLabel={t("settings.textColorPicker")}
        codeLabel={t("settings.textColorCode")}
        pickerMarker="data-fg-color-picker"
        codeMarker="data-fg-color-code"
        resetMarker="data-fg-color-reset"
        onChange={setCustomForeground}
      />
    </>
  );
}

/**
 * Language, color theme, mode, accent, interface text, terminal text, and
 * the reader's own terminal line height, background and text color, one
 * group (PRD settings-cleanup B2; hide-color-theme B1).
 */
export function AppearanceGroup({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const accent = useShellStore((s) => usableAccent(s.rest?.ui_state?.accent_hex));
  const theme = useShellStore((s) => readTheme(s.rest?.ui_state?.theme).choice);
  const colorTheme = useShellStore((s) => readColorTheme(s.rest?.ui_state?.color_theme).choice);
  const connected = useShellStore((s) => s.connection === "live");
  const railCounts = useShellStore((s) => s.rest?.ui_state?.rail_counts_shown ?? true);
  const fontSize = useShellStore((s) => usableFontSize(s.rest?.ui_state?.font_size)) ?? FONT_SIZE_BASE;
  const terminalFontSize = useShellStore((s) => usableTerminalFontSize(s.rest?.ui_state?.terminal_font_size)) ?? TERMINAL_FONT_SIZE_BASE;
  const textLarger = useShellStore((s) => commandLabel("text_larger", s.rest?.ui_state));
  const textSmaller = useShellStore((s) => commandLabel("text_smaller", s.rest?.ui_state));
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
      <TextSizeRow
        label={t("settings.terminalText")}
        sliderLabel={t("settings.terminalFontSize")}
        row="terminal-text"
        marker="data-terminal-font-size"
        size={terminalFontSize}
        min={TERMINAL_FONT_SIZE_MIN}
        max={TERMINAL_FONT_SIZE_MAX}
        detail={<Note>{t("settings.terminalTextDescription", { larger: textLarger, smaller: textSmaller })}</Note>}
        onCommit={(size) => {
          setChangedAt(Date.now());
          actions.setTerminalFontSize(size);
        }}
      />
      <TerminalFontRow actions={actions} onCommit={() => setChangedAt(Date.now())} />
      <CustomAppearanceRows />
      <Row label={t("settings.railCounts")} data-appearance-row="rail-counts" detail={<Note>{t("settings.railCountsDetail")}</Note>}>
        <Switch aria-label={t("settings.railCounts")} checked={railCounts} disabled={!connected} onCheckedChange={actions.setRailCounts} data-rail-counts="true" />
      </Row>
    </Group>
  );
}
