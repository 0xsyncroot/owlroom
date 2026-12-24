import { useTranslation } from "react-i18next";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { useAppStore } from "../../stores/useAppStore";
import { Icon } from "../ui";
import { otherViewers, ownViewerId, personLabel } from "./people";
import styles from "./ClaudeSession.module.css";

/** On a tab: this session is shared, and how many others are in it. */
export function SessionShareSign({ sessionId }: { sessionId: string }) {
  const { t } = useTranslation("chat");
  const session = useAppStore(selectClaudeSession(sessionId));
  const ownId = useAppStore((s) => (session ? ownViewerId(s, session) : null));
  if (!session?.shared) return null;
  const others = otherViewers(session, ownId);
  const label =
    others.length > 0
      ? t("claude_people", { names: others.map(personLabel).join(", ") })
      : t("claude_tab_shared");
  return (
    <span className={styles.tabSign} title={label}>
      <Icon name="remote" size={14} label={label} />
      {others.length > 0 && <span aria-hidden="true">{others.length}</span>}
    </span>
  );
}
