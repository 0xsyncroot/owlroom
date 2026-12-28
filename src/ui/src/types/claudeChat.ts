/** What Claude Code reports about a session, for showing it as a chat. The
 *  real `claude` runs in a terminal; this is only its record. Mirrors the
 *  Rust side. */

export interface ClaudeChatSender {
  name: string;
  role: string | null;
}

interface EntryBase {
  id: string;
  at_ms: number;
}

/** A file that went with a message. */
export interface ClaudePromptFile {
  /** Its place in the message, for `load_claude_chat_file`. */
  index: number;
  name: string;
  kind: "image" | "file";
  media_type: string | null;
  /** The 3 of `[Image #3]`, as texts name it. Null when it isn't known. */
  number?: number | null;
}

export interface ClaudePromptEntry extends EntryBase {
  kind: "prompt";
  /** What was typed, without how the files were handed to Claude. */
  text: string;
  images: number;
  /** An older host only counts the pictures. */
  files?: ClaudePromptFile[];
  /** Null when it was sent on the machine that runs the session. */
  sender: ClaudeChatSender | null;
  /** Someone on another machine sent it, but not who. */
  unknown_sender?: boolean;
  /** Claude's own id of the message. Not known of one that was sent while
   *  Claude was working. */
  prompt_id?: string | null;
}

/** What another Claude session wrote to this one. */
export interface ClaudePeerEntry extends EntryBase {
  kind: "peer";
  from: string;
  text: string;
  /** From a subagent of this session. */
  agent?: boolean;
  /** The session of ours that sent it, when this person may see it. */
  session_id?: string | null;
}

/** Something that ran in the background is over. */
export interface ClaudeTaskEntry extends EntryBase {
  kind: "task";
  title: string;
  status: "completed" | "failed" | "stopped";
}

export interface ClaudeTextEntry extends EntryBase {
  kind: "text";
  /** Markdown. */
  text: string;
}

export interface ClaudeThinkingEntry extends EntryBase {
  kind: "thinking";
  text: string;
}

export interface ClaudeToolEntry extends EntryBase {
  kind: "tool";
  name: string;
  title: string;
  /** JSON, not complete when `cut`. */
  input: string;
  result: string | null;
  status: "running" | "done" | "failed";
  duration_ms: number | null;
  /** The input or the result was shortened. */
  cut: boolean;
}

/** `agent`: another agent goes on from there. The text is its id. */
export type ClaudeNote = "compacted" | "interrupted" | "error" | "command" | "turn_end" | "agent";

export interface ClaudeNoteEntry extends EntryBase {
  kind: "note";
  note: ClaudeNote;
  text: string;
  duration_ms: number | null;
}

/** What became of a message between two sessions. `asks`: one for this
 *  session that somebody has to allow first. */
export type ClaudeDeliveryState = "held" | "released" | "denied" | "lost" | "asks";

export interface ClaudeDeliveryEntry extends EntryBase {
  kind: "delivery";
  state: ClaudeDeliveryState;
  /** The other session. Empty when it isn't known. */
  session: string;
  /** Claude Code's words on why it was lost, or how the message begins. */
  text: string;
}

/** Another session is done with its turn, and Claude had asked to be told. */
export interface ClaudeIdleEntry extends EntryBase {
  kind: "idle";
  /** The other session. Empty when it isn't known. */
  session: string;
  /** False when it ended, or when nobody can tell any more. */
  done: boolean;
  /** What it said last. */
  text: string;
}

export type ClaudeChatEntry =
  | ClaudePromptEntry
  | ClaudePeerEntry
  | ClaudeTaskEntry
  | ClaudeTextEntry
  | ClaudeThinkingEntry
  | ClaudeToolEntry
  | ClaudeNoteEntry
  | ClaudeDeliveryEntry
  | ClaudeIdleEntry;

/** A message that waits until Claude takes it. */
export interface ClaudeQueued {
  text: string;
  /** The Claude session that sent it, null for a person's. */
  from: string | null;
  /** From a subagent of this session. */
  agent?: boolean;
  /** The viewer who sent it. Missing when it was typed in the terminal, and
   *  on an older machine. */
  by?: string;
  /** Missing for a person at the machine that runs the session. */
  sender?: ClaudeChatSender | null;
}

/** A message that a person has sent and that has not reached Claude yet. */
export interface ClaudeComing {
  /** The viewer who sent it. */
  by: string;
  /** The beginning of a long one. */
  text: string;
  images: number;
  /** The names of the other files. */
  files: string[];
  /** Null for a person at the machine that runs the session. */
  sender: ClaudeChatSender | null;
  /** Why it waits. It may be taken back until that is over. Missing while it
   *  goes in, and on an older machine. */
  held?: ClaudeHeld;
}

/** `turn`: others go first, or it takes longer than usual. */
export type ClaudeHeld = "turn" | "question" | "typing" | "starting" | "busy";

/** The text Claude is writing right now. */
export interface ClaudeLiveText {
  message_id: string;
  text: string;
}

/** The same in an event. */
export interface ClaudeLiveChange extends ClaudeLiveText {
  /** `text` is only what comes after this much of the text that was there.
   *  Missing when `text` is all of it, as always from an older machine. */
  after?: number;
}

export interface ClaudeAskOption {
  label: string;
  description: string;
  preview: string | null;
}

export interface ClaudeAskQuestion {
  question: string;
  header: string;
  multi_select: boolean;
  options: ClaudeAskOption[];
}

/** Somebody's answer to one of several questions. */
export interface ClaudeGivenAnswer {
  /** Its place among the questions. */
  question: number;
  answer: string;
  name: string;
  role: string;
  color: number | null;
}

/** What Claude waits for, when it can be answered outside its terminal. */
export interface ClaudeAsk {
  id: string;
  at_ms: number;
  kind: "question" | "plan" | "confirm";
  questions: ClaudeAskQuestion[];
  /** Which of several questions have an answer already, from anybody. Missing
   *  on an older machine: that one takes all answers at once. */
  given?: ClaudeGivenAnswer[];
  /** Markdown, for "plan". */
  plan: string | null;
  tool: string | null;
  detail: string | null;
  /** The whole input of `tool` as JSON; missing on an older machine. */
  input?: string | null;
  /** `input` or `detail` is shorter than what Claude wants to do. */
  cut?: boolean;
}

export type ClaudeAskAnswer =
  /** Several choices as "A, B", or the person's own words. */
  | { type: "answers"; answers: Record<string, string> }
  | { type: "allow" }
  | { type: "deny"; message?: string };

/** One of the lists Claude Code shows before its input box is there, or after
 *  a command like `/add-dir`. The words are its own. */
export interface ClaudeStartQuestion {
  id: string;
  kind: "trust" | "other";
  title: string;
  lines: string[];
  path: string | null;
  options: string[];
}

export interface ClaudeContextPart {
  name: string;
  /** Where it comes from, such as the path of a memory file. */
  about?: string;
  tokens: number;
}

/** What Claude Code's own `/context` said. */
export interface ClaudeContextReport {
  at_ms: number;
  model: string;
  used: number;
  limit: number;
  /** In its order, the free space and the buffer among them. */
  parts: ClaudeContextPart[];
  lists: { name: string; items: ClaudeContextPart[] }[];
}

/** How full the conversation is. Null where Claude Code has not told it. */
export interface ClaudeContextUse {
  used: number | null;
  /** Where Claude Code compacts. */
  limit: number | null;
  reported_at_ms: number | null;
  /** Only sent when it is new: see `takeContext`. */
  report?: ClaudeContextReport;
}

/** The last answer said that the usage limit is reached. */
export interface ClaudeLimit {
  /** When it ends, if it said so. */
  until_ms?: number;
  /** Only for the model in use: others still answer. */
  one_model?: boolean;
}

/** What a person asked besides the conversation, with `/btw`. */
export interface ClaudeSideQuestion {
  /** The same while Claude answers and after. */
  id: string;
  question: string;
  /** As far as the terminal shows it. Empty while Claude thinks. */
  answer: string;
  answering?: boolean;
  /** The terminal has more of the answer. */
  cut?: boolean;
  /** It is still open in the terminal, in place of Claude's input box. */
  open: boolean;
}

interface ClaudeChatNow {
  live: ClaudeLiveText | null;
  ask: ClaudeAsk | null;
  queued: ClaudeQueued[];
  /** Missing when there is none, and on an older machine. */
  coming?: ClaudeComing[];
  /** Missing on an older machine, whose questions only its terminal shows. */
  question?: ClaudeStartQuestion | null;
  /** Missing when there is none, and on an older machine. */
  side?: ClaudeSideQuestion | null;
  /** Claude is past the questions it asks at its own start (trust, login). */
  started: boolean;
  model: string | null;
  effort: string | null;
  /** How much Claude asks, by its own names. Missing on an older machine, and
   *  null while nothing runs. */
  permission_mode?: string | null;
  /** Missing on an older machine. */
  context?: ClaudeContextUse;
  /** Where Claude works when it was sent to another folder with `/cd`. */
  moved_to?: { folder: string; branch: string | null };
  /** Until the next real answer. Missing when there is none, and on an older
   *  machine. */
  limit?: ClaudeLimit | null;
}

export interface ClaudeChatPage extends ClaudeChatNow {
  /** Changes with the conversation: /clear, /resume, rewind. */
  epoch: number;
  /** Of the last event this page contains. */
  seq: number;
  /** Oldest first. */
  entries: ClaudeChatEntry[];
  has_more: boolean;
}

export interface ClaudeOlderEntries {
  entries: ClaudeChatEntry[];
  has_more: boolean;
}

/** Payload of the `claude-session-chat` event. */
export interface ClaudeChatChanged extends ClaudeChatNow {
  live: ClaudeLiveChange | null;
  chat_session_id: string;
  epoch: number;
  seq: number;
  /** Each replaces the entry with its id, or comes after the last one. */
  upserts: ClaudeChatEntry[];
  remote_connection_id?: string | null;
}
