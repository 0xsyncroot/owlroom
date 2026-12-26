import { useEffect } from "react";
import { isClaudeSignedIn } from "../../services/tauri/claudeSignIn";
import { useAppStore } from "../../stores/useAppStore";

const ASK_MS = 3000;

interface TerminalSignIn {
  /** The person still signs in on Claude's own screen: a message sent
   *  meanwhile would answer that screen, or fail. */
  signsIn: boolean;
  /** A message is there that goes when they are done. */
  messageWaits: boolean;
}

/** While a message waits, Claude Code is asked now and then: nothing tells when
 *  somebody signed in there. */
export function useTerminalSignIn(sessionId: string, runs: boolean): TerminalSignIn {
  const signsIn = useAppStore((s) => s.claudeTerminalSignIns[sessionId] === true);
  const waits = useAppStore((s) => s.pendingChatPrompts.some((p) => p.sessionId === sessionId));
  const messageWaits = signsIn && waits && runs;
  useEffect(() => {
    if (!messageWaits) return;
    let gone = false;
    let asking = false;
    const ask = async () => {
      if (asking || document.visibilityState === "hidden") return;
      asking = true;
      try {
        const signedIn = await isClaudeSignedIn(sessionId);
        if (signedIn && !gone) useAppStore.getState().setClaudeTerminalSignIn(sessionId, false);
      } catch (error) {
        console.error("[claude-sign-in]", error);
      } finally {
        asking = false;
      }
    };
    void ask();
    const timer = window.setInterval(() => void ask(), ASK_MS);
    return () => {
      gone = true;
      window.clearInterval(timer);
    };
  }, [sessionId, messageWaits]);
  return { signsIn, messageWaits };
}
