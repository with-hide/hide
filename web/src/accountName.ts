// How an account of an agent reads where only its name is given (docs/ui-behavior/agent-panes.md), apart from
// `agentProfiles.ts` so the phone's marks read it without the machines' lists.

import type { TFunction } from "i18next";

/** The built-in profile's id on every machine (`ProfileId::default_profile`), which no other profile can be named. */
export const BUILT_IN_PROFILE = "default";

/** An account as the core names it: a profile's name, or whose sign-in the built-in one is; that one's id where its machine cannot say whose. */
export function accountName(t: TFunction<"translation">, name: string): string {
  return name === BUILT_IN_PROFILE ? t("agentProfiles.builtIn") : name;
}
