import { invoke } from "@tauri-apps/api/core";
import type { ClaudeInstructions, ClaudeNotes, InstructionFile, Whose } from "../../types/claudeNotes";
import { viaSession } from "./remoteRouting";

/** The files Claude reads when it starts in a session. */
export function getClaudeInstructions(chatSessionId: string): Promise<ClaudeInstructions> {
  return viaSession<ClaudeInstructions>(chatSessionId, "get_claude_instructions", {}, () =>
    invoke("get_claude_instructions", { chatSessionId }),
  );
}

// -- Only the machine itself does these. --

/** Rejects when the file is not the one that `stamp` names any more. */
export function saveClaudeInstructions(
  chatSessionId: string,
  whose: Whose,
  text: string,
  stamp: string | null,
): Promise<InstructionFile> {
  return invoke("save_claude_instructions", { chatSessionId, whose, text, stamp });
}

/** What Claude saved about the project by itself. */
export function listClaudeNotes(chatSessionId: string): Promise<ClaudeNotes> {
  return invoke("list_claude_notes", { chatSessionId });
}
