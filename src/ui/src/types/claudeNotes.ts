/** Whose instructions: everybody's on the project, or the person's own, for
 *  this project or for all of them. */
export type Whose = "project" | "local" | "user";

export interface InstructionFile {
  path: string;
  text: string;
  /** Names what was read, for saving. Null while there is no such file. */
  stamp: string | null;
  /** Too long, or not text: saving it would lose something. */
  read_only: boolean;
}

/** On another machine only the project's. */
export interface ClaudeInstructions {
  project: InstructionFile;
  local: InstructionFile | null;
  user: InstructionFile | null;
}

export interface ClaudeNote {
  path: string;
  title: string;
  /** Markdown. */
  text: string;
  saved_ms: number | null;
  /** The list of the others, which Claude reads first. */
  is_index: boolean;
  /** There is more in the file. */
  cut: boolean;
}

/** The newest first, and the index last. */
export interface ClaudeNotes {
  folder: string;
  notes: ClaudeNote[];
}
