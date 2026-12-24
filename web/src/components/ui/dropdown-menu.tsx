import { DropdownMenu as DropdownMenuPrimitive } from "radix-ui";
import { CheckIcon, ChevronRightIcon, CircleIcon } from "lucide-react";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "../../lib/utils";
import { useLayerOpen } from "./layer";
import { menuCheckRow, menuCheckSlot, menuContent, menuHeight, menuItem, menuLabel, menuSeparator, menuShortcut, menuTrailing } from "./menu-styles";
import { useFloatingSurface } from "./floating-surface";

/** Radix's menu root, with its open state joined to the shell's Escape layers. */
function DropdownMenu({ open, defaultOpen, onOpenChange, ...props }: ComponentProps<typeof DropdownMenuPrimitive.Root>) {
  const [current, change] = useLayerOpen(open, defaultOpen, onOpenChange);
  return <DropdownMenuPrimitive.Root data-slot="dropdown-menu" open={current} onOpenChange={change} {...props} />;
}

function DropdownMenuTrigger(props: ComponentProps<typeof DropdownMenuPrimitive.Trigger>) {
  return <DropdownMenuPrimitive.Trigger data-slot="dropdown-menu-trigger" {...props} />;
}

/** Leaves the keyboard in the text field it is in, whose on-screen keys would otherwise go down and move the menu as it opens, or as a row is pressed. */
const keepField = (event: { preventDefault: () => void }) => {
  if (document.activeElement instanceof HTMLTextAreaElement || document.activeElement instanceof HTMLInputElement) event.preventDefault();
};
/** Radix's menu takes the open's focus event but leaves it out of its content's type. */
const KEEPS_FIELD = { onOpenAutoFocus: keepField, onMouseDown: keepField, onCloseAutoFocus: keepField } as Pick<ComponentProps<typeof DropdownMenuPrimitive.Content>, "onMouseDown" | "onCloseAutoFocus">;

/** `keepsField` is for a menu under a field being written on a phone: the field keeps the keyboard while the menu is open and after. */
function DropdownMenuContent({ className, sideOffset = 4, keepsField = false, ...props }: ComponentProps<typeof DropdownMenuPrimitive.Content> & { keepsField?: boolean }) {
  return (
    <DropdownMenuPrimitive.Portal>
      <DropdownMenuPrimitive.Content data-slot="dropdown-menu-content" sideOffset={sideOffset} className={cn(menuContent, menuHeight, useFloatingSurface(), className)} {...(keepsField ? KEEPS_FIELD : {})} {...props} />
    </DropdownMenuPrimitive.Portal>
  );
}

function DropdownMenuGroup(props: ComponentProps<typeof DropdownMenuPrimitive.Group>) {
  return <DropdownMenuPrimitive.Group data-slot="dropdown-menu-group" {...props} />;
}

function DropdownMenuItem({
  className,
  inset,
  variant = "default",
  trailing,
  children,
  ...props
}: ComponentProps<typeof DropdownMenuPrimitive.Item> & { inset?: boolean; variant?: "default" | "destructive"; trailing?: ReactNode }) {
  return (
    <DropdownMenuPrimitive.Item data-slot="dropdown-menu-item" data-inset={inset} data-variant={variant} className={cn(menuItem, className)} {...props}>
      {children}
      {trailing === undefined ? null : <span className={menuTrailing} data-slot="dropdown-menu-item-trailing">{trailing}</span>}
    </DropdownMenuPrimitive.Item>
  );
}

/**
 * A menu row that turns a choice on or off. `indicator="check"` marks it on
 * with a check alone, as a menu does; `"box"` draws the `Checkbox` square
 * empty while off, for a choice inside a card of the menu that reads as a
 * form's (Help's update box).
 */
function DropdownMenuCheckboxItem({ className, children, checked, indicator = "check", ...props }: ComponentProps<typeof DropdownMenuPrimitive.CheckboxItem> & { indicator?: "check" | "box" }) {
  return (
    <DropdownMenuPrimitive.CheckboxItem data-slot="dropdown-menu-checkbox-item" className={cn(menuItem, "group/menu-check pl-xl", className)} checked={checked} {...props}>
      <span className="pointer-events-none absolute left-sm flex size-(--size-icon) items-center justify-center">
        {indicator === "box" ? (
          <span
            aria-hidden="true"
            className="flex size-(--size-checkbox) items-center justify-center rounded-xs border border-input bg-background text-primary-foreground group-data-[state=checked]/menu-check:border-primary group-data-[state=checked]/menu-check:bg-primary"
          >
            <CheckIcon className="hidden size-(--size-icon-sm) group-data-[state=checked]/menu-check:block" />
          </span>
        ) : (
          <DropdownMenuPrimitive.ItemIndicator>
            <CheckIcon className="size-(--size-icon-sm)" />
          </DropdownMenuPrimitive.ItemIndicator>
        )}
      </span>
      {children}
    </DropdownMenuPrimitive.CheckboxItem>
  );
}

function DropdownMenuRadioGroup(props: ComponentProps<typeof DropdownMenuPrimitive.RadioGroup>) {
  return <DropdownMenuPrimitive.RadioGroup data-slot="dropdown-menu-radio-group" {...props} />;
}

/**
 * A choice among a few: a dot marks the chosen row. `indicator="check"` draws it as a `Select`'s item instead, the
 * chosen row ending in a check and `trailing` the words before it, for a menu that picks what a select picks elsewhere
 * (a bot box's agent menu, as the start panel's).
 */
function DropdownMenuRadioItem({ className, children, indicator = "dot", trailing, ...props }: ComponentProps<typeof DropdownMenuPrimitive.RadioItem> & { indicator?: "dot" | "check"; trailing?: ReactNode }) {
  if (indicator === "check") {
    return (
      <DropdownMenuPrimitive.RadioItem data-slot="dropdown-menu-radio-item" className={cn(menuItem, menuCheckRow, className)} {...props}>
        <span className={menuCheckSlot}>
          <DropdownMenuPrimitive.ItemIndicator>
            <CheckIcon className="size-(--size-icon-sm)" />
          </DropdownMenuPrimitive.ItemIndicator>
        </span>
        {children}
        {trailing === undefined ? null : <span className={menuTrailing} data-slot="dropdown-menu-item-trailing">{trailing}</span>}
      </DropdownMenuPrimitive.RadioItem>
    );
  }
  return (
    <DropdownMenuPrimitive.RadioItem data-slot="dropdown-menu-radio-item" className={cn(menuItem, "pl-xl", className)} {...props}>
      <span className="pointer-events-none absolute left-sm flex size-(--size-icon) items-center justify-center">
        <DropdownMenuPrimitive.ItemIndicator>
          <CircleIcon className="size-(--size-icon-sm) fill-current" />
        </DropdownMenuPrimitive.ItemIndicator>
      </span>
      {children}
      {trailing === undefined ? null : <span className={menuTrailing} data-slot="dropdown-menu-item-trailing">{trailing}</span>}
    </DropdownMenuPrimitive.RadioItem>
  );
}

function DropdownMenuLabel({ className, inset, ...props }: ComponentProps<typeof DropdownMenuPrimitive.Label> & { inset?: boolean }) {
  return <DropdownMenuPrimitive.Label data-slot="dropdown-menu-label" data-inset={inset} className={cn(menuLabel, className)} {...props} />;
}

function DropdownMenuSeparator({ className, ...props }: ComponentProps<typeof DropdownMenuPrimitive.Separator>) {
  return <DropdownMenuPrimitive.Separator data-slot="dropdown-menu-separator" className={cn(menuSeparator, className)} {...props} />;
}

function DropdownMenuShortcut({ className, ...props }: ComponentProps<"span">) {
  return <span data-slot="dropdown-menu-shortcut" className={cn(menuShortcut, className)} {...props} />;
}

function DropdownMenuSub(props: ComponentProps<typeof DropdownMenuPrimitive.Sub>) {
  return <DropdownMenuPrimitive.Sub data-slot="dropdown-menu-sub" {...props} />;
}

function DropdownMenuSubTrigger({ className, inset, children, ...props }: ComponentProps<typeof DropdownMenuPrimitive.SubTrigger> & { inset?: boolean }) {
  return (
    <DropdownMenuPrimitive.SubTrigger data-slot="dropdown-menu-sub-trigger" data-inset={inset} className={cn(menuItem, "data-[state=open]:bg-accent", className)} {...props}>
      {children}
      <ChevronRightIcon className="ml-auto" />
    </DropdownMenuPrimitive.SubTrigger>
  );
}

function DropdownMenuSubContent({ className, ...props }: ComponentProps<typeof DropdownMenuPrimitive.SubContent>) {
  return <DropdownMenuPrimitive.SubContent data-slot="dropdown-menu-sub-content" className={cn(menuContent, menuHeight, useFloatingSurface(), className)} {...props} />;
}

export {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuCheckboxItem,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuShortcut,
  DropdownMenuSub,
  DropdownMenuSubTrigger,
  DropdownMenuSubContent,
};
