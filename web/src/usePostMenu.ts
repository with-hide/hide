import { useMemo } from "react";
import type { Actions } from "./actions";
import type { DeskPostMenu } from "./components/desk/post-menu";
import { namedText, quoteOf } from "./deskQuote";
import { hostBridge, revealHost } from "./host";
import { windowDeviceId } from "./screenMachine";
import { localDeviceId } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

/**
 * The menu and the hover tools of a conversation's messages (PRD Hide Bot 2 B12, B14, drawing ⑥), whose box is `box`:
 * `글 복사` puts the words on the clipboard, `인용해 답글` sets the message over that box and gives it the cursor, and a file
 * opens in its default application, shows in the file manager, or gives its path; the files are on the core's machine.
 * `onStart` is there in a bot's lasting conversation alone, where a message starts a thread (contract B6).
 */
export function usePostMenu(box: string, bot: string, actions: Actions, onStart?: (item: number) => void): DeskPostMenu & { bot: string } {
  const devices = useShellStore((s) => s.rest?.navigator?.devices);
  const device = useShellStore((s) => localDeviceId(s.rest));
  return useMemo(() => ({
    bot,
    starts: onStart !== undefined,
    files: { reveal: revealHost(), device, node: windowDeviceId(devices) },
    onPost: (post, action) => {
      if (action === "copy") return void actions.copyText(namedText(post.text, post.mentions), "thread post");
      if (action === "start") return onStart?.(post.item);
      useUiStore.getState().setDeskBox(box, { quote: quoteOf(post.item, post.who, post.at_ms, post.text, post.mentions) });
    },
    onFile: (file, action) => {
      if (action === "copy_path") return void actions.copyText(file.path, "thread file path");
      if (action === "reveal_external") return actions.revealExternal(file.path);
      const bridge = hostBridge();
      if (!bridge) return useShellStore.getState().noteDiagnostic("thread file: no desktop host to open a file");
      bridge.openPath(file.path);
    },
  }), [box, bot, actions, onStart, device, devices]);
}
