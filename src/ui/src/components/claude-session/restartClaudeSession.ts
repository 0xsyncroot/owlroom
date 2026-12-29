import { stopClaudeSession } from "../../services/tauri/claudeSession";
import { useAppStore } from "../../stores/useAppStore";

const EXIT_TIMEOUT_MS = 8000;

/** Until this window knows that the process of the session is over. */
export function waitForEnd(sessionId: string): Promise<void> {
  if (!useAppStore.getState().claudeSessions[sessionId]) return Promise.resolve();
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      unsubscribe();
      reject(new Error("Claude is still running"));
    }, EXIT_TIMEOUT_MS);
    const unsubscribe = useAppStore.subscribe((state) => {
      if (state.claudeSessions[sessionId]) return;
      clearTimeout(timer);
      unsubscribe();
      resolve();
    });
  });
}

/** End Claude, then let the session open again. `end` ends it and changes what
 *  it starts with. */
export async function restartClaudeSession(
  sessionId: string,
  end: () => Promise<unknown> = () => stopClaudeSession(sessionId),
): Promise<void> {
  const { setClaudeRestarting } = useAppStore.getState();
  setClaudeRestarting(sessionId, true);
  try {
    await end();
    await waitForEnd(sessionId);
    useAppStore.getState().clearClaudeSessionEnd(sessionId);
  } finally {
    setClaudeRestarting(sessionId, false);
  }
}
