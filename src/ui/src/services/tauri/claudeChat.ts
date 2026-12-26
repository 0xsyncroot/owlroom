import { invoke } from "@tauri-apps/api/core";
import type { ClaudeAskAnswer, ClaudeChatPage, ClaudeOlderEntries } from "../../types/claudeChat";
import { viaSession } from "./remoteRouting";

/** Get the end of a Claude session's conversation and, until
 *  `leaveClaudeChat` with the same `opening`, a `claude-session-chat` event
 *  for each change. Every call needs an `opening` of its own. */
export function openClaudeChat(
  sessionId: string,
  limit: number,
  opening: string,
): Promise<ClaudeChatPage> {
  // Of the text Claude is writing, events say what was added: see `takeEvent`.
  const only_added = true;
  return viaSession(sessionId, "open_claude_chat", { limit, opening, only_added }, () =>
    invoke("open_claude_chat", { chatSessionId: sessionId, limit, opening, onlyAdded: only_added }),
  );
}

export function loadClaudeChat(
  sessionId: string,
  epoch: number,
  before: string,
  limit: number,
): Promise<ClaudeOlderEntries> {
  return viaSession(sessionId, "load_claude_chat", { epoch, before, limit }, () =>
    invoke("load_claude_chat", { chatSessionId: sessionId, epoch, before, limit }),
  );
}

export function leaveClaudeChat(sessionId: string, opening: string): Promise<void> {
  return viaSession(sessionId, "leave_claude_chat", { opening }, () =>
    invoke("leave_claude_chat", { chatSessionId: sessionId, opening }),
  );
}

export function answerClaudeAsk(
  sessionId: string,
  askId: string,
  answer: ClaudeAskAnswer,
): Promise<void> {
  return viaSession(sessionId, "answer_claude_ask", { ask_id: askId, answer }, () =>
    invoke("answer_claude_ask", { chatSessionId: sessionId, askId, answer }),
  );
}

/** Answer one of several questions. Everybody sees it, and Claude gets all
 *  answers with the last one. `change`: over an answer that is there. */
export function giveClaudeAnswer(
  sessionId: string,
  askId: string,
  question: number,
  answer: string,
  change: boolean,
): Promise<void> {
  const given = { question, answer, change };
  return viaSession(sessionId, "give_claude_answer", { ask_id: askId, ...given }, () =>
    invoke("give_claude_answer", { chatSessionId: sessionId, askId, ...given }),
  );
}

/** Choose one of the options of a start question. Rejects with
 *  `QUESTION_CHANGED`, and confirms nothing, when it isn't on screen anymore. */
export function answerClaudeQuestion(
  sessionId: string,
  questionId: string,
  option: string,
): Promise<void> {
  return viaSession(sessionId, "answer_claude_question", { question_id: questionId, option }, () =>
    invoke("answer_claude_question", { chatSessionId: sessionId, questionId, option }),
  );
}

/** Take a message out of Claude's queue. `not_sent`: others that waited too
 *  and did not get back into it. */
export function takeBackClaudeMessage(
  sessionId: string,
  text: string,
): Promise<{ text: string; not_sent: string[] }> {
  return viaSession(sessionId, "take_back_claude_message", { text }, () =>
    invoke("take_back_claude_message", { chatSessionId: sessionId, text }),
  );
}

/** One of Claude's own modes, such as `acceptEdits`. */
export function setClaudePermissionMode(sessionId: string, mode: string): Promise<void> {
  return viaSession(sessionId, "set_claude_permission_mode", { mode }, () =>
    invoke("set_claude_permission_mode", { chatSessionId: sessionId, mode }),
  );
}

/** A picture of a message, out of Claude's own record. */
export function loadClaudeChatFile(
  sessionId: string,
  entryId: string,
  index: number,
): Promise<{ media_type: string; data_base64: string }> {
  return viaSession(sessionId, "load_claude_chat_file", { entry_id: entryId, index }, () =>
    invoke("load_claude_chat_file", { chatSessionId: sessionId, entryId, index }),
  );
}
