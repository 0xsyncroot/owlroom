/** What a Claude session has running in the background and the files it wrote.
 *  Mirrors the Rust side. */
export interface ClaudeTask {
  id: string;
  kind: "agent" | "command";
  title: string;
  started_ms: number;
  ended_ms: number | null;
  status: "running" | "completed" | "failed" | "stopped";
  /** Its place in the conversation. */
  entry_id: string | null;
}

export interface ClaudeOverviewFile {
  path: string;
  at_ms: number;
}

export interface ClaudeOverview {
  /** All that run, and the last ones that finished. */
  tasks: ClaudeTask[];
  finished: number;
  failed: number;
  files: ClaudeOverviewFile[];
}

/** Payload of the `claude-session-overview` event. */
export interface ClaudeOverviewChanged extends ClaudeOverview {
  chat_session_id: string;
  remote_connection_id?: string | null;
}
