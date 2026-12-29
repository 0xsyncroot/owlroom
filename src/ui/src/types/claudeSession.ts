/** The terminal of a Claude Code session, as the machine that runs it
 *  describes it. Mirrors `LiveSession` in the Rust `claude_sessions` module. */

export interface SessionViewer {
  id: string;
  name: string;
  role: string;
  /** Which `--person-…` colour; an older host gives none. */
  color?: number | null;
  /** Stands for them instead of their initials. */
  emoji?: string;
}

/** Viewer id of the window on the machine that runs the session. */
export const LOCAL_VIEWER = "local";

export type ClaudeActivity = "running" | "idle" | "exited";

/** What Claude waits for a person to do. */
export type ClaudeWaitReason = "confirm" | "question" | "plan" | "done" | "failed";

export interface ClaudeWaiting {
  reason: ClaudeWaitReason;
  /** One line: "Bash: npm test" for `confirm`, the question for `question`. */
  detail: string | null;
  since_ms: number;
  /** Claude asks this before it takes messages. */
  at_start?: boolean;
  /** What was wrong with the API key saved in Owlroom, when that is why the
   *  turn failed: its address refuses it, or it is not there any more for
   *  the address this session talks to. */
  key?: "refused" | "gone";
}

export interface ClaudeLastSend {
  viewer: SessionViewer;
  at_ms: number;
}

/** How Claude was opened: without permission questions, in auto mode
 *  because it runs as root, with the person's own settings, or capped. */
export type ClaudePermissionMode = "bypass" | "auto_root" | "cli" | "limited";

/** Who can hold a session. The ids are those of the Rust side. */
export type SessionAgent = "claude" | "codex" | "antigravity";

/** Why a session has to stay with Claude. */
export type SessionAgentBlock =
  | "AGENT_LEADS_SESSIONS"
  | "AGENT_NEEDS_FULL_ACCESS"
  | "AGENT_NEEDS_TRUSTED_CODE";

export interface SessionAgentChoice {
  agent: SessionAgent;
  is_current: boolean;
  installed: boolean;
  blocked: SessionAgentBlock | null;
  /** It said that its usage limit is reached, in whichever session. */
  limited: boolean;
  limited_until_ms: number | null;
}

/** Which agents a session can go to. */
export interface SessionAgents {
  agents: SessionAgentChoice[];
  /** The session left Claude at its usage limit, which ends then. */
  claude_is_back_ms: number | null;
}

/** What the agent of a session has not finished. */
export type SessionAgentBusy = "working" | "asking" | "background";

export interface LiveClaudeSession {
  /** Whose process it is. Missing from an older machine: Claude's. */
  agent?: SessionAgent;
  chat_session_id: string;
  workspace_id: string;
  pty_id: number;
  state: ClaudeActivity;
  shared: boolean;
  /** The size every viewer draws at: the smallest one among them. */
  cols: number;
  rows: number;
  viewers: SessionViewer[];
  /** Ids of the viewers typing right now. */
  typing: string[];
  last_send: ClaudeLastSend | null;
  /** The newest entry of the session's history. Missing from an older host. */
  last_prompt?: LastPrompt | null;
  /** The oldest entry: a session without a title is called by it. Missing
   *  from a host that only knows the newest. */
  first_prompt?: LastPrompt | null;
  /** What other sessions call it: "Lead 2", the name its lead gave it, or
   *  Claude's own name for it once it opened a session. Missing from an older
   *  host, like the next two. */
  claude_name?: string | null;
  is_lead?: boolean;
  parent_session_id?: string | null;
  /** With `exited`: who asked for it, when somebody did. */
  stopped_by?: SessionViewer | null;
  /** With `exited`: what another agent than Claude printed last, when it ended
   *  by itself before it took a message. */
  last_lines?: string | null;
  waiting: ClaudeWaiting | null;
  state_since_ms: number;
  started_at_ms: number;
  /** Missing from a paired machine that doesn't say. */
  permission_mode?: ClaudePermissionMode;
  /** This person is tagged there and hasn't opened it since. */
  tagged?: boolean;
  /** The people Claude or somebody tagged since the last message. */
  waiting_for?: ClaudePerson[];
  /** What runs right now, null when nothing does. Missing from an older
   *  host, which doesn't say. */
  step?: ClaudeStep | null;
  /** Its model service fails, and Claude Code tries again. */
  retry?: ClaudeRetry | null;
  /** What Claude left running at the end of its last turn. Missing when that
   *  is nothing, and from an older host. */
  in_background?: ClaudeInBackground | null;
  /** Its process was ended because nobody used it. It goes on where it was as
   *  soon as somebody opens it or writes to it. */
  resting?: boolean;
}

export interface ClaudeInBackground {
  /** They work, and Claude goes on when they are through. */
  helpers: number;
  /** Such as a development server, which may run for days. */
  commands: number;
}

export interface ClaudeRetry {
  /** In the words of Claude Code: "529 Overloaded". */
  why: string;
  /** "3/10" */
  attempt: string | null;
}

/** A call of a tool that runs. */
export interface ClaudeStep {
  name: string;
  /** As in the chat: "Edit: /a/hub.rs". */
  title: string;
  /** The tool's own words for it, cut. */
  about?: string | null;
  at_ms: number;
  /** How many others run at the same time. */
  more: number;
}

export type ClaudePerson = Pick<SessionViewer, "name" | "role" | "color">;

/** What somebody wrote to Claude in a session, and when. */
export interface SentPrompt {
  id: number;
  sent_at_ms: number;
  /** Empty when the machine that ran the session doesn't know. */
  name: string;
  role: string;
  text: string;
}

/** The newest of them, with the start of its text. */
export interface LastPrompt {
  id: number;
  at_ms: number;
  name: string;
  role: string;
  preview: string;
}

/** What was last sent to one of a workspace's sessions. */
export interface ClaudeLastPrompt {
  workspace_id: string;
  sent_at_ms: number;
  /** Empty when nobody can tell who sent it. */
  name: string;
  role: string;
  text: string;
}

/** A live session as the store keeps it. */
export interface ClaudeSessionEntry extends LiveClaudeSession {
  /** The paired machine that runs it, or null for this one. */
  connectionId: string | null;
}

export interface OpenClaudeSessionReply {
  session: LiveClaudeSession;
  /** False when this call started Claude. */
  reused: boolean;
  /** This window's own id among the viewers. */
  viewer_id?: string;
}

/**
 * Payload of the `claude-session-changed` event. The host sends the whole
 * session; when it stops sharing (for other machines) or nothing runs, only
 * the ids and `shared`. Rust adds the connection a remote payload came over.
 */
export type ClaudeSessionChanged = (
  | LiveClaudeSession
  | { chat_session_id: string; workspace_id: string; shared: boolean; state?: undefined }
) & { remote_connection_id?: string | null };

/** Why the terminal of a session is not on screen any more. */
export type ClaudeSessionEnd =
  /** Claude ended; a null code means it is unknown. `stoppedBy` is set when
   *  another person ended it, `lastLines` when it never took a message. */
  | { kind: "exited"; code: number | null; stoppedBy?: SessionViewer; lastLines?: string }
  /** The other machine stopped sharing the session. */
  | { kind: "unshared" }
  /** The machine that runs the session has a version without it. */
  | { kind: "old-peer" }
  | { kind: "missing-cli" }
  /** Nobody is signed in to Claude where the session runs. */
  | { kind: "signed-out"; isRemote: boolean }
  /** The session belongs to another agent, so it shows the chat. */
  | { kind: "other-agent" }
  | { kind: "error"; message: string };

/** How this person appears to others in a shared session. */
export interface CoworkIdentity {
  name: string;
  role: string;
  /** Empty: their initials stand for them. */
  emoji: string;
  /** The name used while none is saved. */
  machine_name: string;
}
