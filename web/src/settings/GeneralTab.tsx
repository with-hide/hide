import type { Actions } from "../actions";
import { HerdrImportGroup } from "../HerdrImport";
import { AppearanceGroup } from "./AppearanceGroup";
import { OpeningGroup } from "./OpeningGroup";

export function GeneralTab({ actions }: { actions: Actions }) {
  return (
    <>
      <AppearanceGroup actions={actions} />
      <OpeningGroup actions={actions} />
      <HerdrImportGroup actions={actions} />
    </>
  );
}
