import { invoke } from "@tauri-apps/api/core";

/** An API key that is saved on this machine, without the key itself. */
export interface SavedClaudeKey {
  /** Null for a short key. */
  last4: string | null;
  /** Null is Anthropic. */
  base_url: string | null;
  /** Where the key goes, in short. */
  host: string;
  check: "accepted" | "unchecked";
}

/** How new Claude sessions of this machine sign in. Mirrors `Status` in the
 *  Rust `claude_sign_in` module. */
export interface ClaudeSignInStatus {
  /** With the saved key, not with what Claude Code finds. */
  in_use: boolean;
  saved: SavedClaudeKey | null;
}

export type SaveClaudeKeyOutcome =
  | "saved"
  | "empty_key"
  | "not_a_key"
  | "bad_url"
  | "url_login"
  | "refused";

export interface SaveClaudeKeyReply {
  /** Only `saved` changed anything. */
  outcome: SaveClaudeKeyOutcome;
  /** Which address was asked, in short. */
  host: string | null;
  status: ClaudeSignInStatus;
}

export function getClaudeSignIn(): Promise<ClaudeSignInStatus> {
  return invoke("get_claude_sign_in");
}

/** Try the key at its address and save it unless it is refused there.
 *  `turnOn` also makes new sessions use it. */
export function saveClaudeApiKey(
  key: string,
  baseUrl: string,
  turnOn: boolean,
): Promise<SaveClaudeKeyReply> {
  return invoke("save_claude_api_key", { key, baseUrl, turnOn });
}

export function switchClaudeApiKey(on: boolean): Promise<ClaudeSignInStatus> {
  return invoke("use_claude_api_key", { on });
}

export function removeClaudeApiKey(): Promise<ClaudeSignInStatus> {
  return invoke("remove_claude_api_key");
}

/** The next start of this session shows Claude's own sign-in. */
export function signInInTerminal(chatSessionId: string): Promise<void> {
  return invoke("use_claude_terminal", { chatSessionId });
}

/** Whether this session would find somebody signed in, or without one,
 *  whether Claude Code does. Null when nobody can say. */
export function isClaudeSignedIn(chatSessionId?: string): Promise<boolean | null> {
  return invoke("is_claude_signed_in", { chatSessionId: chatSessionId ?? null });
}
