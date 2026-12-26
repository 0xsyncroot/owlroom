import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeWaiting } from "../../types/claudeSession";
import { API_KEY_SETTINGS_FOCUS } from "../auth/claudeAuth";
import { restartSession } from "../sessions/sessionActions";
import { Button } from "../ui";
import { Strip } from "./Strip";

interface KeyStripsProps {
  sessionId: string;
  workspaceId: string;
  waiting: ClaudeWaiting | null;
}

/** What a session of this machine has to say about the API key it uses. */
export function KeyStrips({ sessionId, workspaceId, waiting }: KeyStripsProps) {
  const { t } = useTranslation("chat");
  const saved = useAppStore((s) => s.claudeSignIn?.saved ?? null);
  const changedAt = useAppStore((s) => s.claudeKeyChangedAt);
  const unchecked = useAppStore((s) => s.claudeKeyUnchecked[sessionId]);
  const dismiss = () => useAppStore.getState().setClaudeKeyUnchecked(sessionId, null);

  const changeKey = (
    <Button size="sm" onClick={() => useAppStore.getState().openSettings("claude", API_KEY_SETTINGS_FOCUS)}>
      {t("key_change")}
    </Button>
  );
  if (waiting?.key === "refused" && saved) {
    // The next message goes with the new one.
    if (changedAt > waiting.since_ms) return null;
    return (
      <Strip role="alert" action={changeKey}>
        {t("key_refused", { host: saved.host })}
      </Strip>
    );
  }
  if (waiting?.key) {
    return (
      <Strip
        role="alert"
        action={
          <Button size="sm" onClick={() => void restartSession(workspaceId, sessionId)}>
            {t("claude_restart")}
          </Button>
        }
      >
        {t("key_gone")}
      </Strip>
    );
  }
  if (!unchecked) return null;
  return (
    <Strip role="status" action={changeKey} onDismiss={dismiss}>
      {t("key_unchecked", { host: unchecked })}
    </Strip>
  );
}
