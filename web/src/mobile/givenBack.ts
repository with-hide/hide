// Mission-115 stop-restore: the words a stop gave back fill the phone's reply box once per giving.
import { listedAgents, sleepTarget, type AgentGroup, type PhoneDevice } from "./protocol";

/**
 * The words a stop gave back that this phone's box took, by agent (`sleepTarget`): the device it is on and the moment
 * they were given. One per agent, let go only on the list's word ([`letGivenBackGo`]), so a giving still published is
 * never taken twice.
 */
const taken = new Map<string, { device: string; at: number }>();

/** Whether words given back to `agent` (on `device`) at `at` are new to this phone, taking them if so: each giving fills the box once. */
export function takeGivenBack(agent: string, device: string, at: number): boolean {
  if (taken.get(agent)?.at === at) return false;
  taken.set(agent, { device, at });
  return true;
}

/**
 * Lets go of the givings taken that the agent list says are over: a listed agent whose turn no longer carries that
 * giving, or an agent its device, connected, no longer lists. Only a whole list says so (`omitted` none); a device not
 * connected, or a list with agents left out, says nothing of the agents it does not show.
 */
export function letGivenBackGo(groups: readonly AgentGroup[], omitted: number, devices: readonly PhoneDevice[]): void {
  if (omitted > 0) return;
  const listed = new Map(listedAgents(groups).map((agent) => [sleepTarget(agent), agent]));
  for (const [agent, giving] of [...taken]) {
    const row = listed.get(agent);
    const over = row
      ? row.turn?.given_back?.at_unix_ms !== giving.at
      : devices.some((device) => device.device_id === giving.device && (device.local || device.connected));
    if (over) taken.delete(agent);
  }
}
