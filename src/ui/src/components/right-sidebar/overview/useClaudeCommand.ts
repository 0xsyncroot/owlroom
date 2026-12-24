import { useTranslation } from "react-i18next";
import { useAppStore } from "../../../stores/useAppStore";
import { waitsInTerminal } from "../../claude-session/openError";
import { runInClaude, useWhyNotInClaude } from "../../claude-session/runInClaude";
import { openSession } from "../../sessions/sessionActions";

/** Runs a command of Claude's own that opens something in its terminal.
 *  `off` says why that doesn't work now. */
export function useClaudeCommand(
  workspaceId: string,
  sessionId: string,
): { off: string | null; run: (command: string) => void } {
  const { t } = useTranslation(["panel", "chat"]);
  const why = useWhyNotInClaude(sessionId);
  return {
    off: why && t(`off_${why}`),
    run: (command) => {
      openSession(workspaceId, sessionId);
      runInClaude(sessionId, command).catch((error) => {
        console.error(`Failed to run ${command}:`, error);
        useAppStore
          .getState()
          .addToast(waitsInTerminal(error) ? t("chat:claude_asks_there") : t("command_failed", { command }));
      });
    },
  };
}
