/** What happened in a session and who did it, as the machine that runs it
 *  recorded it. Mirrors `Activity` on the Rust side. */
export const ACTIVITY_KINDS = [
  "message",
  "tag",
  "answer",
  "plan_approved",
  "plan_sent_back",
  "allowed",
  "denied",
  "turn_stopped",
  "session_stopped",
  "message_taken_back",
  "rewind",
  "mode",
  "remote_on",
  "remote_off",
  "joined",
  "left",
  "opened_session",
] as const;

export type ActivityKind = (typeof ACTIVITY_KINDS)[number];

export interface ActivityPerson {
  name: string;
  /** As it was at that moment. */
  role: string;
  color?: number | null;
  /** Did it at the machine that runs the session. */
  from_host: boolean;
}

export interface Activity {
  id: string;
  chat_session_id: string;
  session_name: string;
  at_ms: number;
  /** Null when nobody knows who it was. */
  who: ActivityPerson | null;
  /** One of `ACTIVITY_KINDS`; a newer host may send others. */
  kind: string;
  text: string;
  detail: string | null;
  /** Claude's own id of the message it belongs to. */
  prompt_id: string | null;
  /** Through which pairing it came. Only for sessions of this computer, and
   *  missing for the person here, for Claude and in older entries. */
  pairing?: string;
}

export interface ActivityPage {
  /** Oldest first. */
  entries: Activity[];
  /** There are entries before the first one. */
  more: boolean;
}

/** Payload of the `claude-session-activity` event. */
export interface ActivityAdded {
  chat_session_id: string;
  entry: Activity;
  remote_connection_id?: string | null;
}
