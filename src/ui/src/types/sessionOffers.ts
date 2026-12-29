import type { SessionAgent } from "./claudeSession";

/** One model that a session can change to, as its own program names it. */
export interface ModelOffer {
  /** What the program takes for it, as in `/model opus`. */
  value: string;
  /** The model behind it, as the conversation names it. */
  id: string;
  /** With its version: "Opus 5.6". */
  name: string;
  description: string | null;
  /** The one without a choice. */
  is_default: boolean;
  /** The program puts newer ones first. */
  older: boolean;
  /** How much it can think, from little to much. */
  efforts: string[];
}

export interface ModelChoice {
  model: string | null;
  effort: string | null;
}

/** The answer of `get_session_models`. */
export interface SessionModels {
  agent: SessionAgent;
  models: ModelOffer[];
  /** What the person's own settings of the program say. */
  usual: ModelChoice;
  /** What was chosen for this session. Nothing for Claude, which keeps that
   *  itself. */
  chosen: ModelChoice;
}

/** What Claude's commands run in, on Windows. */
export interface CommandShell {
  is_git_bash: boolean;
  /** The `bash.exe`. */
  program: string | null;
  git_is_missing: boolean;
}

export type ServerScope = "everywhere" | "project" | "project_own" | "account" | "plugin" | "session";

export type ServerState = "connected" | "pending" | "needs_sign_in" | "failed" | "off" | "unknown";

/** One MCP server, as the program of the session sees it. */
export interface ServerSeen {
  name: string;
  kind: "web" | "this_computer";
  scope: ServerScope;
  state: ServerState;
  /** Null while it is not connected. */
  tools: number | null;
  error: string | null;
  /** The program that it is, or its site. */
  runs: string | null;
}
