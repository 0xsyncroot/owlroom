import { expandPastedTextTokens } from "../components/chat/composer/pastedText";
import type { AppState } from "./useAppStore";

const KEY = "owlroom.chatDrafts";
/** Where they were before the app was called Owlroom. */
const OLD_KEY = "claudette.chatDrafts";

/** Texts that were being written when the window went. Files are not kept:
 *  they are too large for this place. */
export function savedDrafts(): Record<string, string> {
  try {
    const saved: unknown = JSON.parse(
      localStorage.getItem(KEY) ?? localStorage.getItem(OLD_KEY) ?? "{}",
    );
    if (typeof saved !== "object" || saved === null) return {};
    return Object.fromEntries(
      Object.entries(saved).filter((e): e is [string, string] => typeof e[1] === "string"),
    );
  } catch {
    return {};
  }
}

/** Save what is being written whenever it changes in the store. */
export function saveDrafts(state: AppState, before: AppState): void {
  if (state.chatDrafts === before.chatDrafts) return;
  const drafts = Object.entries(state.chatDrafts)
    .filter(([, text]) => text)
    // A long paste stands as a short sign, whose text is kept elsewhere.
    .map(([id, text]) => [
      id,
      expandPastedTextTokens(text, state.composerPastedTextBySession[id]?.blocks ?? []),
    ]);
  try {
    localStorage.setItem(KEY, JSON.stringify(Object.fromEntries(drafts)));
  } catch (error) {
    // Full, or not allowed: the text is still on screen.
    console.error("Failed to save what is being written:", error);
  }
}
