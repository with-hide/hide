import { chapter } from "../chapter";
import { CONVERSATION_PANE, CONVERSATION_WORLD, type ConversationModel } from "../worlds/conversation";

export default chapter<ConversationModel>({
  id: "conversation", number: 11, version: 1, since: "1.3.0", world: CONVERSATION_WORLD, preview: "switch",
  steps: [
    { id: "open", quest: true, target: `[data-pane-conversation-toggle="${CONVERSATION_PANE}"]`, command: "desk_terminal", gesture: { click: true }, done: (model) => model.opened },
    { id: "read", target: "[data-pane-conversation]" },
    { id: "input", target: "[data-desk-composer-input]" },
    { id: "back", quest: true, target: `[data-pane-conversation-toggle="${CONVERSATION_PANE}"]`, command: "desk_terminal", gesture: { click: true }, done: (model) => !model.opened },
  ],
});
