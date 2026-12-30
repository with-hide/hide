import type { LucideIcon } from "lucide-react";
import type { ComponentProps, Ref } from "react";
import { cn } from "../lib/utils";
import { Button } from "./ui/button";

/** One way to do what a dialog is for, as a tile: its large icon over its name, and what it takes in a quieter line. The first holds the keyboard. */
export function WayButton({ icon: Icon, label, note, ref, ...props }: { icon: LucideIcon; label: string; note?: string; ref?: Ref<HTMLButtonElement> } & Omit<ComponentProps<typeof Button>, "children">) {
  return (
    <Button ref={ref} variant="secondary" className={cn("h-auto min-w-0 flex-col gap-sm whitespace-normal px-sm py-lg text-center", note && "justify-start")} {...props}>
      <Icon className="size-(--size-icon-lg)" />
      {/* One line in Korean; a longer English name wraps rather than losing its end. */}
      <span className="min-w-0 max-w-full text-balance text-body">{label}</span>
      {note ? <span className="min-w-0 max-w-full text-balance break-keep text-caption font-normal text-muted-foreground">{note}</span> : null}
    </Button>
  );
}
