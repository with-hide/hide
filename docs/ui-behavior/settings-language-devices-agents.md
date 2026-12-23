# Settings: Language, Devices and Agents

- Code: `web/src/settings/GeneralTab.tsx`, `web/src/settings/DevicesTab.tsx`, `web/src/settings/AgentsTab.tsx`, `web/src/settings/AgentProfiles.tsx`, `web/src/components/agent-profiles.tsx`, `web/src/pairing.ts`, `hided/src/pairing_ssh.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

This guide is kept as pieces under [docs/ui-behavior/settings-language-devices-agents/](settings-language-devices-agents/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/ui-behavior/settings-language-devices-agents.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [Settings › General: Language](settings-language-devices-agents/language.md) | `web/src/settings/GeneralTab.tsx` |
| [Settings › Devices: the list and its rows](settings-language-devices-agents/devices.md) | `web/src/settings/DevicesTab.tsx`, `web/src/settings/DeviceListRow.tsx`, `web/src/settings/rowLines.ts`, `web/src/settings/PairingRows.tsx`, `web/src/pairing.ts`, `web/src/PairingDialogs.tsx` |
| [A device's two ways, over SSH or as a server](settings-language-devices-agents/device-ways.md) | `web/src/settings/DeviceWays.tsx`, `web/src/settings/switchWays.ts`, `hided/src/pairing_ssh.rs` |
| [Add device: a computer with Hide and an SSH server](settings-language-devices-agents/add-device.md) | `web/src/settings/ComputerLink.tsx`, `web/src/settings/AddDevice.tsx`, `web/src/settings/addWay.ts` |
| [A device's ⋯, Connection details and Hide's kit](settings-language-devices-agents/device-menu.md) | `web/src/settings/DeviceRow.tsx`, `web/src/settings/DeviceDetails.tsx` |
| [Settings › Agents](settings-language-devices-agents/agents.md) | `web/src/settings/AgentsTab.tsx`, `web/src/settings/AgentProfiles.tsx`, `web/src/components/agent-profiles.tsx`, `web/src/settings/AddedAgentsGroup.tsx`, `web/src/settings/AddAgentDialog.tsx`, `web/src/addedAgents.ts` |

## Language

Moved to [Settings › General: Language](settings-language-devices-agents/language.md#language).

## Devices

Moved to [Settings › Devices: the list and its rows](settings-language-devices-agents/devices.md#devices).

## How a device is connected

Moved to [A device's two ways, over SSH or as a server](settings-language-devices-agents/device-ways.md#how-a-device-is-connected).

## Add device

Moved to [Add device: a computer with Hide and an SSH server](settings-language-devices-agents/add-device.md#add-device).

## A device's menu, test and kit

Moved to [A device's ⋯, Connection details and Hide's kit](settings-language-devices-agents/device-menu.md#a-devices-menu-test-and-kit).

## Agents

Moved to [Settings › Agents](settings-language-devices-agents/agents.md#agents).
