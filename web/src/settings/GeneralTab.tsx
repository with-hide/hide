import type { Actions } from "../actions";
import { HerdrImportGroup } from "../HerdrImport";
import { AppearanceGroup } from "./AppearanceGroup";
import { OpeningGroup } from "./OpeningGroup";
import { TerminalGroup } from "./TerminalGroup";

export function GeneralTab({ actions }: { actions: Actions }) {
  return (
    <>
      <AppearanceGroup actions={actions} />
      <TerminalGroup actions={actions} />
      <OpeningGroup actions={actions} />
      <HerdrImportGroup actions={actions} />
    </>
  );
}
