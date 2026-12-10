import { EllipsisIcon } from "lucide-react";
import { useInterfaceTranslation } from "../i18n/client";
import { useShellStore } from "../store";
import { cn } from "../lib/utils";
import { netParentName, type HeldRowChoice } from "../missions";
import type { MissionHeldNode, MissionSafetyNet } from "../snapshot";
import { EntryDropdown, type MenuEntry } from "./entry-menu";
import { Button } from "./ui/button";

// The safety net card's one-press choices (mission-144 E1, E2), the same on
// the map's 내 차례, a Hide Bot thread's mission card, the left list's 내 차례
// row and the phone's mission detail: `Conductor에게 다시 맡기기` for the
// whole card, in the place the Conductor's terminal had, and a `⋯` per held
// row with what the core lists for it, `다시 진행` and `이 단계 빼기`, the
// second turning into `빼기 확인` on its first press and sent only on the
// next. The caller sends the one event a press means; these draw.

/** The safety net's parent told first by the title the window's rows show it with (`netParentName`); none for a thread or an agent not listed. */
export function useNetParentName(net: MissionSafetyNet | null | undefined): string | undefined {
  return useShellStore((s) => netParentName(net, s.agents));
}

/** `size="phone"` draws at the phone's touch size. */
type Size = "desktop" | "phone";

/** The card's `Conductor에게 다시 맡기기`. */
export function NetHandBack({ disabled, onPress, size = "desktop", className }: { disabled: boolean; onPress: () => void; size?: Size; className?: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <Button size={size === "phone" ? "default" : "sm"} variant="secondary" disabled={disabled} onClick={onPress} className={cn(size === "phone" && "min-h-(--size-touch-target)", className)} data-mission-net-choice="hand_back">
      {t("mission.operator.hand_back")}
    </Button>
  );
}

/** A held row's `⋯`, with the row's choices; none drawn while the core lists none for it. */
export function HeldRowMenu({ held, choices, disabled, onChoose, size = "desktop" }: { held: Pick<MissionHeldNode, "key" | "title">; choices: HeldRowChoice[]; disabled: boolean; onChoose: (choice: HeldRowChoice) => void; size?: Size }) {
  const { t } = useInterfaceTranslation();
  if (choices.length === 0) return null;
  const label = t("taskLens.more", { name: held.title });
  const items: MenuEntry<HeldRowChoice>[] = choices.map((choice) =>
    choice === "drop"
      ? { id: "drop", label: t("mission.operator.drop"), confirm: t("mission.operator.dropConfirm"), destructive: true, unavailable: null }
      : { id: "resume", label: t("mission.operator.resume"), unavailable: null },
  );
  return (
    <EntryDropdown
      label={label}
      items={items}
      onSelect={onChoose}
      data-mission-held-menu={held.key}
      trigger={
        <Button variant="row-action" size={size === "phone" ? "icon" : "icon-xs"} aria-label={label} disabled={disabled} className={cn("shrink-0", size === "phone" && "-my-sm size-(--size-touch-target)")} data-mission-held-more={held.key}>
          <EllipsisIcon />
        </Button>
      }
    />
  );
}
