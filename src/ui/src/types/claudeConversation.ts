/** A conversation that Claude has saved. Mirrors `Conversation` on the Rust
 *  side. */
export interface Conversation {
  /** Claude's id for it. */
  id: string;
  title: string;
  /** What a person wrote first, when that is not the title already. */
  began_with?: string;
  changed_ms: number;
  /** Claude runs with it in another session of the app. */
  open_in?: { session_id: string; workspace_id: string };
}

/** The one that was written to last comes first. */
export interface Conversations {
  found: Conversation[];
  has_more: boolean;
}

/** A message that Claude can go back to. */
export interface RewindPoint {
  id: string;
  text: string;
  at_ms: number;
}

/** The newest first. */
export interface RewindPoints {
  found: RewindPoint[];
  has_more: boolean;
}

/** What goes back to how it was before the message. */
export type Restore = "talk" | "talk_and_files" | "files";
