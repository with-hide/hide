import type { Actions } from "../actions";
import { HerdrImportGroup } from "../HerdrImport";
import { AppearanceGroup } from "./AppearanceGroup";
import { OpeningGroup } from "./OpeningGroup";
import { SidebarGroup } from "./SidebarGroup";

export function GeneralTab({ actions }: { actions: Actions }) {
  return (
    <>
      <AppearanceGroup actions={actions} />
      <SidebarGroup actions={actions} />
      <OpeningGroup actions={actions} />
      <HerdrImportGroup actions={actions} />
    </>
  );
}
