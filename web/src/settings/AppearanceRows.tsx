import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Button } from "../components/ui/button";
import { ColorPicker } from "../components/ui/color-picker";
import { Input } from "../components/ui/input";
import { RadioGroup, RadioGroupItem } from "../components/ui/radio-group";
import { Slider } from "../components/ui/slider";
import { Hint } from "../components/ui/tooltip";
import { Note, Row, Value } from "../components/settings-rows";
import { computedCssHex, parseColorCode, rgbHex, useCustomAppearance } from "../customAppearance";
import { useInterfaceTranslation } from "../i18n/client";
import { composingKey } from "../keys";
import { useShellStore } from "../store";
import { readColorTheme, readTheme } from "../theme";

// The rows the App and Terminal groups of Appearance share.

/**
 * One text size slider: the value moves under the thumb while it drags and is
 * sent to the core once, on release.
 */
export function TextSizeRow({ label, sliderLabel, row, marker, size, min, max, detail, onCommit }: {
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
 * What the page draws as its background and text color now, for a picker to
 * start from while its own color is not chosen. `App` sets the document's
 * classes and the chosen colors in its own effect, which runs after this
 * component's, so the colors are read once that effect is done, and again
 * when a choice or the theme changes them.
 */
export function useDrawnColors(): { background: string; foreground: string } {
  const custom = useCustomAppearance();
  const theme = useShellStore((s) => readTheme(s.rest?.ui_state?.theme).choice);
  const colorTheme = useShellStore((s) => readColorTheme(s.rest?.ui_state?.color_theme).choice);
  const [drawn, setDrawn] = useState({ background: rgbHex(0, 0, 0), foreground: rgbHex(0, 0, 0) });
  useEffect(() => {
    let live = true;
    queueMicrotask(() => {
      if (live) setDrawn({ background: computedCssHex("--background"), foreground: computedCssHex("--foreground") });
    });
    return () => {
      live = false;
    };
  }, [custom, theme, colorTheme]);
  return drawn;
}

/**
 * A swatch's token in the generated palette (`design/tokens.json`, `--gray-*`
 * and `--slate-*`, named by their OKLCH lightness) and the class that paints
 * it. The swatches take what the theme already has, so no color is new, and
 * the class is written out for the stylesheet to find.
 */
export type ColorPreset = { token: string; swatch: string };

/** Grounds from the dark steps of Neutral and Hide to their light ones. */
export const BACKGROUND_PRESETS: readonly ColorPreset[] = [
  { token: "--gray-0", swatch: "bg-(--gray-0)" },
  { token: "--gray-17", swatch: "bg-(--gray-17)" },
  { token: "--slate-20", swatch: "bg-(--slate-20)" },
  { token: "--gray-31", swatch: "bg-(--gray-31)" },
  { token: "--slate-98-5", swatch: "bg-(--slate-98-5)" },
  { token: "--gray-100", swatch: "bg-(--gray-100)" },
];

/** Text colors the themes draw their words in, light to dark. */
export const TEXT_PRESETS: readonly ColorPreset[] = [
  { token: "--gray-100", swatch: "bg-(--gray-100)" },
  { token: "--gray-96-5", swatch: "bg-(--gray-96-5)" },
  { token: "--slate-96", swatch: "bg-(--slate-96)" },
  { token: "--gray-80", swatch: "bg-(--gray-80)" },
  { token: "--gray-20", swatch: "bg-(--gray-20)" },
  { token: "--slate-20", swatch: "bg-(--slate-20)" },
];

/** `--slate-96-5` as `Slate 96.5`: the palette's own name for the step. */
function presetName(token: string): string {
  const [family = "", ...step] = token.replace(/^--/, "").split("-");
  return `${family.charAt(0).toUpperCase()}${family.slice(1)} ${step.join(".")}`;
}

/**
 * A color typed as a code. It is taken on Enter or on leaving the field; a
 * code that is not a color is not saved: it stays in the field, marked, until
 * it is corrected or Escape puts the color in use back.
 */
function ColorCodeField({ value, label, marker, invalid, onCommit, onInvalid }: {
  value: string;
  label: string;
  marker: `data-${string}`;
  invalid: boolean;
  onCommit: (hex: string) => void;
  onInvalid: (invalid: boolean) => void;
}) {
  const [draft, setDraft] = useState(value);
  // A swatch or the picker moved the color: the field shows it, and a code that was refused is gone.
  useEffect(() => {
    setDraft(value);
    onInvalid(false);
  }, [value]);
  const commit = () => {
    const hex = parseColorCode(draft);
    if (hex === null) {
      onInvalid(true);
      return;
    }
    onInvalid(false);
    if (hex !== value) onCommit(hex);
    else setDraft(value);
  };
  return (
    <Input
      mono
      value={draft}
      maxLength={7}
      spellCheck={false}
      aria-label={label}
      aria-invalid={invalid || undefined}
      // Seven monospace characters and the field's padding need more than a number field's width.
      className="w-[calc(var(--size-number-field-w)*1.6)]"
      {...{ [marker]: "true" }}
      onChange={(event) => {
        setDraft(event.target.value);
        if (invalid) onInvalid(false);
      }}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === "Enter" && !composingKey(event)) commit();
        if (event.key === "Escape") {
          setDraft(value);
          onInvalid(false);
        }
      }}
    />
  );
}

/**
 * The reset button of a row that holds a custom value. While nothing is chosen
 * an invisible copy keeps its place, so the controls beside it do not move
 * when a choice is made or reset.
 */
export function ResetButton({ shown, onReset, marker }: { shown: boolean; onReset: () => void; marker: `data-${string}` }) {
  const { t } = useInterfaceTranslation();
  if (!shown) {
    return (
      <span aria-hidden="true" className="invisible">
        <Button variant="ghost" size="sm" tabIndex={-1} disabled>
          {t("settings.customAppearanceReset")}
        </Button>
      </span>
    );
  }
  return (
    <Button variant="ghost" size="sm" onClick={onReset} {...{ [marker]: "true" }}>
      {t("settings.customAppearanceReset")}
    </Button>
  );
}

/**
 * Background or text color three ways that share one value: a row of palette
 * swatches, the system's picker and a code field. Choosing by any of them
 * moves the other two, and a reset shows only while a color is chosen.
 */
export function ColorRow({ label, row, chosen, shown, presets, pickerLabel, codeLabel, pickerMarker, codeMarker, resetMarker, presetMarker, onChange }: {
  label: string;
  row: string;
  chosen: string | null;
  /** The color drawn now, which the picker and the code start from. */
  shown: string;
  presets: readonly ColorPreset[];
  pickerLabel: string;
  codeLabel: string;
  pickerMarker: `data-${string}`;
  codeMarker: `data-${string}`;
  resetMarker: `data-${string}`;
  /** Each swatch carries this attribute with its token as the value. */
  presetMarker: `data-${string}`;
  onChange: (hex: string | null) => void;
}) {
  const { t } = useInterfaceTranslation();
  const [invalid, setInvalid] = useState(false);
  const swatches = useMemo(() => presets.map((preset) => ({ ...preset, hex: computedCssHex(preset.token) })), [presets]);
  const picked = chosen === null ? undefined : swatches.find((swatch) => swatch.hex === chosen)?.token;
  return (
    <Row
      label={label}
      data-appearance-row={row}
      detail={invalid ? <Note tone="error" data-color-code-invalid="true">{t("settings.colorCodeInvalid")}</Note> : null}
    >
      <RadioGroup
        aria-label={label}
        value={picked ?? ""}
        className="flex items-center gap-xs"
        onValueChange={(token) => {
          const swatch = swatches.find((candidate) => candidate.token === token);
          if (swatch) onChange(swatch.hex);
        }}
      >
        {swatches.map((swatch) => (
          <Hint key={swatch.token} label={t("settings.colorPresetName", { group: label, name: presetName(swatch.token) })}>
            <RadioGroupItem
              value={swatch.token}
              {...{ [presetMarker]: swatch.token }}
              className={`border-0 ${swatch.swatch} ring-1 ring-border data-[state=checked]:ring-2 data-[state=checked]:ring-foreground [&_svg]:hidden`}
            />
          </Hint>
        ))}
      </RadioGroup>
      <ColorPicker aria-label={pickerLabel} {...{ [pickerMarker]: "true" }} value={shown} onChange={(event) => onChange(event.target.value)} />
      <ColorCodeField value={shown} label={codeLabel} marker={codeMarker} invalid={invalid} onCommit={onChange} onInvalid={setInvalid} />
      <ResetButton shown={Boolean(chosen)} onReset={() => onChange(null)} marker={resetMarker} />
    </Row>
  );
}
