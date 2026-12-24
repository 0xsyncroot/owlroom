import type { ClaudeSessionEntry } from "../../types/claudeSession";

/** A live session for tests. */
export function makeEntry(overrides: Partial<ClaudeSessionEntry> = {}): ClaudeSessionEntry {
  return {
    chat_session_id: "s1",
    workspace_id: "w1",
    pty_id: 7,
    state: "idle",
    shared: false,
    cols: 80,
    rows: 24,
    viewers: [{ id: "local", name: "Minh", role: "Dev" }],
    typing: [],
    last_send: null,
    waiting: null,
    state_since_ms: 0,
    started_at_ms: 0,
    connectionId: null,
    ...overrides,
  };
}
