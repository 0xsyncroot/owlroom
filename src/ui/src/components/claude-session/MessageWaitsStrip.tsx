import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { restartSession } from "../sessions/sessionActions";
import { Button } from "../ui";
import { Strip } from "./Strip";

/** Over Claude's own sign-in, while a message waits until that is done. */
export function MessageWaitsStrip({ sessionId, workspaceId }: { sessionId: string; workspaceId: string }) {
  const { t } = useTranslation("chat");
  // Saved after this run had started, which goes on without it.
  const keyInUse = useAppStore((s) => s.claudeSignIn?.in_use === true);
  if (!keyInUse) return <Strip role="status">{t("sign_in_message_waits")}</Strip>;
  const restart = (
    <Button size="sm" onClick={() => void restartSession(workspaceId, sessionId)}>
      {t("claude_restart")}
    </Button>
  );
  return (
    <Strip role="status" action={restart}>
      {t("sign_in_message_restart")}
    </Strip>
  );
}
