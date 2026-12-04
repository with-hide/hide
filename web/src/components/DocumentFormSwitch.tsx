import { useInterfaceTranslation } from "../i18n/client";
import { Button } from "./ui/button";
import { Hint } from "./ui/tooltip";

/**
 * The one switch between a document's formatted form and its source (`서식 |
 * 원문`): a Markdown document's live editing and its text, an HTML file's page
 * and its text (operator decision 2026-12-04). It names the form shown and
 * turns the same tab to the other one; `unavailable` says why it cannot now.
 */
export function DocumentFormSwitch({
  formatted,
  hint,
  unavailable = null,
  onChange,
}: {
  formatted: boolean;
  hint: string;
  unavailable?: string | null;
  onChange: (formatted: boolean) => void;
}) {
  const { t } = useInterfaceTranslation();
  return (
    <Hint label={unavailable ?? hint}>
      <Button
        variant="ghost"
        size="sm"
        className={formatted ? "text-foreground" : "text-muted-foreground"}
        data-document-form={formatted ? "formatted" : "source"}
        aria-disabled={unavailable !== null}
        onClick={() => {
          if (unavailable === null) onChange(!formatted);
        }}
      >
        {formatted ? t("documents.live") : t("documents.source")}
      </Button>
    </Hint>
  );
}
