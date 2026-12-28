import { forPeople } from "./teamTags";
import type { Turn, TurnBlock } from "./turns";

function blockText(block: TurnBlock): string {
  switch (block.type) {
    case "text":
      return block.entry.text;
    case "note":
      return block.entry.note === "command" ? block.entry.text : "";
    case "answers":
      return block.answers.map(({ question, answer }) => `${question}\n${answer}`).join("\n\n");
    case "work":
    case "tasks":
    case "delivery":
    case "idle":
      return "";
  }
}

/** What was said, by everyone, to copy it. `names` are the people who can be
 *  tagged in it. */
export function conversationText(turns: readonly Turn[], names: readonly string[]): string {
  return turns
    .flatMap((turn) => [turn.prompt?.text ?? "", ...turn.blocks.map(blockText)])
    .map((words) => forPeople(words.trim(), names))
    .filter(Boolean)
    .join("\n\n");
}
