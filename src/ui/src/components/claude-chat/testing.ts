import type {
  ClaudeAsk,
  ClaudeChatChanged,
  ClaudeChatPage,
  ClaudeDeliveryEntry,
  ClaudeIdleEntry,
  ClaudeNoteEntry,
  ClaudePeerEntry,
  ClaudePromptEntry,
  ClaudeTaskEntry,
  ClaudeTextEntry,
  ClaudeThinkingEntry,
  ClaudeToolEntry,
} from "../../types/claudeChat";

/** Builders for tests. */

export const prompt = (id: string, text = id, more?: Partial<ClaudePromptEntry>): ClaudePromptEntry => ({
  id, at_ms: 1000, kind: "prompt", text, images: 0, sender: null, ...more,
});
export const text = (id: string, body = id): ClaudeTextEntry => ({
  id, at_ms: 1000, kind: "text", text: body,
});
export const thinking = (id: string, body = id): ClaudeThinkingEntry => ({
  id, at_ms: 1000, kind: "thinking", text: body,
});
export const tool = (
  id: string,
  name: string,
  input: object = {},
  more?: Partial<ClaudeToolEntry>,
): ClaudeToolEntry => ({
  id, at_ms: 1000, kind: "tool", name, title: "", input: JSON.stringify(input),
  result: "", status: "done", duration_ms: 10, cut: false, ...more,
});
export const note = (id: string, more?: Partial<ClaudeNoteEntry>): ClaudeNoteEntry => ({
  id, at_ms: 1000, kind: "note", note: "turn_end", text: "", duration_ms: null, ...more,
});

export const peer = (id: string, from = "Lead", body = id, more?: Partial<ClaudePeerEntry>): ClaudePeerEntry => ({
  id, at_ms: 1000, kind: "peer", from, text: body, ...more,
});
export const task = (id: string, title = id, status: ClaudeTaskEntry["status"] = "completed"): ClaudeTaskEntry => ({
  id, at_ms: 1000, kind: "task", title, status,
});

export const delivery = (
  id: string,
  state: ClaudeDeliveryEntry["state"],
  session = "web",
  text = "",
): ClaudeDeliveryEntry => ({ id, at_ms: 1000, kind: "delivery", state, session, text });

export const idle = (id: string, more: Partial<ClaudeIdleEntry> = {}): ClaudeIdleEntry => ({
  id, at_ms: 1000, kind: "idle", session: "web", done: true, text: "", ...more,
});

const now = { live: null, ask: null, queued: [], started: true, model: null, effort: null };
export const page = (more: Partial<ClaudeChatPage> = {}): ClaudeChatPage => ({
  epoch: 1, seq: 10, entries: [], has_more: false, ...now, ...more,
});
export const changed = (more: Partial<ClaudeChatChanged> = {}): ClaudeChatChanged => ({
  chat_session_id: "s1", epoch: 1, seq: 11, upserts: [], ...now, ...more,
});
export const question = (more: Partial<ClaudeAsk> = {}): ClaudeAsk => ({
  id: "ask-1",
  at_ms: 1000,
  kind: "question",
  questions: [
    {
      question: "Which database?",
      header: "Database",
      multi_select: false,
      options: [
        { label: "SQLite", description: "One file", preview: null },
        { label: "Postgres", description: "A server", preview: null },
      ],
    },
  ],
  plan: null,
  tool: null,
  detail: null,
  ...more,
});
