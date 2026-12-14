// Older release cards use the "bots" drawing name.
import { ConnectionsScene } from "./connections";
import type { SceneProps } from "./scene";

export function BotsScene({ at }: SceneProps) {
  return <ConnectionsScene at={at} name="bots" />;
}
