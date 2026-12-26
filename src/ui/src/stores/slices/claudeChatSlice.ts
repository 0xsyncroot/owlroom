import type { StateCreator } from "zustand";
import { EMPTY_CHAT, type ClaudeChatState } from "../../components/claude-chat/chatState";
import type { Pick as QuestionPick } from "../../components/claude-chat/askAnswers";
import {
  DEFAULT_VIEW,
  FRESH_VIEW,
  shownView,
  type ClaudeView,
  type SessionViewState,
} from "../../components/claude-chat/sessionView";
import type { StoredAttachment } from "../../types/chat";
import type { AppState } from "../useAppStore";

/** A message that was sent and that Claude has not taken up yet. */
export interface PendingClaudePrompt {
  id: string;
  text: string;
  /** The last entry of the conversation when it was sent. */
  after: string | null;
  files?: StoredAttachment[];
  /** Until the session has it. */
  sending?: boolean;
}

/** Where a person is in a session. They find it like that when they come back. */
export interface ClaudePlace {
  /** The turn at the top of what they read and its distance from the top; null
   *  at the end, which stays the end. */
  turn: { id: string; top: number } | null;
  /** The last thing in the conversation when they left. */
  newest: string;
  /** Steps and long messages they opened, by entry. */
  opened: string[];
  /** What is selected in the message box, or where the cursor is. */
  selection: [start: number, end: number];
}

/** Chats that show at once when the person comes back. */
const CLOSED_KEPT = 10;

const START: ClaudePlace = { turn: null, newest: "", opened: [], selection: [0, 0] };

/** A command of Claude's own that was sent from the app. */
export interface SentClaudeCommand {
  /** The last entry of the conversation before it. */
  after: string | null;
  /** When it did nothing visible for this long, it opened a menu that only
   *  the terminal shows. */
  menuAfterMs: number;
}

/** How far a person's answer to what Claude asks is. */
export interface AskProgress {
  id: string | null;
  status: "open" | "sending" | "failed" | "over";
  /** Which of several questions shows. Null: the first without an answer. */
  step: number | null;
  picks: Record<number, QuestionPick>;
  /** Answers on their way to the others, by question. */
  sent: Record<number, string>;
}

/** Claude Code sessions shown as a chat, keyed by chat session id. */
export interface ClaudeChatSlice {
  claudeChats: Record<string, ClaudeChatState>;
  claudePendingPrompts: Record<string, PendingClaudePrompt[]>;
  claudeViews: Record<string, SessionViewState>;
  claudePlaces: Record<string, ClaudePlace>;
  claudeAskProgress: Record<string, AskProgress>;
  /** A command that was sent and may open a menu in the terminal. */
  claudeCommands: Record<string, SentClaudeCommand>;
  /** A message failed after the person had left. It is in the box again. */
  claudeNotSent: Record<string, boolean>;
  /** What its machine said about it. */
  claudeNotSentWhy: Record<string, string>;
  /** Claude ended because the person did not trust the folder. */
  claudeTrustRefused: Record<string, boolean>;
  /** The setting "Open sessions as". */
  claudeDefaultView: ClaudeView;

  updateClaudeChat: (
    sessionId: string,
    change: (chat: ClaudeChatState | undefined) => ClaudeChatState,
  ) => void;
  /** The person has left it. Of those not in use only the last ones stay. */
  closeClaudeChat: (
    sessionId: string,
    change: (chat: ClaudeChatState | undefined) => ClaudeChatState,
    inUse: (sessionId: string) => boolean,
  ) => void;
  setClaudePendingPrompts: (sessionId: string, prompts: PendingClaudePrompt[]) => void;
  updateClaudeView: (sessionId: string, change: (view: SessionViewState) => SessionViewState) => void;
  updateClaudePlace: (sessionId: string, change: Partial<ClaudePlace>) => void;
  setClaudeAskProgress: (sessionId: string, progress: AskProgress) => void;
  setClaudeNotSent: (sessionId: string, notSent: boolean, why?: string) => void;
  setClaudeCommand: (sessionId: string, command: SentClaudeCommand | null) => void;
  setClaudeTrustRefused: (sessionId: string, refused: boolean) => void;
  setClaudeDefaultView: (view: ClaudeView) => void;
}

export const createClaudeChatSlice: StateCreator<AppState, [], [], ClaudeChatSlice> = (set) => ({
  claudeChats: {},
  claudePendingPrompts: {},
  claudePlaces: {},
  claudeAskProgress: {},
  claudeNotSent: {},
  claudeNotSentWhy: {},
  claudeCommands: {},
  claudeViews: {},
  claudeTrustRefused: {},
  claudeDefaultView: DEFAULT_VIEW,

  updateClaudeChat: (sessionId, change) =>
    set((s) => {
      const before = s.claudeChats[sessionId];
      const after = change(before);
      return before === after ? s : { claudeChats: { ...s.claudeChats, [sessionId]: after } };
    }),

  closeClaudeChat: (sessionId, change, inUse) =>
    set((s) => {
      const { [sessionId]: chat, ...others } = s.claudeChats;
      // The last one closed is the last one in the record.
      const left = change(chat);
      // Nothing came before the person went on: nothing to keep.
      const known = left.status === "ready" || left.status === "missing" || left.entries.length > 0;
      const claudeChats = known ? { ...others, [sessionId]: left } : others;
      const closed = Object.keys(claudeChats).filter(
        // One without a chat is known to have none, and small.
        (id) => !inUse(id) && claudeChats[id].status !== "missing",
      );
      for (const id of closed.slice(0, -CLOSED_KEPT)) delete claudeChats[id];
      return { claudeChats };
    }),

  setClaudePendingPrompts: (sessionId, prompts) =>
    set((s) => ({ claudePendingPrompts: { ...s.claudePendingPrompts, [sessionId]: prompts } })),

  updateClaudePlace: (sessionId, change) =>
    set((s) => ({
      claudePlaces: {
        ...s.claudePlaces,
        [sessionId]: { ...START, ...s.claudePlaces[sessionId], ...change },
      },
    })),

  setClaudeAskProgress: (sessionId, progress) =>
    set((s) => ({ claudeAskProgress: { ...s.claudeAskProgress, [sessionId]: progress } })),

  setClaudeNotSent: (sessionId, notSent, why = "") =>
    set((s) =>
      (s.claudeNotSent[sessionId] ?? false) === notSent && (s.claudeNotSentWhy[sessionId] ?? "") === why
        ? s
        : {
            claudeNotSent: { ...s.claudeNotSent, [sessionId]: notSent },
            claudeNotSentWhy: { ...s.claudeNotSentWhy, [sessionId]: why },
          },
    ),

  setClaudeCommand: (sessionId, command) =>
    set((s) => {
      const { [sessionId]: _, ...others } = s.claudeCommands;
      return { claudeCommands: command ? { ...others, [sessionId]: command } : others };
    }),

  updateClaudeView: (sessionId, change) =>
    set((s) => {
      const before = s.claudeViews[sessionId] ?? FRESH_VIEW;
      const after = change(before);
      return before === after ? s : { claudeViews: { ...s.claudeViews, [sessionId]: after } };
    }),

  setClaudeTrustRefused: (sessionId, refused) =>
    set((s) =>
      !!s.claudeTrustRefused[sessionId] === refused
        ? s
        : { claudeTrustRefused: { ...s.claudeTrustRefused, [sessionId]: refused } },
    ),

  setClaudeDefaultView: (claudeDefaultView) => set({ claudeDefaultView }),
});

export const selectClaudeChat =
  (sessionId: string) =>
  (s: AppState): ClaudeChatState =>
    s.claudeChats[sessionId] ?? EMPTY_CHAT;

export const selectClaudeView =
  (sessionId: string) =>
  (s: AppState): ClaudeView =>
    s.claudeChats[sessionId]?.status === "missing"
      ? "terminal"
      : shownView(s.claudeViews[sessionId] ?? FRESH_VIEW, s.claudeDefaultView);

/** What `clearRemoteData` removes when a paired machine disconnects. */
export function clearedClaudeChats(
  s: AppState,
  connectionId: string,
): Pick<ClaudeChatSlice, "claudeChats" | "claudePendingPrompts" | "claudeViews"> {
  const gone = new Set(
    s.workspaces
      .filter((w) => w.remote_connection_id === connectionId)
      .flatMap((w) => (s.sessionsByWorkspace[w.id] ?? []).map((session) => session.id)),
  );
  const kept = <T,>(record: Record<string, T>): Record<string, T> =>
    Object.fromEntries(Object.entries(record).filter(([id]) => !gone.has(id)));
  return {
    claudeChats: kept(s.claudeChats),
    claudePendingPrompts: kept(s.claudePendingPrompts),
    claudeViews: kept(s.claudeViews),
  };
}

/** What is known of the chats of these sessions, dropped with them. */
export function withoutClaudeChats(s: AppState, sessionIds: readonly string[]) {
  const without = <T>(record: Record<string, T>): Record<string, T> => {
    const gone = sessionIds.filter((id) => id in record);
    if (gone.length === 0) return record;
    const left = { ...record };
    for (const id of gone) delete left[id];
    return left;
  };
  return {
    claudeChats: without(s.claudeChats),
    claudePendingPrompts: without(s.claudePendingPrompts),
    claudeViews: without(s.claudeViews),
    claudePlaces: without(s.claudePlaces),
    claudeAskProgress: without(s.claudeAskProgress),
    claudeNotSent: without(s.claudeNotSent),
    claudeNotSentWhy: without(s.claudeNotSentWhy),
    claudeCommands: without(s.claudeCommands),
  };
}
