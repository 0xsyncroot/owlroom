import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { openSession } from "../sessions/sessionActions";
import { sessionNameIn } from "../sessions/sessionName";
import { Icon } from "../ui";
import styles from "./Lead.module.css";

/** Above a session that another one opened: the way back to that one. */
export function LeadLink({ workspaceId, sessionId }: { workspaceId: string; sessionId: string }) {
  const { t } = useTranslation("panel");
  const parentId = useAppStore((s) => {
    const sessions = s.sessionsByWorkspace[workspaceId];
    const id = sessions?.find((c) => c.id === sessionId)?.parent_session_id;
    return id && sessions?.some((c) => c.id === id && c.status === "Active") ? id : null;
  });
  const name = useAppStore((s) => parentId && sessionNameIn(s, workspaceId, parentId));
  if (!parentId || !name) return null;
  const label = t("lead_back", { name });
  return (
    <button
      type="button"
      className={styles.back}
      aria-label={label}
      title={label}
      onClick={() => openSession(workspaceId, parentId)}
    >
      <Icon name="chevron-left" size={14} />
      <span className={styles.backName}>{name}</span>
    </button>
  );
}
