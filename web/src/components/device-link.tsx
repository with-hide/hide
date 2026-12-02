import { ServerIcon, TerminalIcon } from "lucide-react";

/** How this Hide reaches another computer: over SSH or WSL alone, or as a server, a paired computer that runs its own Hide. */
export type DeviceLink = "ssh" | "wsl" | "server";

/** The one glyph for it wherever a computer is drawn: a prompt for a login alone, the server glyph for a computer with a Hide of its own. */
export function DeviceLinkGlyph({ link, className }: { link: DeviceLink; className?: string }) {
  const Icon = link === "server" ? ServerIcon : TerminalIcon;
  return <Icon aria-hidden="true" className={className} data-device-link={link} />;
}
