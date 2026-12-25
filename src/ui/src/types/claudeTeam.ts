/** The people on a machine whose sessions are shared, as that machine tells.
 *  Mirrors `TeamMember` on the Rust side. */
export interface TeamPlace {
  chat_session_id: string;
  workspace_id: string;
  state: "typing" | "looking";
}

export interface TeamMember {
  id: string;
  name: string;
  role: string;
  /** Which `--person-…` colour. Null when the machine gives none. */
  color: number | null;
  /** Stands for them instead of their initials. */
  emoji?: string;
  is_host: boolean;
  is_you: boolean;
  /** They joined and aren't connected now. Missing from older machines, which
   *  tell only who is connected. */
  is_away?: boolean;
  /** Connected, and not at their computer now. */
  is_idle?: boolean;
  /** Empty: connected, but not in a session. */
  sessions: TeamPlace[];
}

/** What somebody is called where they work with others. */
export interface Person {
  name: string;
  role: string;
  /** Empty: their initials stand for them. */
  emoji: string;
}

/** Payload of the `claude-team` event: always the whole list. */
export interface TeamChanged {
  connection_id: string | null;
  members: TeamMember[];
}

/** Payload of the `claude-session-tagged` event: this person was tagged. */
export interface SessionTagged {
  chat_session_id: string;
  workspace_id: string;
  connection_id: string | null;
  /** Null when Claude asks. */
  by: { name: string; color?: number | null } | null;
  /** The first line of it. */
  text: string;
}
