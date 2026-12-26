import { createContext, useContext } from "react";
import type { ClaudePromptEntry } from "../../types/claudeChat";
import { agentName, useSessionAgent } from "../claude-session/sessionAgent";

/** What every part of one conversation needs from the pane around it. */
export interface ChatSurface {
  sessionId: string;
  worktreePath: string | null;
  /** Keep this element in place while what it opens grows. */
  hold: (element: Element) => void;
  openFile: ((path: string) => boolean) | undefined;
  resolveFilePath: ((path: string) => string | null) | undefined;
  /** The name above a message, null for the person's own. */
  nameOf: (prompt: Pick<ClaudePromptEntry, "sender" | "unknown_sender">) => string | null;
}

export const ChatSurfaceContext = createContext<ChatSurface>({
  sessionId: "",
  worktreePath: null,
  hold: () => {},
  openFile: undefined,
  resolveFilePath: undefined,
  nameOf: () => null,
});

export const useChatSurface = () => useContext(ChatSurfaceContext);

/** For `{{agent}}` in a text about the one that has this conversation. */
export function useHolderName(): string {
  return agentName(useSessionAgent(useChatSurface().sessionId));
}
